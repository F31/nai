use serde::{Deserialize, Serialize};
use std::{io::Write, path::Path};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    endpoint: String,
    #[serde(default)]
    provider: Option<nai_llm_openai::cosyvoice::ProviderSpec>,
    #[serde(default)]
    delivery: nai_runtime_core::tts::Delivery,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Read,
    Check { draft: Draft },
    Save { name: String, draft: Draft },
    Activate { name: String },
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    active: Option<String>,
    models: std::collections::BTreeMap<String, Draft>,
}

impl Catalog {
    pub fn from_value(value: serde_json::Value) -> Result<Self, &'static str> {
        if value.get("models").is_some() {
            let catalog: Self = serde_json::from_value(value).map_err(|_| "TTS_CONFIG_INVALID")?;
            if catalog.models.len() > 8 || catalog.active().is_none() {
                return Err("TTS_CONFIG_INVALID");
            }
            return Ok(catalog);
        }
        let draft: Draft = serde_json::from_value(value).map_err(|_| "TTS_CONFIG_INVALID")?;
        let mut catalog = Self::default();
        let title = match &draft.provider {
            Some(nai_llm_openai::cosyvoice::ProviderSpec::Qwen(_)) => "Qwen3-TTS 默认",
            Some(nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(_)) => "audiocpp 默认",
            None => "TTS 默认",
        };
        catalog.save(title.into(), draft);
        Ok(catalog)
    }

    pub fn active(&self) -> Option<&Draft> {
        self.models.get(self.active.as_ref()?)
    }

    fn save(&mut self, name: String, draft: Draft) {
        if self.active.is_none() {
            self.active = Some(name.clone());
        }
        self.models.insert(name, draft);
    }

    pub fn save_checked(&mut self, name: String, draft: Draft) -> Result<(), &'static str> {
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > 40
            || name.chars().any(char::is_control)
            || (!self.models.contains_key(name) && self.models.len() >= 8)
        {
            return Err("TTS_MODEL_NAME_INVALID");
        }
        draft.config()?;
        self.save(name.to_owned(), draft);
        Ok(())
    }

    pub fn activate(&mut self, name: String) -> Result<(), &'static str> {
        self.models
            .get(&name)
            .ok_or("TTS_MODEL_NAME_INVALID")?
            .config()?;
        self.active = Some(name);
        Ok(())
    }

    /// Names of saved configs whose audiocpp voice selects this preset; used
    /// by the voice library to gate deletion honestly.
    pub fn audiocpp_voice_references(&self, preset: &str) -> Vec<String> {
        self.models
            .iter()
            .filter(|(_, draft)| {
                matches!(
                    &draft.provider,
                    Some(nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(voice))
                        if !voice.voice.is_empty() && voice.voice == preset
                )
            })
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// The audiocpp model id of the active config, when it is an audiocpp
    /// profile; voice presets are model-scoped in the server config.
    pub fn active_audiocpp_model(&self) -> Option<String> {
        match &self.active()?.provider {
            Some(nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(voice)) => {
                Some(voice.model.clone())
            }
            _ => None,
        }
    }
}

impl Draft {
    pub fn config(&self) -> Result<serde_json::Value, &'static str> {
        let provider = self.provider.as_ref().ok_or("TTS_CONFIG_INCOMPLETE")?;
        match provider {
            nai_llm_openai::cosyvoice::ProviderSpec::Qwen(qwen) => qwen
                .config(&self.endpoint, 30000)
                .map_err(|_| "TTS_CONFIG_INVALID")?,
            nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(voice) => voice
                .config(&self.endpoint, 30000)
                .map_err(|_| "TTS_CONFIG_INVALID")?,
        };
        Ok(serde_json::json!({
            "endpoint": self.endpoint, "provider": provider,
            "delivery": self.delivery,
            "deadline_ms": 30000, "max_samples": 144000
        }))
    }

    pub fn session_config(&self, voice_only: bool) -> Result<serde_json::Value, &'static str> {
        let mut config = self.config()?;
        if voice_only && matches!(self.provider, Some(nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(_))) {
            config["deadline_ms"] = 45_000.into();
            config["max_samples"] = 480_000.into();
            config["lookahead"] = serde_json::json!({
                "max_sentence_samples": 240_000, "max_sentences": 8
            });
        }
        Ok(config)
    }

    pub fn health(&self) -> Result<(), &'static str> {
        self.config()?;
        match self.provider.as_ref().ok_or("TTS_CONFIG_INCOMPLETE")? {
            nai_llm_openai::cosyvoice::ProviderSpec::Qwen(qwen) => qwen
                .check(&self.endpoint, 30000)
                .map_err(|_| "TTS_QWEN_CHECK_FAILED"),
            nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(voice) => voice
                .check(&self.endpoint, 30000)
                .map_err(|_| "TTS_AUDIOCPP_CHECK_FAILED"),
        }
    }

    /// Probe the configured service for its selectable voices. Both providers
    /// answer from their live HTTP API; nothing is fabricated when the list
    /// is empty (server default preset only).
    pub fn list_voices(&self) -> Result<Vec<String>, &'static str> {
        match self.provider.as_ref().ok_or("TTS_CONFIG_INCOMPLETE")? {
            nai_llm_openai::cosyvoice::ProviderSpec::Qwen(qwen) => {
                let config = qwen
                    .config(&self.endpoint, 30000)
                    .map_err(|_| "TTS_CONFIG_INVALID")?;
                nai_llm_openai::qwen::discover(&config)
                    .map(|info| info.voices)
                    .map_err(|_| "TTS_QWEN_CHECK_FAILED")
            }
            nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(voice) => {
                voice
                    .config(&self.endpoint, 30000)
                    .map_err(|_| "TTS_CONFIG_INVALID")?;
                nai_llm_openai::audiocpp::list_voices(&self.endpoint)
                    .map_err(|_| "TTS_AUDIOCPP_CHECK_FAILED")
            }
        }
    }
}

