//! TTS provider façade for the desktop shell. The shell edits and probes TTS
//! provider settings, whose serde shapes are shared with the engine, so the
//! two data types are re-exported unchanged (single schema, no mirrored
//! drift) while every live HTTP probe runs behind a host function. The shell
//! sees only `nai_workbench_host::tts_provider` names (S2 adapter redline,
//! ADR 0227/0228); the error strings are the command surface's existing
//! codes, which the shell forwards verbatim.

use nai_contracts::workbench::WorkbenchError as Error;

pub use nai_llm_openai::cosyvoice::{Config, ProviderSpec};

const INCOMPLETE: &str = "TTS_CONFIG_INCOMPLETE";
const INVALID: &str = "TTS_CONFIG_INVALID";
const QWEN_CHECK: &str = "TTS_QWEN_CHECK_FAILED";
const AUDIOCPP_CHECK: &str = "TTS_AUDIOCPP_CHECK_FAILED";

/// Builds the provider's engine config for the endpoint, validating the spec
/// without contacting the service.
pub fn validate(
    endpoint: &str,
    deadline_ms: u32,
    provider: &ProviderSpec,
) -> Result<(), &'static str> {
    match provider {
        ProviderSpec::Qwen(qwen) => qwen.config(endpoint, deadline_ms),
        ProviderSpec::Audiocpp(voice) => voice.config(endpoint, deadline_ms),
    }
    .map(|_| ())
    .map_err(|_| INVALID)
}

/// Probes the configured provider for its selectable voices. Both providers
/// answer from their live HTTP API; nothing is fabricated when the list is
/// empty (server default preset only).
pub fn list_voices(
    endpoint: &str,
    provider: Option<&ProviderSpec>,
) -> Result<Vec<String>, &'static str> {
    match provider.ok_or(INCOMPLETE)? {
        ProviderSpec::Qwen(qwen) => {
            let config = qwen.config(endpoint, 30_000).map_err(|_| INVALID)?;
            nai_llm_openai::qwen::discover(&config)
                .map(|info| info.voices)
                .map_err(|_| QWEN_CHECK)
        }
        ProviderSpec::Audiocpp(voice) => {
            voice.config(endpoint, 30_000).map_err(|_| INVALID)?;
            nai_llm_openai::audiocpp::list_voices(endpoint).map_err(|_| AUDIOCPP_CHECK)
        }
    }
}

/// Health probe of the configured provider: first validates that the spec
/// can form a config, then checks the live service.
pub fn check(
    endpoint: &str,
    deadline_ms: u32,
    provider: Option<&ProviderSpec>,
) -> Result<(), &'static str> {
    let provider = provider.ok_or(INCOMPLETE)?;
    validate(endpoint, deadline_ms, provider)?;
    match provider {
        ProviderSpec::Qwen(qwen) => qwen.check(endpoint, deadline_ms).map_err(|_| QWEN_CHECK),
        ProviderSpec::Audiocpp(voice) => voice
            .check(endpoint, deadline_ms)
            .map_err(|_| AUDIOCPP_CHECK),
    }
}

/// audiocpp health probe, for the voice library's restart polling.
pub fn audiocpp_health(endpoint: &str) -> Result<(), &'static str> {
    nai_llm_openai::audiocpp::health(endpoint).map_err(|_| AUDIOCPP_CHECK)
}

/// audiocpp voice list, for the voice library's restart polling.
pub fn audiocpp_voices(endpoint: &str) -> Result<Vec<String>, &'static str> {
    nai_llm_openai::audiocpp::list_voices(endpoint).map_err(|_| AUDIOCPP_CHECK)
}

/// Setup check of a full speech config; the caller maps the adapter error
/// variants onto its own issue codes.
pub fn check_config(config: &Config) -> Result<(), Error> {
    match &config.provider {
        ProviderSpec::Qwen(qwen) => qwen.check(&config.endpoint, config.deadline_ms),
        ProviderSpec::Audiocpp(voice) => voice.check(&config.endpoint, config.deadline_ms),
    }
}
