//! One speech entry point for every engine synthesis path.
//!
//! The local provider reports a completed receipt even when it stops after a
//! few tokens, so a successful transport is not evidence that the sentence was
//! spoken. Every caller goes through here so the same floor applies to warmup,
//! content preparation, live narration and the probes, and so the retry policy
//! has exactly one place to live.
use nai_contracts::workbench::WorkbenchError as Error;
use nai_llm_openai::cosyvoice::{self, Config, Summary};
use nai_runtime_core::foundation::Operation;

/// Retry ceiling for transient synthesis collapses. The original 3/10 single-attempt
/// measurement described an earlier provider; on the current local CosyVoice3 the
/// output is deterministic per text, so very short texts (e.g. `好`, `不`, `哈哈`)
/// collapse on every attempt and five tries cannot recover them. The ceiling is kept
/// as-is so a genuinely transient provider can still recover, while
/// `verify_duration` never lets a near-silent clip pass as spoken; diagnose a
/// specific reply with `scripts/diagnose-tts-collapse.mjs --text "<reply>" --attempts 5`.
/// `Operation::check` still owns the deadline, so a slow sequence ends as
/// `DeadlineExceeded` rather than running on.
pub const MAX_ATTEMPTS: u32 = 5;

/// The adapter's own chunk size. A buffered attempt reaches the sink with the
/// block boundaries it would have had while streaming.
const CHUNK_BYTES: usize = 9600;

/// Runs one attempt at a time until the clip can hold `text`, and hands back
/// only the payload of an attempt that did. `attempt` returns that payload and
/// the number of samples it accounts for - for `stream` that is what actually
/// reached the sink, so a rejected attempt has no lasting effect to take back.
/// `operation` bounds the whole sequence, not one attempt.
pub fn verified<T>(
    text: &str,
    operation: &Operation,
    mut attempt: impl FnMut(&Operation) -> Result<(T, u64), Error>,
) -> Result<(T, u64), Error> {
    let mut tries = 0;
    loop {
        tries += 1;
        operation.check()?;
        let (value, samples) = attempt(operation)?;
        match nai_runtime_core::tts::verify_duration(text, samples) {
            Ok(()) => return Ok((value, samples)),
            Err(Error::Truncated) if tries < MAX_ATTEMPTS => {}
            Err(error) => return Err(error),
        }
    }
}

pub fn stream(
    config: &Config,
    text: &str,
    operation: Operation,
    accept: &mut dyn FnMut(&[u8]) -> Result<(), Error>,
) -> Result<Summary, Error> {
    stream_observed(config, text, operation, accept, |_| {})
}

pub fn stream_observed(
    config: &Config,
    text: &str,
    operation: Operation,
    accept: &mut dyn FnMut(&[u8]) -> Result<(), Error>,
    mut issue: impl FnMut(&'static str),
) -> Result<Summary, Error> {
    // The floor is monotone - samples only accumulate - so once a clip holds
    // enough of them the verdict can no longer turn out short, and the rest can
    // go straight to the sink. Only the part before that point has to be held,
    // which is a fraction of a sentence rather than all of it, and a rejected
    // attempt still never reaches the sink, so a retry keeps starting from
    // silence instead of after a half-spoken sentence.
    let floor = nai_runtime_core::tts::minimum_samples(text).max(1);
    let (summary, _) = verified(text, &operation, |operation| {
        let mut held: Vec<u8> = Vec::new();
        let mut speaking = false;
        let mut forwarded = 0u64;
        let summary = cosyvoice::stream_observed(
            config,
            text,
            operation.clone(),
            &mut |part: &[u8]| {
                if speaking {
                    forwarded += (part.len() / 2) as u64;
                    return accept(part);
                }
                held.extend_from_slice(part);
                let buffered = (held.len() / 2) as u64;
                if buffered >= floor {
                    speaking = true;
                    forwarded = buffered;
                    for chunk in held.chunks(CHUNK_BYTES) {
                        accept(chunk)?;
                    }
                    held.clear();
                }
                Ok(())
            },
            &mut issue,
        )?;
        // Only what actually reached the sink counts. If the floor was never
        // crossed nothing was delivered, and reporting the provider's own
        // length here would let a silent sentence pass as a spoken one.
        Ok((summary, forwarded))
    })?;
    Ok(summary)
}
