//! Silent bounded preparation only. No device, media cache or playback permission.
use nai_contracts::workbench::WorkbenchError as Error;
use nai_llm_openai::cosyvoice::{self, Config, Summary};
use nai_runtime_core::foundation::Operation;
use std::time::Instant;

pub fn validate_text(text: &str) -> Result<(), Error> {
    if text.trim().is_empty() || text.chars().count() > 64 {
        return Err(Error::InvalidArgument);
    }
    Ok(())
}

pub fn prepare(
    config: &Config,
    text: &str,
    parent: &Operation,
    attempts: &mut u32,
) -> Result<Summary, Error> {
    prepare_with(
        config,
        text,
        parent,
        attempts,
        |config, operation| cosyvoice::wait_idle(config, operation.clone()),
        |config, text, op, accept| cosyvoice::stream(config, text, op, accept),
    )
}

/// Warmup has no release surface - its sink discards every sample - so the
/// delivery preference cannot change what a listener would get. The transport
/// therefore follows the same dispatch as the live path: `auto` and an explicit
/// `streaming` request both exercise the incremental transport when the
/// provider really streams, which is the path a streaming session will use.
/// An unhonourable request (explicit `streaming` on a provider without real
/// incrementality) still fails here, before any provider work.
pub fn prepare_with(
    config: &Config,
    text: &str,
    parent: &Operation,
    attempts: &mut u32,
    wait: impl Fn(&Config, &Operation) -> Result<(), Error>,
    mut synth: impl FnMut(
        &Config,
        &str,
        Operation,
        &mut dyn FnMut(&[u8]) -> Result<(), Error>,
    ) -> Result<Summary, Error>,
) -> Result<Summary, Error> {
    validate_text(text)?;
    config.delivery_mode()?;
    let operation = parent.model_child(config.deadline_ms)?;
    // A previous cancelled delivery may still be draining on the single server.
    // Waiting does not issue another synthesis or reset the child deadline.
    wait(config, &operation)?;
    // Warmup owns its own counter, so it counts the requests it really issued:
    // a collapsed clip is synthesised again, which is one more model call than
    // the single silent delivery this used to be. Its sink discards every
    // sample, so no listener-facing release policy is at stake; the
    // sentence-verified rule (the clip must hold the sentence) stays.
    let (summary, _) = crate::speech::tts::verified(text, &operation, |operation| {
        *attempts += 1;
        discard(
            config,
            text,
            operation.clone(),
            |config, text, op, accept| synth(config, text, op, accept),
        )
    })?;
    Ok(summary)
}

