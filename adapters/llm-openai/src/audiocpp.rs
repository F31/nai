//! audiocpp local profile: one-shot OpenAI-compatible speech whose voice
//! preset lives on the server. NAI never sends request-scoped reference
//! audio or prompt text for this profile (ADR 0209).
use nai_contracts::workbench::WorkbenchError as Error;
use nai_runtime_core::foundation::Operation;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, Instant};

/// The local OpenAI-compatible endpoint synthesizes the complete clip first.
pub const STREAMING: bool = false;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AudiocppVoice {
    pub model: String,
    /// Empty selects the server-side default voice preset.
    pub voice: String,
    pub language: String,
}

impl AudiocppVoice {
    pub fn config(&self, endpoint: &str, deadline_ms: u32) -> Result<crate::qwen::Config, Error> {
        nai_runtime_core::tts::validate_profile("audiocpp_local", endpoint, &self.language)?;
        let invalid =
            |s: &str| s.trim().is_empty() || s.len() > 128 || s.chars().any(char::is_control);
        if invalid(&self.model) || (!self.voice.is_empty() && invalid(&self.voice)) {
            return Err(Error::InvalidArgument);
        }
        Ok(crate::qwen::Config {
            endpoint: endpoint.to_owned(),
            model: self.model.clone(),
            voice: self.voice.clone(),
            language: self.language.clone(),
            deadline_ms,
        })
    }
    /// Health plus the voices rule. An empty voice always selects the server
    /// default preset (ADR 0209) and is valid whatever the published table
    /// holds. A named voice is selectable only when the server publishes it.
    pub fn check(&self, endpoint: &str, deadline_ms: u32) -> Result<(), Error> {
        let config = self.config(endpoint, deadline_ms)?;
        health(&config.endpoint)?;
        let voices = voices(&config.endpoint)?;
        voice_available(&config.voice, &voices)
    }
}

/// The voice rule as a pure function so the default-preset case is covered
/// without a live server. Empty always selects the preset and passes; a name
/// needs a published table containing it. An empty table means default preset
/// only, which keeps its existing `InvalidArgument` rejection for a name.
fn voice_available(configured: &str, offered: &[String]) -> Result<(), Error> {
    if configured.is_empty() {
        return Ok(());
    }
    if offered.is_empty() {
        return Err(Error::InvalidArgument);
    }
    if !offered.iter().any(|voice| voice == configured) {
        return Err(Error::CapabilityUnavailable);
    }
    Ok(())
}

fn http_json(url: reqwest::Url) -> Result<Value, Error> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| Error::CapabilityUnavailable)?;
    runtime.block_on(async {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .no_proxy()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(4))
            .build()
            .map_err(|_| Error::CapabilityUnavailable)?;
        let response = client.get(url).send().await.map_err(|error| {
            if error.is_timeout() {
                Error::DeadlineExceeded
            } else {
                Error::CapabilityUnavailable
            }
        })?;
        if !response.status().is_success() {
            return Err(Error::CapabilityUnavailable);
        }
        let bytes = response.bytes().await.map_err(|_| Error::OutcomeUnknown)?;
        if bytes.len() > 65536 {
            return Err(Error::ResourceExhausted);
        }
        serde_json::from_slice(&bytes).map_err(|_| Error::ProtocolError)
    })
}

/// GET /health on the configured origin; audiocpp reports no busy flag, so
/// the engine's own single-flight discipline plus the deadline own pacing.
pub fn health(endpoint: &str) -> Result<(), Error> {
    let mut url = crate::endpoint(endpoint, true)?;
    url.set_path("/health");
    let status = http_json(url)?;
    if status.get("status").and_then(Value::as_str) != Some("ok") {
        return Err(Error::ProtocolError);
    }
    Ok(())
}

/// List the server-side voice presets (GET /v1/audio/voices). An empty list
/// means the server offers only its configured default preset.
pub fn list_voices(endpoint: &str) -> Result<Vec<String>, Error> {
    voices(endpoint)
}