pub fn staged(
    dir: &Path,
    value: &impl Serialize,
) -> Result<tempfile::NamedTempFile, &'static str> {
    let io = "TTS_CONFIG_IO";
    let mut temporary = tempfile::NamedTempFile::new_in(dir).map_err(|_| io)?;
    serde_json::to_writer(&mut temporary, value).map_err(|_| io)?;
    temporary.flush().map_err(|_| io)?;
    temporary.as_file().sync_all().map_err(|_| io)?;
    Ok(temporary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retired_reference_shape_is_rejected_not_migrated() {
        // The cosyvoice multipart shape with request-scoped reference audio is
        // retired (ADR 0209); old stored values fail loudly.
        assert_eq!(
            Catalog::from_value(serde_json::json!({
                "endpoint": "http://127.0.0.1:50000/inference_zero_shot",
                "reference_file": "fixture.wav", "prompt_text": "<|endofprompt|>"
            }))
            .unwrap_err(),
            "TTS_CONFIG_INVALID"
        );
    }

    #[test]
    fn list_voices_requires_provider_and_survives_offline_service() {
        let incomplete: Draft = serde_json::from_value(serde_json::json!({
            "endpoint": "http://127.0.0.1:50000/v1"
        }))
        .unwrap();
        assert_eq!(incomplete.list_voices().unwrap_err(), "TTS_CONFIG_INCOMPLETE");
        // Nothing listens on the discard port: the probe must fail honestly,
        // never fabricate a voice list.
        let audiocpp: Draft = serde_json::from_value(serde_json::json!({
            "endpoint": "http://127.0.0.1:9/v1",
            "provider": {"audiocpp": {"model": "cosyvoice3", "voice": "", "language": "chinese"}}
        }))
        .unwrap();
        assert_eq!(audiocpp.list_voices().unwrap_err(), "TTS_AUDIOCPP_CHECK_FAILED");
        let qwen: Draft = serde_json::from_value(serde_json::json!({
            "endpoint": "http://127.0.0.1:9/v1",
            "provider": {"qwen": {"model": "qwen3-tts", "voice": "vivian", "language": "chinese"}}
        }))
        .unwrap();
        assert_eq!(qwen.list_voices().unwrap_err(), "TTS_QWEN_CHECK_FAILED");
    }

    #[test]
    fn delivery_defaults_to_auto_and_is_preserved_from_stored_config() {
        let default: Draft = serde_json::from_value(serde_json::json!({
            "endpoint": "http://127.0.0.1:50000/v1",
            "provider": {"audiocpp": {"model": "cosyvoice3", "voice": "", "language": "chinese"}}
        }))
        .unwrap();
        assert_eq!(default.config().unwrap()["delivery"], "auto");
        let streaming: Draft = serde_json::from_value(serde_json::json!({
            "endpoint": "http://127.0.0.1:50000/v1",
            "provider": {"audiocpp": {"model": "cosyvoice3", "voice": "", "language": "chinese"}},
            "delivery": "streaming"
        }))
        .unwrap();
        assert_eq!(streaming.config().unwrap()["delivery"], "streaming");
        assert!(
            serde_json::from_value::<Draft>(serde_json::json!({
                "endpoint": "http://127.0.0.1:50000/v1",
                "delivery": "block"
            }))
            .is_err()
        );
    }

    #[test]
    fn preserves_audiocpp_default_and_switches_to_saved_qwen() {
        let mut catalog = Catalog::from_value(serde_json::json!({
            "endpoint": "http://127.0.0.1:50000/v1",
            "provider": {"audiocpp": {"model": "cosyvoice3", "voice": "", "language": "chinese"}}
        }))
        .unwrap();
        assert!(matches!(
            catalog.active().unwrap().provider,
            Some(nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(_))
        ));
        let local = catalog.active().unwrap();
        assert_eq!(local.session_config(false).unwrap(), local.config().unwrap());
        let voice = local.session_config(true).unwrap();
        assert_eq!(voice["max_samples"], 480000);
        assert_eq!(voice["lookahead"]["max_sentence_samples"], 240000);
        let qwen = serde_json::from_value(serde_json::json!({
            "endpoint": "http://127.0.0.1:8000/v1",
            "provider": {"qwen": {"model": "qwen3-tts", "voice": "vivian", "language": "chinese"}}
        }))
        .unwrap();
        catalog.save_checked("Qwen 配置".into(), qwen).unwrap();
        assert!(matches!(
            catalog.active().unwrap().provider,
            Some(nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(_))
        ));
        catalog.activate("Qwen 配置".into()).unwrap();
        let reopened = Catalog::from_value(serde_json::to_value(catalog).unwrap()).unwrap();
        assert!(matches!(
            reopened.active().unwrap().provider,
            Some(nai_llm_openai::cosyvoice::ProviderSpec::Qwen(_))
        ));
        let hosted = reopened.active().unwrap();
        assert_eq!(hosted.session_config(true).unwrap(), hosted.config().unwrap());
        assert_eq!(reopened.models.len(), 2);
    }
}
