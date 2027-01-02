//! Narrow child supervisor. No model, database, approval or audio implementation.
use nai_contracts::identifiers::{AUDITION_CONTROL_STEM, STREAM_AUDIO_OUTPUT_STEM};
use nai_contracts::studio_audition::{Command, Event, Kind, Request};
use prost::Message;
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

struct Inner {
    engine: PathBuf,
    audio: PathBuf,
    sealed_sentence: bool,
    embedded: bool,
    config: Mutex<Option<PathBuf>>,
    view: Mutex<Event>,
    busy: AtomicBool,
    nonce: AtomicU64,
    run_nonce: AtomicU64,
    id: AtomicU64,
    priority: Mutex<Option<(u64, String)>>,
}
pub struct Controller {
    inner: Arc<Inner>,
}
impl Drop for Controller {
    fn drop(&mut self) {
        self.stop();
    }
}
impl Controller {
    pub fn new(engine: PathBuf, audio: PathBuf, config: Option<PathBuf>) -> Result<Self, String> {
        Self::with_mode(engine, audio, config, false, false)
    }
    pub fn new_private_trial(
        engine: PathBuf,
        audio: PathBuf,
        config: PathBuf,
    ) -> Result<Self, String> {
        Self::with_mode(engine, audio, Some(config), true, false)
    }
    pub fn new_embedded_trial(workbench: PathBuf, config: PathBuf) -> Result<Self, String> {
        Self::with_mode(workbench.clone(), workbench, Some(config), true, true)
    }
    fn with_mode(
        engine: PathBuf,
        audio: PathBuf,
        config: Option<PathBuf>,
        sealed_sentence: bool,
        embedded: bool,
    ) -> Result<Self, String> {
        for (path, name) in [
            (&engine, AUDITION_CONTROL_STEM),
            (&audio, STREAM_AUDIO_OUTPUT_STEM),
        ] {
            if !path.is_absolute()
                || !path.is_file()
                || if embedded {
                    !std::env::current_exe().is_ok_and(|current| current == *path)
                } else {
                    path.file_name().and_then(|n| n.to_str())
                        != Some(&format!("{name}{}", std::env::consts::EXE_SUFFIX))
                }
            {
                return Err("PROGRAMS_MISSING".into());
            }
        }
        let value = Self {
            inner: Arc::new(Inner {
                engine,
                audio,
                sealed_sentence,
                embedded,
                config: Mutex::new(None),
                view: Mutex::new(Event {
                    version: 1,
                    kind: Kind::Idle as i32,
                    ..Default::default()
                }),
                busy: AtomicBool::new(false),
                nonce: AtomicU64::new(1),
                run_nonce: AtomicU64::new(1),
                id: AtomicU64::new(0),
                priority: Mutex::new(None),
            }),
        };
        if let Some(config) = config {
            value.select_config(config)?;
        }
        Ok(value)
    }
    pub fn select_config(&self, path: PathBuf) -> Result<(), String> {
        if !path.is_absolute()
            || !path.is_file()
            || path.metadata().map_err(|_| "CONFIG_IO")?.len() > 32768
        {
            return Err("CONFIG_INVALID".into());
        }
        let mut selected = self.inner.config.lock().map_err(|_| "STATE_FAILED")?;
        if self.inner.busy.load(Ordering::Acquire) {
            return Err("BUSY".into());
        }
        *selected = Some(path);
        Ok(())
    }
    pub fn stop(&self) {
        let _ = self
            .inner
            .nonce
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_add(1));
    }
    pub fn interject(&self, expected_task: u64, text: String) -> Result<(), String> {
        if text.trim().is_empty() || text.chars().count() > 1024 {
            return Err("TEXT_INVALID".into());
        }
        let id = self.inner.id.load(Ordering::Acquire);
        if id != expected_task {
            return Err("NOT_RUNNING".into());
        }
        if !self.inner.busy.load(Ordering::Acquire)
            || self.inner.run_nonce.load(Ordering::Acquire)
                != self.inner.nonce.load(Ordering::Acquire)
        {
            return Err("NOT_RUNNING".into());
        }
        let mut slot = self.inner.priority.try_lock().map_err(|_| "BUSY")?;
        if !self.inner.busy.load(Ordering::Acquire)
            || self.inner.id.load(Ordering::Acquire) != id
            || self.inner.run_nonce.load(Ordering::Acquire)
                != self.inner.nonce.load(Ordering::Acquire)
        {
            return Err("NOT_RUNNING".into());
        }
        if slot.is_some() {
            return Err("BUSY".into());
        }
        *slot = Some((id, text));
        Ok(())
    }
    pub fn status(&self) -> Event {
        // Read the busy flag before cloning the cached event. `supervise`
        // publishes the terminal view and then stores busy=false; sampling
        // busy first means a false value always pairs with the terminal view,
        // while a true value can never make a stale running view look
        // terminal (which would be misread as a partial playback).
        let busy = self.inner.busy.load(Ordering::Acquire);
        let mut view = self.inner.view.lock().map(|v| v.clone()).unwrap_or(Event {
            version: 1,
            kind: Kind::Failed as i32,
            code: "STATE_FAILED".into(),
            ..Default::default()
        });
        view.busy = busy;
        if self.inner.run_nonce.load(Ordering::Acquire) != self.inner.nonce.load(Ordering::Acquire)
        {
            view.kind = if view.busy {
                Kind::CancelRequested
            } else {
                Kind::Cancelled
            } as i32;
            view.code = if view.busy {
                "STOP_REQUESTED"
            } else {
                "SOFTWARE_STOPPED"
            }
            .into();
        }
        if let Ok(selected) = self.inner.config.lock() {
            view.config_selected = selected.is_some();
            view.config_label = selected
                .as_deref()
                .and_then(Path::file_name)
                .map(|n| n.to_string_lossy().chars().take(128).collect())
                .unwrap_or_default();
        }
        view
    }
    pub fn start(&self, text: String) -> Result<(), String> {
        if text.trim().is_empty() || text.chars().count() > 1024 {
            return Err("TEXT_INVALID".into());
        }
        let selected = self.inner.config.lock().map_err(|_| "STATE_FAILED")?;
        let config = selected.clone().ok_or("CONFIG_REQUIRED")?;
        let nonce = self.inner.nonce.load(Ordering::Acquire);
        if nonce == u64::MAX {
            return Err("TERMINAL".into());
        }
        self.inner
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "BUSY")?;
        drop(selected);
        let id = match self
            .inner
            .id
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |id| id.checked_add(1))
        {
            Ok(id) => id + 1,
            Err(_) => {
                self.inner.busy.store(false, Ordering::Release);
                return Err("TERMINAL".into());
            }
        };
        self.inner.run_nonce.store(nonce, Ordering::Release);
        if let Ok(mut view) = self.inner.view.lock() {
            *view = Event {
                version: 1,
                task_id: id,
                kind: Kind::Starting as i32,
                code: "STARTING".into(),
                busy: true,
                ..Default::default()
            };
        }
        let inner = self.inner.clone();
        std::thread::spawn(move || supervise(inner, config, text, nonce, id));
        Ok(())
    }
}
fn valid(event: &Event) -> bool {
    event.version == 1
        && event.task_id == 1
        && (1..=64).contains(&event.request_sequence)
        && event.code.len() <= 64
        && event
            .code
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
        && event.samples.is_none_or(|n| n <= 480000)
        && event
            .played_samples
            .is_none_or(|n| event.samples.is_some_and(|total| n <= total))
        && event.timing.as_ref().is_none_or(|timing| {
            timing.terminal_ms.is_none_or(|terminal| {
                !event.busy
                    && matches!(
                        Kind::try_from(event.kind),
                        Ok(Kind::Completed | Kind::Cancelled | Kind::Failed)
                    )
                    && timing
                        .device_first_observed_ms
                        .is_none_or(|first| first <= terminal)
            })
        })
        && matches!(
            Kind::try_from(event.kind),
            Ok(Kind::Running
                | Kind::Completed
                | Kind::CancelRequested
                | Kind::Cancelled
                | Kind::Failed)
        )
        && (event.kind != Kind::Completed as i32
            || event
                .samples
                .is_some_and(|n| n > 0 && event.played_samples == Some(n)))
}
fn packet(input: &mut impl Read) -> Result<Event, ()> {
    let mut n = [0; 4];
    input.read_exact(&mut n).map_err(|_| ())?;
    let n = u32::from_le_bytes(n) as usize;
    if n == 0 || n > 4096 {
        return Err(());
    }
    let mut bytes = vec![0; n];
    input.read_exact(&mut bytes).map_err(|_| ())?;
    let event = Event::decode(bytes.as_slice()).map_err(|_| ())?;
    if !valid(&event) {
        return Err(());
    }
    Ok(event)
}
struct Reap(Child);
impl Drop for Reap {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
const MAX_DIAGNOSTIC_LINE: usize = 512;

// Only forward the engine's anonymous `voice-check` lines; never expose arbitrary
// child stderr, viewer data, model output or credentials on the host log.
fn is_voice_check_line(line: &str) -> bool {
    if line.len() > MAX_DIAGNOSTIC_LINE {
        return false;
    }
    let Some((ms, tail)) = line
        .strip_prefix("voice-check ")
        .and_then(|rest| rest.split_once(" audition="))
    else {
        return false;
    };
    if ms.is_empty() || !ms.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let Some((id, rest)) = tail.split_once(' ') else {
        return false;
    };
    id.chars().all(|c| c.is_ascii_digit())
        && !rest.is_empty()
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '=' | '(' | ')' | ' ' | ':'))
}