fn voices(endpoint: &str) -> Result<Vec<String>, Error> {
    let mut url = crate::endpoint(endpoint, true)?;
    let path = format!("{}/audio/voices", url.path().trim_end_matches('/'));
    url.set_path(&path);
    let value = http_json(url)?;
    Ok(value
        .get("voices")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default())
}

/// One health probe is all the idling an empty-queue server needs.
pub fn wait_idle(config: &crate::cosyvoice::Config, operation: Operation) -> Result<(), Error> {
    operation.check()?;
    health(&config.endpoint)
}

/// Trim provider-side silence padding so the per-sentence bound measures the
/// spoken content, not the model's lead-in habit (observed: 1.0s leading
/// silence on a 6.1s sentence). An all-silent clip is left untouched: the
/// shared floor, not this trim, owns that verdict.
fn trim_silence(samples: &mut Vec<i16>) {
    const SILENCE_THRESHOLD: i16 = 500;
    const PAD: usize = 1200; // 50 ms at 24 kHz kept on each side
    let loud = |value: i16| value.saturating_abs() > SILENCE_THRESHOLD;
    let Some(first) = samples.iter().position(|value| loud(*value)) else {
        return;
    };
    let last = samples.iter().rposition(|value| loud(*value)).unwrap();
    let start = first.saturating_sub(PAD);
    let end = (last + PAD + 1).min(samples.len());
    samples.drain(..start);
    samples.truncate(end - start);
}

