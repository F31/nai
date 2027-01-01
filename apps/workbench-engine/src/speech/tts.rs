//! One speech entry point for every engine synthesis path.
//!
//! The local provider reports a completed receipt even when it stops after a
//! few tokens, so a successful transport is not evidence that the sentence was
//! spoken. Every caller goes through here so the same floor applies to warmup,
//! content preparation, live narration and the probes, and so the retry policy
//! has exactly one place to live. Live sinks use `stream`, which honours the
//! configured delivery; entries that buffer the whole clip before release use
//! `sealed`, which is always sentence-verified.
use nai_contracts::workbench::WorkbenchError as Error;
use nai_llm_openai::cosyvoice::{self, Config, Summary};
use nai_runtime_core::foundation::Operation;
use nai_runtime_core::tts::DeliveryMode;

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

/// Live release: the sink starts playing as soon as the resolved policy allows,
/// so `auto` follows the provider's incrementality (see `sealed` below for the
/// entries that can never benefit from it).
pub fn stream(
    config: &Config,
    text: &str,
    operation: Operation,
    accept: &mut dyn FnMut(&[u8]) -> Result<(), Error>,
) -> Result<Summary, Error> {
    match config.delivery_mode()? {
        DeliveryMode::Sentence => sentence_release(
            text,
            operation,
            accept,
            |op, sink, issue| cosyvoice::stream_observed(config, text, op.clone(), sink, issue),
            &mut |_| {},
        ),
        DeliveryMode::Streaming => direct_release(config, text, operation, accept),
    }
}

/// Sealed entries buffer the whole clip before they can play, store or discard
/// it, so incremental release cannot shorten them: `auto` stays sentence-verified
/// and an explicit streaming request fails before any provider work.
pub fn sealed(
    config: &Config,
    text: &str,
    operation: Operation,
    accept: &mut dyn FnMut(&[u8]) -> Result<(), Error>,
) -> Result<Summary, Error> {
    sealed_observed(config, text, operation, accept, |_| {})
}

