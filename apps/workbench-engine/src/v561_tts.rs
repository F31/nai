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

/// A single attempt delivered a usable clip in 3 of 10 measured runs, and three
/// attempts in 6 of 10, so a collapse says little about the next try. The cheap
/// case is the collapse itself - it stops early, in about two seconds - so the
/// ceiling is five attempts, which is about four in five if the attempts are
/// independent. `Operation::check` still owns the deadline, so a slow sequence
/// ends as `DeadlineExceeded` rather than running on.
pub const MAX_ATTEMPTS: u32 = 5;

/// The adapter's own chunk size. A buffered attempt reaches the sink with the
/// block boundaries it would have had while streaming.
const CHUNK_BYTES: usize = 9600;

/// Runs one attempt at a time until the clip can hold `text`, and hands back
/// only the payload of an attempt that did. `attempt` must return the payload
/// and the sample count it produced; it must be free of effects the caller
/// cannot take back, because a rejected attempt is thrown away rather than
/// played. `operation` bounds the whole sequence, not one attempt.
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
    // Length is only known at EOS, and a caller's sink cannot be rewound once
    // it has played something. So the attempt is held here and only a clip that
    // can still hold the sentence is forwarded: a retry then starts from
    // silence instead of after a half-spoken sentence. The adapter already
    // refuses more than `config.max_samples`, which bounds what is held at
    // twice that many bytes.
    let ((held, summary), _) = verified(text, &operation, |operation| {
        let mut held = Vec::new();
        let summary = cosyvoice::stream(config, text, operation.clone(), &mut |part: &[u8]| {
            held.extend_from_slice(part);
            Ok(())
        })?;
        let samples = summary.samples;
        Ok(((held, summary), samples))
    })?;
    for part in held.chunks(CHUNK_BYTES) {
        accept(part)?;
    }
    Ok(summary)
}
