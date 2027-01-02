//! One explicit audition per private child. Stop/EOF revokes before normal queues.
use crate::{
    audio::stream_audio::{Options, Report, audition_plan_in_task},
    live::tasks::Tasks,
};
use nai_contracts::{
    studio_audition::{Command, Event, Kind, Request, Timing},
    workbench::WorkbenchError,
};
use nai_llm_openai::cosyvoice::Config;
use prost::Message;
use std::{
    io::{Read, Write},
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

enum Input {
    Start(Request),
    Stop(u64),
    Fault,
    Done(Result<Report, &'static str>),
    PcmReady(u64, u64),
    PlaybackStarted(u64, u64, u64),
    Interject(u64, bool),
}
fn frame(input: &mut impl Read) -> Result<Option<Request>, ()> {
    let mut prefix = [0; 4];
    if input.read(&mut prefix[..1]).map_err(|_| ())? == 0 {
        return Ok(None);
    }
    input.read_exact(&mut prefix[1..]).map_err(|_| ())?;
    let n = u32::from_le_bytes(prefix) as usize;
    if n == 0 || n > 16384 {
        return Err(());
    }
    let mut bytes = vec![0; n];
    input.read_exact(&mut bytes).map_err(|_| ())?;
    Request::decode(bytes.as_slice()).map(Some).map_err(|_| ())
}
fn emit(
    out: &mpsc::SyncSender<Event>,
    sequence: u64,
    kind: Kind,
    code: &str,
    busy: bool,
    progress: Option<(u64, u64)>,
) -> Result<(), ()> {
    emit_timed(out, sequence, kind, code, busy, progress, None)
}

fn emit_timed(
    out: &mpsc::SyncSender<Event>,
    sequence: u64,
    kind: Kind,
    code: &str,
    busy: bool,
    progress: Option<(u64, u64)>,
    timing: Option<Timing>,
) -> Result<(), ()> {
    let event = Event {
        version: 1,
        request_sequence: sequence,
        task_id: 1,
        kind: kind as i32,
        code: code.into(),
        busy,
        samples: progress.map(|(samples, _)| samples),
        played_samples: progress.map(|(_, played)| played),
        config_selected: false,
        config_label: String::new(),
        timing,
    };
    #[cfg(debug_assertions)]
    let diagnostics = (std::env::var_os("NAI_TRACE_VOICE").as_deref()
        == Some(std::ffi::OsStr::new("1")))
    .then(std::io::stderr);
    #[cfg(not(debug_assertions))]
    let diagnostics = None::<std::io::Stderr>;
    emit_event_to(out, event, diagnostics)
}

fn emit_event_to(
    out: &mpsc::SyncSender<Event>,
    event: Event,
    mut diagnostics: Option<impl std::io::Write>,
) -> Result<(), ()> {
    out.try_send(event.clone()).map_err(|_| ())?;
    #[cfg(debug_assertions)]
    if let Some(sink) = diagnostics.as_mut() {
        trace_timed(sink, &event);
    }
    #[cfg(not(debug_assertions))]
    let _ = &mut diagnostics;
    Ok(())
}

// Local acceptance only. Never include viewer data, model output or credentials.
#[cfg(debug_assertions)]
fn trace_timed(out: &mut impl std::io::Write, event: &Event) {
    use std::time::{SystemTime, UNIX_EPOCH};
    let ms: u64 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map_or(0, |d| d.as_millis().try_into().unwrap_or(u64::MAX));
    let _ = writeln!(
        out,
        "voice-check {ms} audition={} {} kind={} busy={} samples={:?} played={:?}",
        event.request_sequence,
        event.code,
        event.kind,
        event.busy,
        event.samples,
        event.played_samples,
    );
}
pub fn run(config: PathBuf, audio: PathBuf) -> Result<(), &'static str> {
    run_with_mode(config, audio, false)
}
pub fn run_with_mode(
    config: PathBuf,
    audio: PathBuf,
    sealed_sentence: bool,
) -> Result<(), &'static str> {
    run_inner(config, audio, sealed_sentence).map_err(|_| "NAI_AUDITION_CONTROL_FAILED")
}
// Keep brief greetings intact. For longer local replies add soft boundaries
// only after clause punctuation, never inside a decimal, SKU or arbitrary word.
fn reply_script(
    text: &str,
    config: &Config,
    sealed: bool,
) -> Result<Option<String>, WorkbenchError> {
    if !sealed
        || !matches!(
            config.provider,
            nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(_)
        )
        || config.max_samples <= 144_000
    {
        return Ok(None);
    }
    if config.max_samples > 480_000 || text.chars().count() > 1024 {
        return Err(WorkbenchError::InvalidArgument);
    }
    let mut script = String::new();
    let mut size = 0;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        script.push(ch);
        size += 1;
        if matches!(ch, '。' | '！' | '？' | '!' | '?' | '；' | ';' | '\n') {
            size = 0;
        } else if size >= 8
            && (ch == '，' || (ch == ',' && chars.peek().is_some_and(|c| c.is_whitespace())))
        {
            script.push('\n');
            size = 0;
        }
    }
    let parts = config.lookahead.split(&script)?;
    Ok((parts.len() > 1 && text.chars().count() > 12).then_some(script))
}