/// One-shot synthesis delivered with the streaming shape the lane expects:
/// the full clip arrives from the server, then reaches the sink in blocks.
pub fn stream_observed(
    config: &crate::cosyvoice::Config,
    text: &str,
    operation: Operation,
    mut accept: impl FnMut(&[u8]) -> Result<(), Error>,
    mut issue: impl FnMut(&'static str),
) -> Result<crate::cosyvoice::Summary, Error> {
    let voice = match &config.provider {
        crate::cosyvoice::ProviderSpec::Audiocpp(voice) => voice.clone(),
        _ => return Err(Error::InvalidArgument),
    };
    if text.trim().is_empty()
        || text.chars().count() > 1024
        || !(1..=45000).contains(&config.deadline_ms)
        || !(1..=480000).contains(&config.max_samples)
    {
        return Err(Error::InvalidArgument);
    }
    operation.check()?;
    let started = Instant::now();
    let provider = voice.config(&config.endpoint, config.deadline_ms)?;
    let outcome =
        crate::qwen::synthesize_protocol(&provider, text, operation.clone(), "audiocpp_local");
    if let Some(error) = outcome.error {
        return Err(error);
    }
    if outcome.sample_rate != nai_runtime_core::tts::SAMPLE_RATE {
        return Err(Error::ProtocolError);
    }
    let mut pcm = outcome.samples;
    trim_silence(&mut pcm);
    let samples = pcm.len() as u64;
    if samples == 0 {
        return Err(Error::ProtocolError);
    }
    if samples > config.max_samples {
        issue("TTS_SAMPLE_LIMIT");
        return Err(Error::ResourceExhausted);
    }
    let complete_ms = started.elapsed().as_millis();
    for block in pcm.chunks(2400) {
        operation.check()?;
        let block_bytes: Vec<u8> = block
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        accept(&block_bytes)?;
    }
    Ok(crate::cosyvoice::Summary {
        samples,
        first_pcm_ms: complete_ms,
        complete_ms: started.elapsed().as_millis(),
        transport_eof_ms: complete_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(model: &str, voice: &str, language: &str) -> AudiocppVoice {
        AudiocppVoice {
            model: model.into(),
            voice: voice.into(),
            language: language.into(),
        }
    }

    #[test]
    fn empty_voice_is_the_server_default_preset() {
        // ADR 0209: empty selects the default preset, so it is valid whether
        // the server publishes presets or not. This is the GUI's default draft.
        assert_eq!(voice_available("", &[]), Ok(()));
        assert_eq!(voice_available("", &["zhizi-ref".into()]), Ok(()));
    }

    #[test]
    fn named_voice_must_be_published_by_the_server() {
        let published = vec!["zhizi-ref".to_string()];
        assert_eq!(voice_available("zhizi-ref", &published), Ok(()));
        assert_eq!(
            voice_available("missing", &published),
            Err(Error::CapabilityUnavailable)
        );
        // An empty table means default preset only: no name is selectable,
        // and that keeps its existing InvalidArgument rejection.
        assert_eq!(
            voice_available("zhizi-ref", &[]),
            Err(Error::InvalidArgument)
        );
    }

    #[test]
    fn trim_silence_removes_padding_but_keeps_speech_and_pad() {
        // 1s silence + 0.5s tone + 1s silence at 24 kHz.
        let mut samples = vec![0i16; 24000];
        samples.extend(std::iter::repeat_n(5000, 12000));
        samples.extend(std::iter::repeat_n(0i16, 24000));
        trim_silence(&mut samples);
        // 0.5s tone + 50 ms pad on each side.
        assert_eq!(samples.len(), 12000 + 2400);
        assert!(samples.iter().all(|v| v.saturating_abs() <= 5000));
        assert!(samples.iter().any(|v| *v == 5000));
    }

    #[test]
    fn trim_silence_leaves_all_silent_and_tight_clips_alone() {
        let mut silence = vec![1i16; 4800];
        trim_silence(&mut silence);
        assert_eq!(silence.len(), 4800);
        let mut tight = std::iter::repeat_n(900i16, 2400).collect::<Vec<_>>();
        trim_silence(&mut tight);
        assert_eq!(tight.len(), 2400);
    }

    #[test]
    fn check_accepts_default_voice_against_a_published_table() {
        // The GUI's default draft has an empty voice. With a server that
        // publishes a named preset, `check` must still pass: empty means the
        // server default, not "no voice selected".
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/v1", server.server_addr());
        let thread = std::thread::spawn(move || {
            for _ in 0..2 {
                let request = server
                    .recv_timeout(std::time::Duration::from_secs(4))
                    .unwrap()
                    .unwrap();
                let body = match request.url() {
                    "/health" => r#"{"status":"ok"}"#.to_string(),
                    "/v1/audio/voices" => r#"{"voices":["zhizi-ref"]}"#.to_string(),
                    other => panic!("unexpected probe path: {other}"),
                };
                request
                    .respond(tiny_http::Response::from_string(body))
                    .unwrap();
            }
        });
        let default_voice = voice("cosyvoice3", "", "chinese");
        assert_eq!(default_voice.check(&endpoint, 30_000), Ok(()));
        thread.join().unwrap();
    }

    #[test]
    fn config_holds_loopback_language_and_string_boundaries() {
        let ok = voice("cosyvoice3", "", "chinese");
        assert_eq!(
            ok.config("http://127.0.0.1:50000/v1", 30_000)
                .map(|config| config.endpoint),
            Ok("http://127.0.0.1:50000/v1".to_string())
        );
        assert!(
            voice("", "", "chinese")
                .config("http://127.0.0.1:50000/v1", 30_000)
                .is_err()
        );
        assert!(
            voice("cosyvoice3", "", "unknown")
                .config("http://127.0.0.1:50000/v1", 30_000)
                .is_err()
        );
        assert!(ok.config("http://example.com:50000/v1", 30_000).is_err());
        assert!(ok.config("https://127.0.0.1:50000/v1", 30_000).is_err());
        assert!(
            ok.config("http://127.0.0.1:50000/inference_zero_shot", 30_000)
                .is_err()
        );
        assert!(
            voice("cosyvoice3", "bad voice\x01", "chinese")
                .config("http://127.0.0.1:50000/v1", 30_000)
                .is_err()
        );
        assert!(
            voice("cosyvoice3", "named", "chinese")
                .config("http://127.0.0.1:50000/v1", 30_000)
                .is_ok()
        );
    }
}
