//! Shared local TTS config and outcome types with per-variant one-shot
//! dispatch. Request-scoped reference audio and prompt text are retired
//! (ADR 0209); the provider is a single tagged variant, so two providers can
//! never be configured at once and old-shape configs fail to parse.
use nai_contracts::workbench::WorkbenchError as Error;
use nai_runtime_core::foundation::Operation;
pub use nai_runtime_core::tts::Delivery;
use nai_runtime_core::tts::DeliveryMode;
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub endpoint: String,
    pub deadline_ms: u32,
    pub max_samples: u64,
    #[serde(default)]
    pub lookahead: nai_runtime_core::script_preparation::Policy,
    pub provider: ProviderSpec,
    /// Preferences only; the provider's real incrementality decides whether
    /// `streaming` can be honoured.
    #[serde(default)]
    pub delivery: Delivery,
}

impl ProviderSpec {
    /// True only for a provider that yields PCM before finishing the whole
    /// sentence. Declaring it for a complete-clip provider would fake streaming.
    pub fn supports_streaming(&self) -> bool {
        match self {
            ProviderSpec::Qwen(_) => crate::qwen::STREAMING,
            ProviderSpec::Audiocpp(_) => crate::audiocpp::STREAMING,
        }
    }
}

impl Config {
    pub fn delivery_mode(&self) -> Result<DeliveryMode, Error> {
        self.delivery.resolve(self.provider.supports_streaming())
    }

    /// Sealed entries buffer the whole clip before releasing anything, so the
    /// provider's incrementality cannot shorten them; see `Delivery::sealed`.
    pub fn sealed_mode(&self) -> Result<DeliveryMode, Error> {
        self.delivery.sealed()
    }
}

/// Exactly one provider per config. External tagging rejects two variants in
/// the same object and keeps the payload structs' strict parsing intact, so
/// dispatch order can never pick one silently.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderSpec {
    Qwen(QwenVoice),
    Audiocpp(crate::audiocpp::AudiocppVoice),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QwenVoice {
    pub model: String,
    pub voice: String,
    pub language: String,
}

impl QwenVoice {
    pub fn config(&self, endpoint: &str, deadline_ms: u32) -> Result<crate::qwen::Config, Error> {
        nai_runtime_core::tts::validate_profile("qwen_local", endpoint, &self.language)?;
        if [&self.model, &self.voice].iter().any(|value| {
            value.trim().is_empty() || value.len() > 128 || value.chars().any(char::is_control)
        }) {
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

    pub fn check(&self, endpoint: &str, deadline_ms: u32) -> Result<(), Error> {
        let config = self.config(endpoint, deadline_ms)?;
        let info = crate::qwen::discover(&config)?;
        if !info.models.contains(&config.model) || !info.voices.contains(&config.voice) {
            return Err(Error::InvalidArgument);
        }
        Ok(())
    }
}
pub struct Summary {
    pub samples: u64,
    pub first_pcm_ms: u128,
    pub complete_ms: u128,
    pub transport_eof_ms: u128,
}

/// Observe an existing cancelled request draining; never retries synthesis.
pub fn wait_idle(config: &Config, operation: Operation) -> Result<(), Error> {
    match &config.provider {
        ProviderSpec::Audiocpp(_) => crate::audiocpp::wait_idle(config, operation),
        // Discovery cannot establish that a cancelled inference has drained.
        ProviderSpec::Qwen(_) => Err(Error::CapabilityUnavailable),
    }
}

pub fn stream(
    config: &Config,
    text: &str,
    operation: Operation,
    accept: impl FnMut(&[u8]) -> Result<(), Error>,
) -> Result<Summary, Error> {
    stream_observed(config, text, operation, accept, |_| {})
}

/// Reports only fixed local diagnostics for bounded-resource failures.
pub fn stream_observed(
    config: &Config,
    text: &str,
    operation: Operation,
    mut accept: impl FnMut(&[u8]) -> Result<(), Error>,
    issue: impl FnMut(&'static str),
) -> Result<Summary, Error> {
    // Reject an unhonourable delivery request before any provider work starts.
    config.delivery_mode()?;
    match &config.provider {
        ProviderSpec::Audiocpp(_) => {
            crate::audiocpp::stream_observed(config, text, operation, accept, issue)
        }
        ProviderSpec::Qwen(voice) => {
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
            let outcome = crate::qwen::synthesize(&provider, text, operation.clone());
            if let Some(error) = outcome.error {
                return Err(error);
            }
            let samples = outcome.samples.len() as u64;
            if outcome.sample_rate != 24000 || samples == 0 || samples > config.max_samples {
                return Err(Error::ProtocolError);
            }
            let complete_ms = started.elapsed().as_millis();
            for block in outcome.samples.chunks(2400) {
                operation.check()?;
                let pcm: Vec<u8> = block
                    .iter()
                    .flat_map(|sample| sample.to_le_bytes())
                    .collect();
                accept(&pcm)?;
            }
            Ok(Summary {
                samples,
                first_pcm_ms: complete_ms,
                complete_ms: started.elapsed().as_millis(),
                transport_eof_ms: complete_ms,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(delivery: &str) -> Config {
        serde_json::from_str(&format!(
            r#"{{"endpoint":"http://127.0.0.1:50000/v1","deadline_ms":30000,"max_samples":144000,
                "provider":{{"audiocpp":{{"model":"cosyvoice3","voice":"","language":"chinese"}}}},
                "delivery":"{delivery}"}}"#
        ))
        .unwrap()
    }

    #[test]
    fn current_providers_never_claim_streaming_and_reject_forced_streaming() {
        let auto = config("auto");
        assert!(!auto.provider.supports_streaming());
        assert_eq!(auto.delivery_mode(), Ok(DeliveryMode::Sentence));
        assert_eq!(
            config("sentence").delivery_mode(),
            Ok(DeliveryMode::Sentence)
        );
        assert_eq!(
            config("streaming").delivery_mode(),
            Err(Error::InvalidArgument)
        );
        assert!(
            serde_json::from_str::<Config>(
                r#"{"endpoint":"http://127.0.0.1:50000/v1","deadline_ms":30000,"max_samples":144000,
                "provider":{"audiocpp":{"model":"cosyvoice3","voice":"","language":"chinese"}},
                "delivery":"block"}"#
            )
            .is_err()
        );
    }

    #[test]
    fn legacy_config_without_delivery_still_resolves_to_sentence() {
        let legacy: Config = serde_json::from_str(
            r#"{"endpoint":"http://127.0.0.1:50000/v1","deadline_ms":30000,"max_samples":144000,
                "provider":{"audiocpp":{"model":"cosyvoice3","voice":"","language":"chinese"}}}"#,
        )
        .unwrap();
        assert_eq!(legacy.delivery, Delivery::Auto);
        assert_eq!(legacy.delivery_mode(), Ok(DeliveryMode::Sentence));
    }

    #[test]
    fn sealed_entries_stay_sentence_and_refuse_forced_streaming() {
        assert_eq!(config("auto").sealed_mode(), Ok(DeliveryMode::Sentence));
        assert_eq!(config("sentence").sealed_mode(), Ok(DeliveryMode::Sentence));
        assert_eq!(
            config("streaming").sealed_mode(),
            Err(Error::InvalidArgument)
        );
    }
}