// One sealed reply, with independent per-clause and aggregate bounds.
#[cfg(any(windows, test))]
fn assemble_reply(
    mut config: Config,
    text: &str,
    plan: Option<nai_runtime_core::script_preparation::Plan>,
    operation: &nai_runtime_core::foundation::Operation,
    mut synthesize: impl FnMut(
        &Config,
        &str,
        &mut dyn FnMut(&[u8]) -> Result<(), WorkbenchError>,
    ) -> Result<(u64, u128), &'static str>,
) -> Result<(Vec<u8>, u64), &'static str> {
    let local = matches!(
        config.provider,
        nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(_)
    );
    let total_limit = config
        .max_samples
        .min(if local { 480_000 } else { 144_000 });
    let segment_limit = if local {
        config.lookahead.max_sentence_samples.min(240_000)
    } else {
        144_000
    };
    let mut pcm = Vec::new();
    let mut first = None;
    loop {
        operation.check().map_err(|e| e.as_str_name())?;
        let ticket = match &plan {
            Some(plan) => match plan.take(false).map_err(|e| e.as_str_name())? {
                Some(ticket) => Some(ticket),
                None => break,
            },
            None => None,
        };
        let clause = ticket.as_ref().map_or(text, |t| t.text.as_str());
        let start = pcm.len();
        config.max_samples = segment_limit.min(total_limit.saturating_sub((start / 2) as u64));
        if config.max_samples == 0 {
            return Err("TTS_SEALED_BUFFER_LIMIT");
        }
        let end = start + config.max_samples as usize * 2;
        let (samples, first_ms) = synthesize(&config, clause, &mut |part| {
            operation.check()?;
            if !part.len().is_multiple_of(2) || part.len() > end - pcm.len() {
                return Err(WorkbenchError::ResourceExhausted);
            }
            pcm.extend_from_slice(part);
            Ok(())
        })?;
        operation.check().map_err(|e| e.as_str_name())?;
        if samples == 0 || samples != ((pcm.len() - start) / 2) as u64 {
            return Err(WorkbenchError::ProtocolError.as_str_name());
        }
        first.get_or_insert(first_ms);
        match (&plan, ticket) {
            (Some(plan), Some(ticket)) => plan.commit(&ticket).map_err(|e| e.as_str_name())?,
            _ => break,
        }
    }
    let first = first
        .and_then(|ms| u64::try_from(ms).ok())
        .ok_or("TIMING_INVALID")?;
    Ok((pcm, first))
}

