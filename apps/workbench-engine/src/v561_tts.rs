//! One speech entry point for every engine synthesis path.
//!
//! The local provider reports a completed receipt even when it stops after a
//! few tokens, so a successful transport is not evidence that the sentence was
//! spoken. Every caller goes through here so the same floor applies to warmup,
//! content preparation, live narration and the probes, and so a future retry
//! policy has exactly one place to live.
use nai_contracts::workbench::WorkbenchError as Error;
use nai_llm_openai::cosyvoice::{self, Config, Summary};
use nai_runtime_core::foundation::Operation;

pub fn stream(
    config: &Config,
    text: &str,
    operation: Operation,
    accept: &mut dyn FnMut(&[u8]) -> Result<(), Error>,
) -> Result<Summary, Error> {
    let summary = cosyvoice::stream(config, text, operation, &mut *accept)?;
    nai_runtime_core::tts::verify_duration(text, summary.samples)?;
    Ok(summary)
}