pub fn sealed_observed(
    config: &Config,
    text: &str,
    operation: Operation,
    accept: &mut dyn FnMut(&[u8]) -> Result<(), Error>,
    mut issue: impl FnMut(&'static str),
) -> Result<Summary, Error> {
    config.sealed_mode()?;
    sentence_release(
        text,
        operation,
        accept,
        |op, sink, issue| cosyvoice::sealed_observed(config, text, op.clone(), sink, issue),
        &mut issue,
    )
}

/// Sentence release: hold until the clip proves it can hold the sentence and
/// retry collapses. The floor is monotone - samples only accumulate - so once a
/// clip holds enough of them the verdict can no longer turn out short, and the
/// rest can go straight to the sink. Only the part before that point has to be
/// held, which is a fraction of a sentence rather than all of it, and a
/// rejected attempt still never reaches the sink, so a retry keeps starting
/// from silence instead of after a half-spoken sentence. `synth` is the
/// provider transport: live entries hand in the policy-dispatched one, sealed
/// entries the complete-clip one.
fn sentence_release(
    text: &str,
    operation: Operation,
    accept: &mut dyn FnMut(&[u8]) -> Result<(), Error>,
    mut synth: impl FnMut(
        &Operation,
        &mut dyn FnMut(&[u8]) -> Result<(), Error>,
        &mut dyn FnMut(&'static str),
    ) -> Result<Summary, Error>,
    issue: &mut dyn FnMut(&'static str),
) -> Result<Summary, Error> {
    let floor = nai_runtime_core::tts::minimum_samples(text).max(1);
    let (summary, _) = verified(text, &operation, |operation| {
        let mut held: Vec<u8> = Vec::new();
        let mut speaking = false;
        let mut forwarded = 0u64;
        let summary = synth(
            operation,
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
            &mut *issue,
        )?;
        // Only what actually reached the sink counts. If the floor was never
        // crossed nothing was delivered, and reporting the provider's own
        // length here would let a silent sentence pass as a spoken one.
        Ok((summary, forwarded))
    })?;
    Ok(summary)
}

/// Streaming release: hand every block to the sink as it arrives. Nothing can
/// be taken back once released, so a clip that ends short fails explicitly and
/// is never retried; only the bytes that actually reached the sink count.
fn direct_release(
    config: &Config,
    text: &str,
    operation: Operation,
    accept: &mut dyn FnMut(&[u8]) -> Result<(), Error>,
) -> Result<Summary, Error> {
    direct(
        text,
        |sink| cosyvoice::stream_observed(config, text, operation, |part| sink(part), |_| {}),
        accept,
    )
}

/// Forward each block unchanged, then judge the sentence by the bytes that
/// actually reached the sink. The producer is injected so the release rule is
/// testable without a real streaming provider.
fn direct<S>(
    text: &str,
    produce: impl FnOnce(&mut dyn FnMut(&[u8]) -> Result<(), Error>) -> Result<S, Error>,
    accept: &mut dyn FnMut(&[u8]) -> Result<(), Error>,
) -> Result<S, Error> {
    let mut forwarded = 0u64;
    let summary = produce(&mut |part| {
        forwarded += (part.len() / 2) as u64;
        accept(part)
    })?;
    nai_runtime_core::tts::verify_duration(text, forwarded)?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two CJK characters: the speech floor is 2 * 6 * 240 = 2,880 samples.
    const SENTENCE: &str = "你好";

    fn config(delivery: nai_runtime_core::tts::Delivery) -> Config {
        config_of(false, delivery)
    }

    fn config_of(streaming: bool, delivery: nai_runtime_core::tts::Delivery) -> Config {
        Config {
            endpoint: "http://127.0.0.1:50000/v1".into(),
            deadline_ms: 30_000,
            max_samples: 144_000,
            lookahead: Default::default(),
            delivery,
            provider: nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(
                nai_llm_openai::audiocpp::AudiocppVoice {
                    model: "cosyvoice3".into(),
                    voice: String::new(),
                    language: "chinese".into(),
                    streaming,
                },
            ),
        }
    }

    fn summary(samples: u64) -> Summary {
        Summary {
            samples,
            first_pcm_ms: 1,
            complete_ms: 2,
            transport_eof_ms: 2,
        }
    }

    #[test]
    fn direct_release_forwards_every_block_and_accepts_a_full_sentence() {
        let mut played = Vec::new();
        let outcome = direct(
            SENTENCE,
            |sink| {
                sink(&[1u8; 3000])?;
                sink(&[2u8; 3000])?;
                Ok(summary(3000))
            },
            &mut |part| {
                played.extend_from_slice(part);
                Ok(())
            },
        );
        assert_eq!(outcome.unwrap().samples, 3000);
        assert_eq!(played.len(), 6000);
        assert_eq!(played[..3000], vec![1u8; 3000][..]);
        assert_eq!(played[3000..], vec![2u8; 3000][..]);
    }

    #[test]
    fn direct_release_rejects_a_short_tail_after_audio_is_already_released() {
        let mut played = Vec::new();
        let outcome = direct(
            SENTENCE,
            |sink| {
                sink(&[7u8; 100])?;
                // The provider claims a long clip; only what was forwarded counts.
                Ok(summary(1_000_000))
            },
            &mut |part| {
                played.extend_from_slice(part);
                Ok(())
            },
        );
        assert!(matches!(outcome, Err(Error::Truncated)));
        // The block already reached the sink; a streaming failure cannot roll it back.
        assert_eq!(played.len(), 100);
    }

    #[test]
    fn direct_release_propagates_a_sink_failure_without_judging_the_sentence() {
        let outcome = direct(
            SENTENCE,
            |sink| {
                sink(&[1u8; 3000])?;
                sink(&[1u8; 3000])
            },
            &mut |_| Err(Error::ResourceExhausted),
        );
        assert!(matches!(outcome, Err(Error::ResourceExhausted)));
    }

    #[test]
    fn sealed_entry_refuses_forced_streaming_before_any_provider_work() {
        // No TTS server runs on this endpoint: reaching the provider would be
        // CapabilityUnavailable, so InvalidArgument proves the refusal is
        // decided by the sealed policy alone.
        let mut accepted = 0usize;
        let outcome = sealed_observed(
            &config(nai_runtime_core::tts::Delivery::Streaming),
            SENTENCE,
            Operation::model_task(1000).unwrap(),
            &mut |_| {
                accepted += 1;
                Ok(())
            },
            |_| {},
        );
        assert!(matches!(outcome, Err(Error::InvalidArgument)));
        assert_eq!(accepted, 0);
    }

    #[test]
    fn a_forced_streaming_preference_is_refused_without_a_capable_provider() {
        let mut accepted = 0usize;
        let outcome = stream(
            &config(nai_runtime_core::tts::Delivery::Streaming),
            SENTENCE,
            Operation::model_task(1000).unwrap(),
            &mut |_| {
                accepted += 1;
                Ok(())
            },
        );
        assert!(matches!(outcome, Err(Error::InvalidArgument)));
        assert_eq!(accepted, 0);
    }

    #[test]
    fn a_sealed_entry_refuses_forced_streaming_even_when_the_provider_can_stream() {
        let mut accepted = 0usize;
        let outcome = sealed_observed(
            &config_of(true, nai_runtime_core::tts::Delivery::Streaming),
            SENTENCE,
            Operation::model_task(1000).unwrap(),
            &mut |_| {
                accepted += 1;
                Ok(())
            },
            |_| {},
        );
        assert!(matches!(outcome, Err(Error::InvalidArgument)));
        assert_eq!(accepted, 0);
    }
}