#[cfg(windows)]
fn sealed_audition(
    config: Config,
    text: &str,
    plan: Option<nai_runtime_core::script_preparation::Plan>,
    audio: &std::path::Path,
    operation: nai_runtime_core::foundation::Operation,
    done: &mpsc::SyncSender<Input>,
    started: Instant,
) -> Result<Report, &'static str> {
    let (pcm, first) = assemble_reply(config, text, plan, &operation, |config, clause, append| {
        let mut issue = None;
        crate::speech::tts::sealed_observed(config, clause, operation.clone(), append, |code| {
            issue = Some(code)
        })
        .map(|s| (s.samples, s.first_pcm_ms))
        .map_err(|error| {
            issue.unwrap_or(match error {
                WorkbenchError::IoFailed => "TTS_IO_FAILED",
                WorkbenchError::ResourceExhausted => "TTS_SEALED_BUFFER_LIMIT",
                _ => error.as_str_name(),
            })
        })
    })?;
    operation.check().map_err(|error| error.as_str_name())?;
    let _ = done.send(Input::PcmReady((pcm.len() / 2) as u64, first));
    crate::audio::stream_audio::play_audition_pcm(pcm, audio, operation, 1, &|total, played| {
        let _ = done.send(Input::PlaybackStarted(total, played, elapsed_ms(started)));
    })
    .map_err(|error| match error {
        WorkbenchError::ResourceExhausted => "AUDIO_PLAYBACK_CAPACITY",
        WorkbenchError::IoFailed => "AUDIO_PLAYBACK_IO_FAILED",
        _ => error.as_str_name(),
    })
}
#[cfg(not(windows))]
fn sealed_audition(
    _: Config,
    _: &str,
    _: Option<nai_runtime_core::script_preparation::Plan>,
    _: &std::path::Path,
    _: nai_runtime_core::foundation::Operation,
    _: &mpsc::SyncSender<Input>,
    _: Instant,
) -> Result<Report, &'static str> {
    Err(WorkbenchError::CapabilityUnavailable.as_str_name())
}
fn elapsed_ms(started: Instant) -> u64 {
    started.elapsed().as_millis().try_into().unwrap_or(u64::MAX)
}
fn run_inner(config: PathBuf, audio: PathBuf, sealed_sentence: bool) -> Result<(), ()> {
    let mut raw = vec![];
    std::fs::File::open(config)
        .map_err(|_| ())?
        .take(32769)
        .read_to_end(&mut raw)
        .map_err(|_| ())?;
    if raw.len() > 32768 {
        return Err(());
    }
    let config: Config = serde_json::from_slice(&raw).map_err(|_| ())?;
    let mut tasks = Tasks::default();
    let stop = tasks.stop_handle();
    let input_stop = stop.clone();
    let (tx, rx) = mpsc::sync_channel(2);
    let input_tx = tx.clone();
    let shared_plan = std::sync::Arc::new(std::sync::Mutex::new(
        None::<nai_runtime_core::script_preparation::Plan>,
    ));
    let input_plan = shared_plan.clone();
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        let mut last = 0;
        loop {
            let value = match frame(&mut input) {
                Ok(Some(r)) if r.version == 1 && r.sequence == last + 1 && r.sequence <= 64 => r,
                _ => {
                    input_stop.stop();
                    let _ = input_tx.send(Input::Stop(last));
                    break;
                }
            };
            last = value.sequence;
            let message = match Command::try_from(value.command) {
                Ok(Command::Stop) if value.text.is_empty() => {
                    input_stop.stop();
                    Input::Stop(last)
                }
                Ok(Command::Start)
                    if !value.text.trim().is_empty() && value.text.chars().count() <= 1024 =>
                {
                    Input::Start(value)
                }
                Ok(Command::Interject)
                    if !value.text.trim().is_empty() && value.text.chars().count() <= 1024 =>
                {
                    let accepted = input_plan
                        .lock()
                        .ok()
                        .and_then(|p| p.as_ref().map(|p| p.interject(&value.text).is_ok()))
                        .unwrap_or(false);
                    Input::Interject(last, accepted)
                }
                _ => {
                    input_stop.stop();
                    Input::Fault
                }
            };
            let end = matches!(message, Input::Stop(_) | Input::Fault);
            if input_tx.send(message).is_err() || end {
                break;
            }
        }
    });
    let (out, events) = mpsc::sync_channel::<Event>(8);
    let (written, flushed) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut stdout = std::io::stdout().lock();
        for event in events {
            let data = event.encode_to_vec();
            if stdout
                .write_all(&(data.len() as u32).to_le_bytes())
                .and_then(|_| stdout.write_all(&data))
                .and_then(|_| stdout.flush())
                .is_err()
            {
                break;
            }
        }
        let _ = written.send(());
    });
    let mut running = None;
    let mut sequence = 0;
    let mut stopping = None;
    let mut used = false;
    let mut started = None;
    let mut timing = Timing::default();
    let result = (|| {
        loop {
            if stopping.is_some_and(|deadline: Instant| Instant::now() >= deadline) {
                emit(&out, sequence, Kind::Failed, "STOP_TIMEOUT", true, None)?;
                return Err(());
            }
            let input = match rx.recv_timeout(Duration::from_millis(10)) {
                Ok(v) => v,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => return Err(()),
            };
            match input {
                Input::Start(request) => {
                    if used {
                        stop.stop();
                        return Err(());
                    }
                    used = true;
                    sequence = request.sequence;
                    let task = match tasks.begin(
                        nai_kernel::output_owner::Speaker::Narration,
                        config.deadline_ms,
                    ) {
                        Ok(t) => t,
                        Err(_) => {
                            emit(&out, sequence, Kind::Cancelled, "CANCELLED", false, None)?;
                            break;
                        }
                    };
                    let operation = task.operation();
                    let prepared =
                        reply_script(&request.text, &config, sealed_sentence).and_then(|script| {
                            nai_runtime_core::script_preparation::Plan::new(
                                script.as_deref().unwrap_or(&request.text),
                                config.lookahead.clone(),
                                operation.clone(),
                            )
                            .map(|plan| (plan, script.is_some()))
                        });
                    let (plan, segmented) = match prepared {
                        Ok(value) => value,
                        Err(error) => {
                            let _ = tasks.finish(&task);
                            emit(
                                &out,
                                sequence,
                                Kind::Failed,
                                error.as_str_name(),
                                false,
                                None,
                            )?;
                            break;
                        }
                    };
                    if !sealed_sentence {
                        *shared_plan.lock().map_err(|_| ())? = Some(plan.clone());
                    }
                    running = Some(task);
                    let phase = if sealed_sentence {
                        "PREPARING"
                    } else {
                        "STREAMING"
                    };
                    emit(&out, sequence, Kind::Running, phase, true, None)?;
                    let task_started = Instant::now();
                    if sealed_sentence {
                        started = Some(task_started);
                    }
                    let (config, audio, done) = (config.clone(), audio.clone(), tx.clone());
                    std::thread::spawn(move || {
                        let result = if sealed_sentence {
                            sealed_audition(
                                config,
                                &request.text,
                                segmented.then_some(plan),
                                &audio,
                                operation,
                                &done,
                                task_started,
                            )
                        } else {
                            // An incremental stream needs a longer device
                            // prefill than a buffered clip; a resolution
                            // failure keeps the default so the synthesis entry
                            // still reports the same delivery error.
                            let options = config
                                .delivery_mode()
                                .map(Options::for_delivery)
                                .unwrap_or_default();
                            audition_plan_in_task(config, plan, &audio, options, operation)
                                .map_err(|error| error.as_str_name())
                        };
                        let _ = done.send(Input::Done(result));
                    });
                }
                Input::Stop(seq) => {
                    stop.stop();
                    sequence = seq;
                    if running.is_none() {
                        emit(&out, sequence, Kind::Cancelled, "CANCELLED", false, None)?;
                        break;
                    }
                    emit(
                        &out,
                        sequence,
                        Kind::CancelRequested,
                        "STOP_REQUESTED",
                        true,
                        None,
                    )?;
                    stopping = Some(Instant::now() + Duration::from_secs(1));
                }
                Input::Interject(seq, accepted) => {
                    sequence = seq;
                    if stopping.is_none() && running.is_some() {
                        emit(
                            &out,
                            sequence,
                            Kind::Running,
                            if accepted {
                                "INTERJECT_QUEUED"
                            } else {
                                "INTERJECT_REJECTED"
                            },
                            true,
                            None,
                        )?;
                    }
                }
                Input::Fault => {
                    stop.stop();
                    return Err(());
                }
                Input::PcmReady(samples, first_pcm_ms) => {
                    if stopping.is_none() && running.is_some() {
                        timing.tts_first_pcm_ms = Some(first_pcm_ms);
                        emit_timed(
                            &out,
                            sequence,
                            Kind::Running,
                            "TTS_PCM_READY",
                            true,
                            Some((samples, 0)),
                            Some(timing),
                        )?;
                    }
                }
                Input::PlaybackStarted(total, played, observed_ms) => {
                    if stopping.is_none() && running.is_some() && played > 0 {
                        timing.device_first_observed_ms.get_or_insert(observed_ms);
                        emit_timed(
                            &out,
                            sequence,
                            Kind::Running,
                            "PLAYING",
                            true,
                            Some((total, played)),
                            Some(timing),
                        )?;
                    }
                }
                Input::Done(report) => {
                    let task = running.take().ok_or(())?;
                    let finish = tasks.finish(&task);
                    let measured = started.map(|start| {
                        timing.terminal_ms = Some(elapsed_ms(start));
                        timing
                    });
                    let (kind, code, progress) =
                        if stopping.is_some() || matches!(finish, Err(WorkbenchError::Cancelled)) {
                            (Kind::Cancelled, "CANCELLED", None)
                        } else {
                            match report {
                                Ok(report)
                                    if finish.is_ok()
                                        && report.samples > 0
                                        && report.samples == report.played_samples =>
                                {
                                    (
                                        Kind::Completed,
                                        "COMPLETED",
                                        Some((report.samples, report.played_samples)),
                                    )
                                }
                                Err(error) => (Kind::Failed, error, None),
                                _ => (Kind::Failed, "TASK_NOT_CURRENT", None),
                            }
                        };
                    emit_timed(&out, sequence, kind, code, false, progress, measured)?;
                    break;
                }
            }
        }
        Ok(())
    })();
    stop.stop();
    drop(out);
    let _ = flushed.recv_timeout(Duration::from_millis(250));
    result
}