fn forward_diagnostics(input: impl std::io::BufRead, mut out: impl Write) {
    for line in input.lines().map_while(Result::ok) {
        if is_voice_check_line(&line) {
            let _ = writeln!(out, "{line}");
        }
    }
}

fn supervise(inner: Arc<Inner>, config: PathBuf, text: String, nonce: u64, id: u64) {
    let result = (|| -> Result<Event, &'static str> {
        let mut command = std::process::Command::new(&inner.engine);
        command.env_clear();
        for key in ["SystemRoot", "WINDIR"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let trace = cfg!(debug_assertions)
            && std::env::var_os("NAI_TRACE_VOICE").as_deref() == Some(std::ffi::OsStr::new("1"));
        if trace {
            command.env("NAI_TRACE_VOICE", "1");
        }
        if inner.embedded {
            command.arg("--private-audition-control");
        }
        command
            .arg("--config")
            .arg(config)
            .arg("--audio-output")
            .arg(&inner.audio)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(if trace { Stdio::piped() } else { Stdio::null() });
        if inner.sealed_sentence {
            command.arg("--sealed-sentence");
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = Reap(command.spawn().map_err(|_| "SPAWN_FAILED")?);
        let mut stdin = child.0.stdin.take().ok_or("IPC_FAILED")?;
        let mut stdout = child.0.stdout.take().ok_or("IPC_FAILED")?;
        let mut diagnostics = child.0.stderr.take().map(|stderr| {
            std::thread::spawn(move || {
                forward_diagnostics(std::io::BufReader::new(stderr), std::io::stderr());
            })
        });
        let (events_tx, events) = mpsc::sync_channel(8);
        let (write_tx, writes) = mpsc::sync_channel::<Request>(2);
        let reader = std::thread::spawn(move || {
            loop {
                let event = packet(&mut stdout);
                let end = event.is_err();
                if events_tx.send(event).is_err() || end {
                    break;
                }
            }
        });
        let writer = std::thread::spawn(move || {
            for request in writes {
                let bytes = request.encode_to_vec();
                if stdin
                    .write_all(&(bytes.len() as u32).to_le_bytes())
                    .and_then(|_| stdin.write_all(&bytes))
                    .and_then(|_| stdin.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        let start_sent = inner.nonce.load(Ordering::Acquire) == nonce;
        if start_sent {
            write_tx
                .try_send(Request {
                    version: 1,
                    sequence: 1,
                    command: Command::Start as i32,
                    text,
                })
                .map_err(|_| "IPC_FAILED")?;
        }
        let mut last = None;
        let mut command_sequence = if start_sent { 1 } else { 0 };
        let mut stopping = None;
        let mut sent_stop = false;
        let mut faulty = false;
        let mut killed = false;
        let exit = loop {
            for _ in 0..8 {
                match events.try_recv() {
                    Ok(Ok(event)) => {
                        if inner.nonce.load(Ordering::Acquire) == nonce
                            && let Ok(mut view) = inner.view.lock()
                        {
                            *view = Event {
                                task_id: id,
                                ..event.clone()
                            };
                        }
                        last = Some(event);
                    }
                    Ok(Err(())) => {
                        faulty |= last.as_ref().is_none_or(|e| {
                            !matches!(
                                Kind::try_from(e.kind),
                                Ok(Kind::Completed | Kind::Cancelled | Kind::Failed)
                            )
                        });
                    }
                    Err(_) => break,
                }
            }
            if (inner.nonce.load(Ordering::Acquire) != nonce || faulty) && stopping.is_none() {
                stopping = Some(Instant::now());
            }
            if stopping.is_some() && !sent_stop {
                sent_stop = write_tx
                    .try_send(Request {
                        version: 1,
                        sequence: command_sequence + 1,
                        command: Command::Stop as i32,
                        text: String::new(),
                    })
                    .is_ok();
                if sent_stop {
                    command_sequence += 1;
                }
            }
            if stopping.is_none() && command_sequence < 63 {
                let next = inner
                    .priority
                    .try_lock()
                    .ok()
                    .and_then(|mut slot| slot.take());
                if let Some((owner, text)) = next
                    && owner == id
                {
                    let request = Request {
                        version: 1,
                        sequence: command_sequence + 1,
                        command: Command::Interject as i32,
                        text,
                    };
                    match write_tx.try_send(request) {
                        Ok(()) => command_sequence += 1,
                        Err(mpsc::TrySendError::Full(request)) => {
                            if let Ok(mut slot) = inner.priority.try_lock()
                                && slot.is_none()
                            {
                                *slot = Some((id, request.text));
                            }
                        }
                        Err(_) => faulty = true,
                    }
                }
            }
            if let Some(exit) = child.0.try_wait().map_err(|_| "PROCESS_FAILED")? {
                break exit;
            }
            if stopping.is_some_and(|at: Instant| at.elapsed() >= Duration::from_millis(500)) {
                let _ = child.0.kill();
                killed = true;
                break child.0.wait().map_err(|_| "PROCESS_FAILED")?;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        drop(write_tx);
        let deadline = Instant::now() + Duration::from_millis(100);
        while (!reader.is_finished()
            || !writer.is_finished()
            || diagnostics
                .as_ref()
                .is_some_and(|thread| !thread.is_finished()))
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(2));
        }
        if reader.is_finished() {
            let _ = reader.join();
        }
        if writer.is_finished() {
            let _ = writer.join();
        }
        if diagnostics
            .as_ref()
            .is_some_and(|thread| thread.is_finished())
            && let Some(thread) = diagnostics.take()
        {
            let _ = thread.join();
        }
        while let Ok(Ok(event)) = events.try_recv() {
            last = Some(event);
        }
        if killed || !exit.success() {
            std::thread::sleep(Duration::from_millis(750));
        }
        if inner.nonce.load(Ordering::Acquire) != nonce {
            return Ok(Event {
                version: 1,
                task_id: id,
                kind: Kind::Cancelled as i32,
                code: "SOFTWARE_STOPPED".into(),
                timing: last
                    .filter(|event| {
                        event.kind == Kind::Cancelled as i32
                            && event.request_sequence == command_sequence
                    })
                    .and_then(|event| event.timing),
                ..Default::default()
            });
        }
        if !exit.success() {
            return Err("PROCESS_FAILED");
        }
        let mut event = last.ok_or("IPC_INCOMPLETE")?;
        if !matches!(
            Kind::try_from(event.kind),
            Ok(Kind::Completed | Kind::Cancelled | Kind::Failed)
        ) {
            return Err("IPC_INCOMPLETE");
        }
        event.task_id = id;
        event.busy = false;
        Ok(event)
    })();
    let view = result.unwrap_or_else(|code| Event {
        version: 1,
        task_id: id,
        kind: Kind::Failed as i32,
        code: code.into(),
        ..Default::default()
    });
    if let Ok(mut cached) = inner.view.lock() {
        *cached = view;
    }
    inner.busy.store(false, Ordering::Release);
    if let Ok(mut slot) = inner.priority.lock()
        && slot.as_ref().is_some_and(|(owner, _)| *owner == id)
    {
        *slot = None;
    }
}

impl nai_studio::trial::AuditionHandle for Controller {
    fn status(&self) -> Event {
        Controller::status(self)
    }
    fn stop(&self) {
        Controller::stop(self)
    }
}
#[cfg(test)]
mod timing_tests {
    use super::*;
    use nai_contracts::studio_audition::Timing;

    #[test]
    fn accepts_untimed_legacy_event_and_rejects_inconsistent_terminal_timing() {
        let mut event = Event {
            version: 1,
            request_sequence: 1,
            task_id: 1,
            kind: Kind::Completed as i32,
            code: "COMPLETED".into(),
            samples: Some(10),
            played_samples: Some(10),
            ..Default::default()
        };
        assert!(valid(&event));
        event.timing = Some(Timing {
            tts_first_pcm_ms: Some(0),
            device_first_observed_ms: Some(100),
            terminal_ms: Some(101),
        });
        assert!(valid(&event));
        event.timing.as_mut().unwrap().terminal_ms = Some(99);
        assert!(!valid(&event));
        event.timing.as_mut().unwrap().terminal_ms = Some(101);
        event.busy = true;
        assert!(!valid(&event));
    }
}

#[cfg(test)]
mod status_tests {
    use super::*;

    fn idle_controller() -> (tempfile::TempDir, Controller) {
        let dir = tempfile::tempdir().unwrap();
        let engine = dir.path().join(format!(
            "{AUDITION_CONTROL_STEM}{}",
            std::env::consts::EXE_SUFFIX
        ));
        let audio = dir.path().join(format!(
            "{STREAM_AUDIO_OUTPUT_STEM}{}",
            std::env::consts::EXE_SUFFIX
        ));
        std::fs::write(&engine, b"").unwrap();
        std::fs::write(&audio, b"").unwrap();
        (dir, Controller::new(engine, audio, None).unwrap())
    }

    #[test]
    fn cached_terminal_view_reports_busy_until_the_flag_is_published() {
        let (_dir, controller) = idle_controller();
        // A terminal event can already be cached while `supervise` has not yet
        // stored busy=false. `status` must keep reporting the run as busy and
        // only pair the terminal view with an idle flag once it is published.
        *controller.inner.view.lock().unwrap() = Event {
            version: 1,
            task_id: 1,
            request_sequence: 2,
            kind: Kind::Completed as i32,
            code: "COMPLETED".into(),
            busy: false,
            samples: Some(4800),
            played_samples: Some(4800),
            ..Default::default()
        };
        controller.inner.busy.store(true, Ordering::Release);
        let mid_publish = controller.status();
        assert!(mid_publish.busy);
        assert_eq!(mid_publish.kind, Kind::Completed as i32);
        controller.inner.busy.store(false, Ordering::Release);
        let finished = controller.status();
        assert!(!finished.busy);
        assert_eq!(finished.samples, Some(4800));
        assert_eq!(finished.played_samples, Some(4800));
    }
}

#[cfg(test)]
mod diagnostics_tests {
    use super::*;

    #[test]
    fn forwards_only_short_voice_check_lines() {
        let input = concat!(
            "NAI_AUDITION_CONTROL_FAILED\n",
            "voice-check 123 audition=1 PREPARING kind=2 busy=true samples=None played=None\n",
            "voice-check 124 audition=1 COMPLETED kind=4 busy=false samples=Some(14816) played=Some(14816)\n",
            "voice-check 125 audition=1 secret=should-not-leak\n",
        );
        let mut out = Vec::new();
        forward_diagnostics(std::io::BufReader::new(input.as_bytes()), &mut out);
        let out = String::from_utf8(out).unwrap();
        assert_eq!(out.lines().count(), 2);
        assert!(out.contains("audition=1 PREPARING kind=2 busy=true"));
        assert!(out.contains("audition=1 COMPLETED kind=4 busy=false"));
        assert!(!out.contains("NAI_AUDITION_CONTROL_FAILED"));
        assert!(!out.contains("secret="));
    }

    #[test]
    fn drops_oversized_diagnostic_lines() {
        let oversized = format!(
            "voice-check 1 audition=1 x={}\n",
            "a".repeat(MAX_DIAGNOSTIC_LINE)
        );
        let mut out = Vec::new();
        forward_diagnostics(std::io::BufReader::new(oversized.as_bytes()), &mut out);
        assert!(out.is_empty());
    }
}