/// One silent delivery. A clip too short for the sentence is not judged here:
/// the shared entry point owns that verdict, and it needs the sample count to
/// decide whether another attempt is worth it.
fn discard(
    config: &Config,
    text: &str,
    operation: Operation,
    synth: impl FnOnce(
        &Config,
        &str,
        Operation,
        &mut dyn FnMut(&[u8]) -> Result<(), Error>,
    ) -> Result<Summary, Error>,
) -> Result<(Summary, u64), Error> {
    validate_text(text)?;
    operation.check()?;
    let mut bounded = config.clone();
    bounded.max_samples = bounded.max_samples.min(144000);
    if bounded.max_samples == 0 {
        return Err(Error::InvalidArgument);
    }
    let mut samples = 0u64;
    let began = Instant::now();
    let mut first = None;
    let summary = synth(&bounded, text, operation.clone(), &mut |bytes| {
        operation.check()?;
        if bytes.is_empty()
            || !bytes.len().is_multiple_of(2)
            || bytes.len() as u64 / 2 > bounded.max_samples - samples
        {
            return Err(Error::ProtocolError);
        }
        samples += bytes.len() as u64 / 2;
        first.get_or_insert(began.elapsed().as_millis());
        Ok(()) // Drop this borrowed chunk; never open a device or retain PCM.
    })?;
    operation.check()?;
    if first.is_none() || samples == 0 || summary.samples != samples {
        return Err(Error::ProtocolError);
    }
    Ok((summary, samples))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config() -> Config {
        Config {
            endpoint: "http://127.0.0.1:50000/v1".into(),
            deadline_ms: 1000,
            max_samples: 480000,
            lookahead: Default::default(),
            delivery: Default::default(),
            provider: nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(
                nai_llm_openai::audiocpp::AudiocppVoice {
                    model: "cosyvoice3".into(),
                    voice: "".into(),
                    language: "chinese".into(),
                    streaming: false,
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
    /// What `prepare` does around one attempt, so a unit test can see the same
    /// verdict without a second copy of the retry policy.
    fn prepared(
        text: &str,
        operation: Operation,
        mut synth: impl FnMut(
            &Config,
            &str,
            Operation,
            &mut dyn FnMut(&[u8]) -> Result<(), Error>,
        ) -> Result<Summary, Error>,
    ) -> Result<Summary, Error> {
        crate::speech::tts::verified(text, &operation, |operation| {
            discard(&config(), text, operation.clone(), &mut synth)
        })
        .map(|(summary, _)| summary)
    }
    #[test]
    fn silence_discards_all_chunks_and_requires_complete_sample_count() {
        let floor = nai_runtime_core::tts::minimum_samples("语音准备。");
        assert!(floor > 4800);
        let result = prepared(
            "语音准备。",
            Operation::model_task(1000).unwrap(),
            |cfg, _, _, push| {
                assert_eq!(cfg.max_samples, 144000);
                push(&vec![1; 9600])?;
                push(&vec![2; (floor as usize - 4800) * 2])?;
                Ok(summary(floor))
            },
        )
        .unwrap();
        assert_eq!(result.samples, floor);
        // A complete receipt for a clip too short to hold the sentence is not
        // a prepared voice; repeating the same collapse never becomes one.
        let result = prepared(
            "语音准备。",
            Operation::model_task(1000).unwrap(),
            |_, _, _, push| {
                push(&vec![1; 9600])?;
                Ok(summary(4800))
            },
        );
        assert!(matches!(result, Err(Error::Truncated)));
        // A provider summary that disagrees with what was delivered stays a
        // protocol fault, never a shortened but accepted preparation.
        let result = prepared(
            "准备。",
            Operation::model_task(1000).unwrap(),
            |_, _, _, push| {
                push(&vec![1; 3360 * 2])?;
                Ok(summary(3361))
            },
        );
        assert!(matches!(result, Err(Error::ProtocolError)));
    }
    #[test]
    fn cancellation_during_and_after_delivery_cannot_become_prepared() {
        for during in [true, false] {
            let op = Operation::model_task(1000).unwrap();
            let cancel = op.clone();
            let result = prepared("准备。", op, |_, _, _, push| {
                push(&[1, 0])?;
                cancel.cancel();
                if during {
                    push(&[2, 0])?;
                }
                Ok(summary(1))
            });
            assert!(matches!(result, Err(Error::Cancelled)));
        }
    }
    #[test]
    fn invalid_text_or_cancelled_parent_never_calls_synthesis() {
        for text in [" ".to_string(), "字".repeat(65)] {
            assert!(
                prepared(
                    &text,
                    Operation::model_task(1000).unwrap(),
                    |_, _, _, _| panic!("must not call")
                )
                .is_err()
            );
        }
        let op = Operation::model_task(1000).unwrap();
        op.cancel();
        assert!(prepared("准备。", op, |_, _, _, _| panic!("must not call")).is_err());
    }
    #[test]
    fn malformed_or_over_budget_pcm_and_provider_failure_are_rejected() {
        for bytes in [vec![], vec![1], vec![0; 288002]] {
            assert!(
                prepared(
                    "准备。",
                    Operation::model_task(1000).unwrap(),
                    |_, _, _, push| {
                        push(&bytes)?;
                        Ok(summary(1))
                    }
                )
                .is_err()
            );
        }
        assert!(matches!(
            prepared(
                "准备。",
                Operation::model_task(1000).unwrap(),
                |_, _, _, _| Err(Error::CapabilityUnavailable)
            ),
            Err(Error::CapabilityUnavailable)
        ));
    }
    #[test]
    fn an_unhonourable_streaming_request_is_refused_before_provider_work() {
        let mut config = config();
        config.delivery = nai_runtime_core::tts::Delivery::Streaming;
        let mut attempts = 0;
        let outcome = prepare(
            &config,
            "准备。",
            &Operation::model_task(1000).unwrap(),
            &mut attempts,
        );
        assert!(matches!(outcome, Err(Error::InvalidArgument)));
        assert_eq!(attempts, 0);
    }

    #[test]
    fn a_streaming_warmup_follows_the_live_dispatch_into_the_discard_sink() {
        let mut config = config();
        config.delivery = nai_runtime_core::tts::Delivery::Streaming;
        config.provider = nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(
            nai_llm_openai::audiocpp::AudiocppVoice {
                model: "qwen3-base-stream".into(),
                voice: "".into(),
                language: "chinese".into(),
                streaming: true,
            },
        );
        let mut attempts = 0;
        let mut calls = 0;
        let text = "语音准备。";
        let floor = nai_runtime_core::tts::minimum_samples(text);
        let outcome = prepare_with(
            &config,
            text,
            &Operation::model_task(1000).unwrap(),
            &mut attempts,
            |_, _| Ok(()),
            |config, _, _, push| {
                calls += 1;
                // The same bounded budget and even-chunk rules as any attempt.
                assert_eq!(config.max_samples, 144000);
                push(&vec![1; 9600])?;
                push(&vec![2; (floor as usize - 4800) * 2])?;
                Ok(summary(floor))
            },
        );
        assert_eq!(calls, 1);
        assert_eq!(attempts, 1);
        assert_eq!(outcome.unwrap().samples, floor);
    }
}