#[cfg(test)]
mod reply_tests {
    use super::*;

    fn local() -> Config {
        serde_json::from_value(serde_json::json!({
            "endpoint":"http://127.0.0.1:8080/v1", "deadline_ms":45000, "max_samples":480000,
            "provider":{"audiocpp":{"model":"cosyvoice3","voice":"","language":"chinese"}},
            "lookahead":{"max_sentence_samples":240000,"max_sentences":8}
        }))
        .unwrap()
    }

    #[test]
    fn safe_boundaries_and_limits() {
        let mut config = local();
        let text = "这台机器的型号是A1.2，容量3.5升。价格是1,299元。";
        let script = reply_script(text, &config, true).unwrap().unwrap();
        assert_eq!(
            config.lookahead.split(&script).unwrap(),
            ["这台机器的型号是A1.2，", "容量3.5升。", "价格是1,299元。"]
        );
        assert_eq!(script.replace('\n', ""), text);
        assert!(
            reply_script("早上好！欢迎。", &config, true)
                .unwrap()
                .is_none()
        );
        assert!(reply_script(&"长".repeat(81), &config, true).is_err());
        assert!(reply_script(&"短句。".repeat(9), &config, true).is_err());
        assert!(reply_script(text, &config, false).unwrap().is_none());
        config.max_samples = 144000;
        assert!(reply_script(text, &config, true).unwrap().is_none());
    }

