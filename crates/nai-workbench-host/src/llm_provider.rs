//! LLM façade for the desktop shell. The shell runs model checks, live chat,
//! FAQ selection and story completions, and stores API keys in the OS
//! credential store — all behind host names so it never links the adapter
//! crate directly (S2 adapter redline, ADR 0230). Request/result data shapes
//! come from `nai-contracts` and are forwarded unchanged; the credential and
//! vault modules are re-exported verbatim (single source, no mirrored drift),
//! and the run entry points keep the adapter's result shape so the shell maps
//! error strings onto its own codes exactly as before.

use nai_contracts::workbench::{LlmWorkerRequest, LlmWorkerResult, WorkbenchError as Error};
use nai_runtime_core::foundation::Operation;

pub use nai_llm_openai::{credential, vault};

pub use nai_llm_openai::transcribe::{AUDIO_MAX_BYTES, TranscribeRequest, Transcription};

/// Bounded speech-to-text upload through the OpenAI-compatible
/// `/audio/transcriptions` endpoint of the configured model gateway.
pub fn transcribe(request: TranscribeRequest<'_>, cancel: Operation) -> Transcription {
    nai_llm_openai::transcribe::transcribe(request, cancel)
}

/// Validates a base URL exactly like the engine's run path and returns its
/// normalized path, so the shell can reject full `.../chat/completions`
/// endpoints without naming the adapter's URL type.
pub fn endpoint_path(value: &str, allow_loopback: bool) -> Result<String, Error> {
    nai_llm_openai::endpoint(value, allow_loopback).map(|url| url.path().to_owned())
}

/// Fixed-budget model call (three-second connect budget, 256-token cap).
pub fn run(request: LlmWorkerRequest, cancel: Operation, allow_loopback: bool) -> LlmWorkerResult {
    nai_llm_openai::run(request, cancel, allow_loopback)
}

/// Caller-bounded connect budget variant used by live chat, FAQ selection and
/// story completions.
pub fn run_with_connect_budget(
    request: LlmWorkerRequest,
    cancel: Operation,
    allow_loopback: bool,
    connect_ms: u32,
) -> LlmWorkerResult {
    nai_llm_openai::run_with_connect_budget(request, cancel, allow_loopback, connect_ms)
}

/// Fixed-budget model call through an explicit proxy (loopback stays direct).
pub fn run_via(
    request: LlmWorkerRequest,
    cancel: Operation,
    allow_loopback: bool,
    proxy: Option<&str>,
) -> LlmWorkerResult {
    nai_llm_openai::run_via(request, cancel, allow_loopback, proxy)
}

/// Caller-bounded connect budget through an explicit proxy (loopback stays
/// direct).
pub fn run_via_connect_budget(
    request: LlmWorkerRequest,
    cancel: Operation,
    allow_loopback: bool,
    connect_ms: u32,
    proxy: Option<&str>,
) -> LlmWorkerResult {
    nai_llm_openai::run_via_connect_budget(request, cancel, allow_loopback, connect_ms, proxy)
}

/// Validates an explicit proxy URL exactly like the engine's run path.
pub fn validate_proxy(value: &str) -> Result<(), Error> {
    nai_llm_openai::validate_proxy(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_path_forwards_engine_validation() {
        assert_eq!(
            endpoint_path("http://127.0.0.1:11434/v1", true).unwrap(),
            "/v1"
        );
        assert_eq!(
            endpoint_path("https://example.invalid/v1/chat/completions", false).unwrap(),
            "/v1/chat/completions"
        );
        for bad in [
            "http://example.com/v1",
            "https://user:secret@example.com/v1",
            "https://example.com/v1?key=test",
            "not a url",
        ] {
            assert!(endpoint_path(bad, true).is_err(), "{bad}");
        }
    }
}
