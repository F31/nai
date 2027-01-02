//! ASR 语音转文本模型设置（模型配置 →「ASR 语音模型」页签）。
//!
//! 与 LLM 文本模型目录（`faq/semantic.rs`）同构但相互独立：独立的
//! base_url/模型/凭据三元组，保存进数据根 `workbench.asr_models`。
//! 语音提问的转写优先使用此处激活的配置；未保存任何 ASR 配置时，
//! 转写回退到文本模型网关（`semantic::Config::transcribe`，固定
//! whisper-1），保持既有行为不变。
use nai_runtime_core::foundation::Operation;
use nai_workbench_host::llm_provider as llm;
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    base_url: String,
    model: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    api_key_ref: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    credential_cipher: Option<serde_json::Value>,
    deadline_ms: u32,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Settings {
    Read,
    Save {
        name: String,
        original: Option<String>,
        config: Config,
        secret: Option<String>,
    },
    Activate {
        name: String,
    },
    Check {
        name: String,
    },
    TestModel {
        name: String,
    },
}

const LIMIT: usize = 8;

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    active: Option<String>,
    models: std::collections::BTreeMap<String, Config>,
}

fn name_valid(name: &str) -> bool {
    name == name.trim()
        && !name.is_empty()
        && name.chars().count() <= 40
        && !name.chars().any(char::is_control)
}

impl Catalog {
    pub fn from_value(value: serde_json::Value) -> Result<Self, &'static str> {
        let catalog: Self = serde_json::from_value(value).map_err(|_| "ASR_CONFIG_INVALID")?;
        if catalog.models.len() > LIMIT
            || (catalog.models.is_empty() != catalog.active.is_none())
            || (!catalog.models.is_empty() && catalog.active().is_none())
            || !catalog.models.keys().all(|name| name_valid(name))
        {
            return Err("ASR_CONFIG_INVALID");
        }
        for model in catalog.models.values() {
            model.validate_reference()?;
        }
        Ok(catalog)
    }

    pub fn get(&self, name: &str) -> Option<&Config> {
        self.models.get(name)
    }

    /// Read-only view for the settings UI; never exposes credential material.
    pub fn view(&self) -> serde_json::Value {
        let models = self.models.iter().map(|(name, config)| (
            name.clone(),
            serde_json::json!({
                "base_url": config.base_url, "model": config.model, "deadline_ms": config.deadline_ms,
            }),
        )).collect::<serde_json::Map<String, serde_json::Value>>();
        serde_json::json!({"active": self.active, "models": models})
    }

    pub fn active(&self) -> Option<&Config> {
        self.models.get(self.active.as_ref()?)
    }

    pub fn save(
        &mut self,
        name: String,
        original: Option<&str>,
        config: Config,
    ) -> Result<(), &'static str> {
        self.check_name(&name, original)?;
        config.validate_reference()?;
        if let Some(original) = original {
            self.models.remove(original);
        }
        if self.active.is_none() || self.active.as_deref() == original {
            self.active = Some(name.clone());
        }
        self.models.insert(name, config);
        Ok(())
    }

    pub fn check_name(&self, name: &str, original: Option<&str>) -> Result<(), &'static str> {
        if !name_valid(name) || original.is_some_and(|name| !self.models.contains_key(name)) {
            return Err("ASR_MODEL_NAME_INVALID");
        }
        if original != Some(name) && self.models.contains_key(name) {
            return Err("ASR_MODEL_NAME_EXISTS");
        }
        if original.is_none() && self.models.len() >= LIMIT {
            return Err("ASR_MODEL_LIMIT");
        }
        Ok(())
    }

    pub fn activate(&mut self, name: String) -> Result<(), &'static str> {
        if !self.models.contains_key(&name) {
            return Err("ASR_MODEL_NAME_INVALID");
        }
        self.active = Some(name);
        Ok(())
    }
}