    #[test]
    fn stop_revokes_current_and_remaining_segments() {
        let config = local();
        let script = reply_script(
            "先介绍今天的安排。再回答大家的问题。最后做个总结。",
            &config,
            true,
        )
        .unwrap()
        .unwrap();
        let mut tasks = Tasks::default();
        let task = tasks
            .begin(nai_kernel::output_owner::Speaker::Narration, 45000)
            .unwrap();
        let plan = nai_runtime_core::script_preparation::Plan::new(
            &script,
            config.lookahead,
            task.operation(),
        )
        .unwrap();
        let first = plan.take(false).unwrap().unwrap();
        assert_eq!(first.text, "先介绍今天的安排。");
        plan.commit(&first).unwrap();
        let second = plan.take(true).unwrap().unwrap();
        assert_eq!(second.text, "再回答大家的问题。");
        tasks.stop_handle().stop();
        assert!(plan.check(&second).is_err());
        assert!(plan.commit(&second).is_err());
        assert!(plan.take(true).is_err());
        assert!(tasks.finish(&task).is_err());
    }
    #[test]
    fn aggregate_is_ordered_bounded_and_never_returns_a_failed_prefix() {
        use nai_runtime_core::{foundation::Operation, script_preparation::Plan};
        let op = Operation::model_task(5000).unwrap();
        let run = |fail: bool| {
            let mut config = local();
            config.max_samples = 150_000;
            let plan = Plan::new("第一段。第二段。", config.lookahead.clone(), op.clone()).unwrap();
            assemble_reply(config, "", Some(plan), &op, |c, part, push| {
                let first = part == "第一段。";
                assert_eq!(c.max_samples, if first { 150_000 } else { 50_000 });
                if !first && fail {
                    assert!(push(&vec![0; 100_002]).is_err());
                    return Err("TTS_SAMPLE_LIMIT");
                }
                let size = if first { 100_000 } else { 50_000 };
                push(&vec![if first { 1 } else { 2 }; size * 2]).unwrap();
                Ok((size as u64, if first { 4 } else { 8 }))
            })
        };
        let (bytes, timing) = run(false).unwrap();
        assert_eq!(timing, 4);
        assert_eq!(bytes.len(), 300_000);
        assert!(bytes[..200_000].iter().all(|b| *b == 1));
        assert!(bytes[200_000..].iter().all(|b| *b == 2));
        assert_eq!(run(true).err(), Some("TTS_SAMPLE_LIMIT"));
        let result = assemble_reply(local(), "你好", None, &op, |_, _, push| {
            op.cancel();
            assert!(push(&[0, 0]).is_err());
            Ok((1, 0))
        });
        assert_eq!(result.err(), Some(WorkbenchError::Cancelled.as_str_name()));
    }
}

#[cfg(all(test, debug_assertions))]
mod trace_tests {
    use super::*;

    fn event(sequence: u64, kind: Kind, code: &str, busy: bool, samples: Option<u64>) -> Event {
        Event {
            version: 1,
            request_sequence: sequence,
            task_id: 1,
            kind: kind as i32,
            code: code.into(),
            busy,
            samples,
            played_samples: samples,
            ..Default::default()
        }
    }

    #[test]
    fn audition_trace_is_anonymous_and_matches_host_voice_check_shape() {
        let mut buf = Vec::new();
        trace_timed(
            &mut buf,
            &event(7, Kind::Completed, "COMPLETED", false, Some(14816)),
        );
        let line = String::from_utf8(buf).unwrap();
        let body = line
            .strip_prefix("voice-check ")
            .unwrap()
            .trim_end_matches('\n');
        let parts: Vec<_> = body.split(' ').collect();
        assert_eq!(parts.len(), 7);
        assert!(parts[0].chars().all(|c| c.is_ascii_digit()));
        assert_eq!(parts[1], "audition=7");
        assert_eq!(parts[2], "COMPLETED");
        assert_eq!(parts[3], format!("kind={}", Kind::Completed as i32));
        assert_eq!(parts[4], "busy=false");
        assert_eq!(parts[5], "samples=Some(14816)");
        assert_eq!(parts[6], "played=Some(14816)");

        let mut buf = Vec::new();
        trace_timed(&mut buf, &event(1, Kind::Running, "PREPARING", true, None));
        let line = String::from_utf8(buf).unwrap();
        assert!(line.contains(&format!(
            "audition=1 PREPARING kind={} busy=true samples=None played=None",
            Kind::Running as i32
        )));
    }

    #[test]
    fn emit_event_writes_diagnostics_only_when_a_sink_is_supplied() {
        let (out, events) = mpsc::sync_channel(2);
        let mut buf = Vec::new();
        emit_event_to(
            &out,
            event(9, Kind::Completed, "COMPLETED", false, Some(14816)),
            Some(&mut buf),
        )
        .unwrap();
        assert_eq!(events.recv().unwrap().code, "COMPLETED");
        assert!(String::from_utf8(buf).unwrap().contains("voice-check "));

        emit_event_to(
            &out,
            event(10, Kind::Cancelled, "CANCELLED", false, None),
            None::<&mut Vec<u8>>,
        )
        .unwrap();
        assert_eq!(events.recv().unwrap().code, "CANCELLED");
    }
}