fn transcribe_error(code: &str) -> &'static str {
    match code {
        "HTTP_401" | "HTTP_403" => "LLM_AUTH_FAILED",
        "HTTP_402" | "BALANCE_INSUFFICIENT" => "LLM_PAYMENT_REQUIRED",
        "HTTP_404" | "HTTP_405" | "HTTP_501" => "VOICE_TRANSCRIBE_UNAVAILABLE",
        "HTTP_400" | "HTTP_413" | "HTTP_415" | "HTTP_422" => "VOICE_TRANSCRIBE_REJECTED",
        "HTTP_429" => "LLM_RATE_LIMITED",
        "RESPONSE_EMPTY_CONTENT" => "VOICE_TRANSCRIBE_EMPTY",
        "WORKBENCH_ERROR_DEADLINE_EXCEEDED" => "LLM_TIMEOUT",
        "WORKBENCH_ERROR_RESOURCE_EXHAUSTED" => "VOICE_TRANSCRIBE_TOO_LARGE",
        _ => "LLM_REQUEST_FAILED",
    }
}

/// 0.5 s of 16 kHz mono 16-bit PCM silence: a minimal, valid WAV used by the
/// connectivity probe so the endpoint answers a real transcription request.
fn probe_wav() -> Vec<u8> {
    let sample_rate: u32 = 16000;
    let samples: u32 = sample_rate / 2;
    let data_len = samples * 2;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.resize(44 + data_len as usize, 0);
    wav
}

impl Config {
    fn validate(&self) -> Result<(), &'static str> {
        let path = llm::endpoint_path(&self.base_url, true).map_err(|_| "ASR_URL_INVALID")?;
        if self.base_url.len() > 2048 {
            return Err("ASR_URL_INVALID");
        }
        if path.trim_end_matches('/').ends_with("/chat/completions")
            || path
                .trim_end_matches('/')
                .ends_with("/audio/transcriptions")
        {
            return Err("ASR_URL_NEEDS_BASE");
        }
        if self.model.trim().is_empty() || self.model.len() > 128 {
            return Err("ASR_MODEL_INVALID");
        }
        if !(3000..=15000).contains(&self.deadline_ms) {
            return Err("ASR_CONFIG_INVALID");
        }
        Ok(())
    }

    fn validate_reference(&self) -> Result<(), &'static str> {
        self.validate()?;
        if let Some(cipher) = &self.credential_cipher {
            return if self.api_key_ref.is_empty() && cipher.is_object() {
                Ok(())
            } else {
                Err("ASR_CONFIG_INVALID")
            };
        }
        llm::credential::parse(self.api_key_ref.trim()).map_err(|_| "ASR_REFERENCE_INVALID")?;
        Ok(())
    }

    pub fn prepare_credential(
        &mut self,
        saved: Option<&Self>,
        secret: Option<String>,
    ) -> Result<(), &'static str> {
        let secret = secret.map(zeroize::Zeroizing::new);
        self.validate()?;
        self.api_key_ref.clear();
        self.credential_cipher = None;
        if let Some(secret) = secret {
            return self.seal(secret.as_bytes());
        }
        let saved = saved.ok_or("ASR_SECRET_REQUIRED")?;
        if self.base_url != saved.base_url || self.model != saved.model {
            return Err("ASR_SECRET_REQUIRED");
        }
        if let Some(cipher) = &saved.credential_cipher {
            self.credential_cipher = Some(cipher.clone());
            return Ok(());
        }
        self.seal(&saved.read_credential()?)
    }

    fn seal(&mut self, secret: &[u8]) -> Result<(), &'static str> {
        self.credential_cipher = Some(
            llm::vault::seal_model_key(&self.base_url, &self.model, secret).map_err(|error| {
                match error {
                    nai_contracts::workbench::WorkbenchError::InvalidArgument => {
                        "ASR_SECRET_INVALID"
                    }
                    _ => "ASR_CREDENTIAL_STORE_FAILED",
                }
            })?,
        );
        Ok(())
    }

    fn read_credential(&self) -> Result<zeroize::Zeroizing<Vec<u8>>, &'static str> {
        let key = if let Some(cipher) = &self.credential_cipher {
            llm::vault::open_model_key(&self.base_url, &self.model, cipher)
        } else {
            let reference = self.api_key_ref.trim();
            llm::credential::parse(reference).map_err(|_| "ASR_REFERENCE_INVALID")?;
            llm::credential::load(reference)
        }
        .map_err(|_| "ASR_CREDENTIAL_UNAVAILABLE")?;
        if key.is_empty() || key.len() > 4096 || !key.iter().all(u8::is_ascii_graphic) {
            return Err("ASR_SECRET_INVALID");
        }
        Ok(key)
    }

    pub fn check_credential(&self) -> Result<(), &'static str> {
        self.read_credential().map(drop)
    }

    /// Bounded speech-to-text for one recorded question clip through this
    /// independently configured ASR gateway. Same credential, proxy and
    /// no-retry discipline as the text path; never retries.
    pub fn transcribe(&self, audio: &[u8], proxy: Option<String>) -> Result<String, &'static str> {
        self.transcribe_with(audio, proxy, || self.read_credential())
    }

    fn transcribe_with(
        &self,
        audio: &[u8],
        proxy: Option<String>,
        credential: impl FnOnce() -> Result<zeroize::Zeroizing<Vec<u8>>, &'static str>,
    ) -> Result<String, &'static str> {
        self.validate()?;
        if audio.is_empty() || audio.len() > llm::AUDIO_MAX_BYTES {
            return Err("VOICE_AUDIO_INVALID");
        }
        let key = credential()?;
        let op = Operation::model_task(self.deadline_ms).map_err(|_| "ASR_CONFIG_INVALID")?;
        let result = llm::transcribe(
            llm::TranscribeRequest {
                base_url: &self.base_url,
                model: self.model.trim(),
                api_key: key.as_slice(),
                audio,
                deadline_ms: self.deadline_ms,
                connect_ms: self.deadline_ms.min(3000),
                allow_loopback: true,
                proxy: proxy.as_deref(),
            },
            op,
        );
        if result.error.is_empty() {
            return Ok(result.text);
        }
        Err(transcribe_error(&result.error))
    }

    /// Connectivity probe: sends a minimal valid WAV through the real
    /// transcription endpoint. An empty transcript still proves the service
    /// answered, so it counts as success.
    pub fn test_model(&self, proxy: Option<String>) -> Result<(), &'static str> {
        self.test_with(proxy, || self.read_credential())
    }

    fn test_with(
        &self,
        proxy: Option<String>,
        credential: impl FnOnce() -> Result<zeroize::Zeroizing<Vec<u8>>, &'static str>,
    ) -> Result<(), &'static str> {
        match self.transcribe_with(&probe_wav(), proxy, credential) {
            Ok(_) | Err("VOICE_TRANSCRIBE_EMPTY") => Ok(()),
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Config {
        serde_json::from_str(
            r#"{"base_url":"https://example.invalid/v1","model":"whisper-1","api_key_ref":"keyring:nai/asr","deadline_ms":15000}"#,
        )
        .unwrap()
    }

    #[test]
    fn validation_rejects_bad_url_model_and_deadline() {
        let mut cfg = fixture();
        cfg.base_url = "https://example.invalid/v1/audio/transcriptions".into();
        assert_eq!(cfg.validate(), Err("ASR_URL_NEEDS_BASE"));
        cfg.base_url = "https://example.invalid/v1/chat/completions".into();
        assert_eq!(cfg.validate(), Err("ASR_URL_NEEDS_BASE"));
        cfg.base_url = "not a url".into();
        assert_eq!(cfg.validate(), Err("ASR_URL_INVALID"));
        cfg.base_url = "https://example.invalid/v1".into();
        cfg.model.clear();
        assert_eq!(cfg.validate(), Err("ASR_MODEL_INVALID"));
        cfg.model = "x".repeat(129);
        assert_eq!(cfg.validate(), Err("ASR_MODEL_INVALID"));
        cfg.model = "whisper-1".into();
        for deadline in [2999, 15001] {
            cfg.deadline_ms = deadline;
            assert_eq!(cfg.validate(), Err("ASR_CONFIG_INVALID"));
        }
        cfg.deadline_ms = 15000;
        assert_eq!(cfg.validate(), Ok(()));
    }

    #[test]
    fn catalog_save_activate_and_duplicate_names_follow_text_model_rules() {
        let mut catalog = Catalog::default();
        catalog.save("官方".into(), None, fixture()).unwrap();
        let mut other = fixture();
        other.model = "whisper-large".into();
        catalog.save("备用".into(), None, other).unwrap();
        assert_eq!(catalog.active().unwrap().model, "whisper-1");
        assert_eq!(
            catalog.save("备用".into(), None, fixture()),
            Err("ASR_MODEL_NAME_EXISTS")
        );
        assert_eq!(
            catalog.save("  ".into(), None, fixture()),
            Err("ASR_MODEL_NAME_INVALID")
        );
        catalog.activate("备用".into()).unwrap();
        let read = Catalog::from_value(serde_json::to_value(catalog).unwrap()).unwrap();
        assert_eq!(read.active().unwrap().model, "whisper-large");
    }

    #[test]
    fn view_omits_all_credential_material() {
        let mut catalog = Catalog::default();
        let config = fixture();
        catalog.save("官方".into(), None, config.clone()).unwrap();
        let view = catalog.view().to_string();
        assert!(!view.contains("api_key_ref") && !view.contains("keyring"));
        let mut edited = config.clone();
        edited.model = "other".into();
        assert_eq!(
            edited.prepare_credential(Some(&config), None),
            Err("ASR_SECRET_REQUIRED")
        );
    }

    #[test]
    fn transcribe_rejects_empty_and_oversized_audio_before_network() {
        let cfg = fixture();
        assert_eq!(cfg.transcribe(b"", None), Err("VOICE_AUDIO_INVALID"));
        assert_eq!(
            cfg.transcribe(&vec![0u8; llm::AUDIO_MAX_BYTES + 1], None),
            Err("VOICE_AUDIO_INVALID")
        );
    }

    #[test]
    fn error_mapping_matches_the_shared_voice_catalog() {
        for (code, expected) in [
            ("HTTP_401", "LLM_AUTH_FAILED"),
            ("HTTP_403", "LLM_AUTH_FAILED"),
            ("HTTP_404", "VOICE_TRANSCRIBE_UNAVAILABLE"),
            ("HTTP_400", "VOICE_TRANSCRIBE_REJECTED"),
            ("HTTP_429", "LLM_RATE_LIMITED"),
            ("RESPONSE_EMPTY_CONTENT", "VOICE_TRANSCRIBE_EMPTY"),
            ("WORKBENCH_ERROR_DEADLINE_EXCEEDED", "LLM_TIMEOUT"),
            (
                "WORKBENCH_ERROR_RESOURCE_EXHAUSTED",
                "VOICE_TRANSCRIBE_TOO_LARGE",
            ),
            ("WORKBENCH_ERROR_OUTCOME_UNKNOWN", "LLM_REQUEST_FAILED"),
        ] {
            assert_eq!(transcribe_error(code), expected, "{code}");
        }
    }

    #[test]
    fn probe_wav_is_a_valid_riff_wave_clip() {
        let wav = probe_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        let data_len = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
        assert_eq!(wav.len(), 44 + data_len);
        assert_eq!(data_len, 16000 / 2 * 2);
    }

    /// Minimal HTTP/1.1 loopback server: reads one request (headers plus
    /// content-length body), replies with a fixed status and body.
    fn serve_once(status: u16, body: &'static str) -> (String, std::thread::JoinHandle<()>) {
        use std::{
            io::{BufRead, BufReader, Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let thread = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            let mut length = 0usize;
            loop {
                let mut line = String::new();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut sink = vec![0u8; length];
            reader.read_exact(&mut sink).unwrap();
            write!(
                stream,
                "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });
        (url, thread)
    }

    #[test]
    fn test_model_maps_gateway_status_and_tolerates_silence() {
        let offline_config = Config {
            base_url: "http://127.0.0.1:9/v1".into(),
            model: "whisper-1".into(),
            api_key_ref: String::new(),
            credential_cipher: None,
            deadline_ms: 15000,
        };
        let credential = || Ok(zeroize::Zeroizing::new(b"synthetic-key".to_vec()));
        // Nothing listens on the discard port: the probe must fail honestly.
        assert_eq!(
            offline_config.clone().test_with(None, credential),
            Err("LLM_REQUEST_FAILED")
        );
        // A 404 gateway maps to the shared voice-transcribe catalog entry.
        let (url, server) = serve_once(404, "not found");
        let mut not_found = offline_config.clone();
        not_found.base_url = url;
        assert_eq!(
            not_found.test_with(None, credential),
            Err("VOICE_TRANSCRIBE_UNAVAILABLE")
        );
        server.join().unwrap();
        // Silence answered with an empty transcript still proves connectivity.
        let (url, server) = serve_once(200, r#"{"text": ""}"#);
        let mut silent = offline_config;
        silent.base_url = url;
        assert_eq!(silent.test_with(None, credential), Ok(()));
        server.join().unwrap();
    }
}
