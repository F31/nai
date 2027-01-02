//! Persistent private session supervisor; no model or audio implementation.
use nai_contracts::identifiers::{ENGINE_CONTROL_EXE, STREAM_AUDIO_OUTPUT_EXE, WORKBENCH_EXE};
use nai_contracts::{
    studio_live::{Command, Event, Kind, ReplyText, Request},
    studio_live_validation,
};
use prost::Message;
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Child, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
struct Inner {
    view: Mutex<Event>,
    pending: AtomicBool,
    stop: AtomicBool,
    shutdown: AtomicBool,
    terminated: AtomicBool,
    local_round: AtomicU64,
    actions: mpsc::SyncSender<Action>,
}
enum Action {
    Control(
        Command,
        String,
        Option<ReplyText>,
        Option<(AutomaticReplyTicket, u64)>,
    ),
    BeginLocal(String),
}

#[derive(Clone)]
pub struct AutomaticReplyTicket {
    deadline: Instant,
    revoked: Arc<AtomicBool>,
    played: Arc<AtomicBool>,
    round: u64,
}

impl AutomaticReplyTicket {
    pub fn new(deadline: Instant, round: u64) -> Self {
        Self {
            deadline,
            revoked: Arc::new(AtomicBool::new(false)),
            played: Arc::new(AtomicBool::new(false)),
            round,
        }
    }

    pub fn revoke(&self) {
        self.revoked.store(true, Ordering::Release);
    }

    /// Latch only the answer receipt. Narration completion may replace the
    /// controller view before the next inbox tick.
    fn observe_answer(&self, sequence: u64, event: &Event) {
        if event.request_sequence == sequence
            && event.code == "REPLY_ANSWER_PLAYED"
            && event.kind == Kind::Starting as i32
            && event
                .samples
                .is_some_and(|n| n > 0 && event.played_samples == Some(n))
        {
            self.played.store(true, Ordering::Release);
        }
    }

    pub fn answer_played(&self) -> bool {
        self.played.load(Ordering::Acquire)
    }

    fn remaining_ms(&self, now: Instant) -> Option<u32> {
        let remaining = self
            .deadline
            .saturating_duration_since(now)
            .as_millis()
            .min(15000);
        (!self.revoked.load(Ordering::Acquire) && remaining > 0).then_some(remaining as u32)
    }
}

fn revoke_request(sequence: u64, target: u64) -> Request {
    Request {
        version: 1,
        sequence,
        command: Command::RevokeAutomaticReply as i32,
        revoke_automatic_request_sequence: Some(target),
        ..Default::default()
    }
}

fn can_interject(view: &Event) -> bool {
    view.busy
        && view.content_prepared
        && matches!(
            view.code.as_str(),
            "PLAYING_PREPARED" | "REPLY_ANSWER_PLAYED"
        )
}

fn next_local_stage(stage: Command, event: &Event) -> Option<Command> {
    if event.busy || !event.visual_prepared || !event.tts_prepared {
        return None;
    }
    match (stage, Kind::try_from(event.kind).ok()?) {
        (Command::Prepare, Kind::Prepared) => Some(Command::PrepareContent),
        (Command::PrepareContent, Kind::ContentPrepared) if event.content_prepared => {
            Some(Command::PlayPrepared)
        }
        _ => None,
    }
}
pub struct Controller(Arc<Inner>);
impl Drop for Controller {
    fn drop(&mut self) {
        self.0.shutdown.store(true, Ordering::Release);
    }
}
impl Controller {
    pub fn new(
        engine: PathBuf,
        audio: PathBuf,
        profile: PathBuf,
        artifacts: PathBuf,
    ) -> Result<Self, String> {
        let embedded = engine == audio && std::env::current_exe().is_ok_and(|path| path == engine);
        for (p, name) in [
            (&engine, ENGINE_CONTROL_EXE),
            (&audio, STREAM_AUDIO_OUTPUT_EXE),
        ] {
            if !p.is_absolute()
                || !p.is_file()
                || !embedded
                    && !p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|actual| {
                            actual == name
                                || (actual == WORKBENCH_EXE && name == STREAM_AUDIO_OUTPUT_EXE)
                        })
            {
                return Err("PROGRAMS_MISSING".into());
            }
        }
        if !profile.is_absolute()
            || !profile.is_file()
            || profile.metadata().map_err(|_| "CONFIG_INVALID")?.len() > 32768
            || !artifacts.is_absolute()
        {
            return Err("CONFIG_INVALID".into());
        }
        let (tx, rx) = mpsc::sync_channel(2);
        let inner = Arc::new(Inner {
            view: Mutex::new(Event {
                version: 1,
                kind: Kind::Unprepared as i32,
                ..Default::default()
            }),
            pending: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            shutdown: AtomicBool::new(false),
            terminated: AtomicBool::new(false),
            local_round: AtomicU64::new(0),
            actions: tx,
        });
        let run = inner.clone();
        std::thread::spawn(move || supervise(run, rx, engine, audio, profile, artifacts));
        Ok(Self(inner))
    }
    pub fn status(&self) -> Event {
        let mut v = self.0.view.lock().map(|v| v.clone()).unwrap_or_default();
        v.busy |= self.0.pending.load(Ordering::Acquire);
        v
    }
    pub fn local_playback_round(&self) -> u64 {
        self.0.local_round.load(Ordering::Acquire)
    }
    pub fn prepare(&self) -> Result<(), String> {
        self.send(Command::Prepare, String::new())
    }
    pub fn begin_local(&self, text: String) -> Result<(), String> {
        if text.trim().is_empty() || text.chars().count() > 1024 || text.len() > 4096 {
            return Err("TEXT_INVALID".into());
        }
        self.submit(Action::BeginLocal(text))
    }
    pub fn start(&self, text: String) -> Result<(), String> {
        let status = self.status();
        if !status.visual_prepared || !status.tts_prepared {
            return Err("NOT_PREPARED".into());
        }
        if text.trim().is_empty() || text.chars().count() > 1024 || text.len() > 4096 {
            return Err("TEXT_INVALID".into());
        }
        self.send(Command::Start, text)
    }
    pub fn stop(&self) {
        self.0.stop.store(true, Ordering::Release);
    }
    /// Executes explicitly supplied text; does not call an LLM.
    pub fn reply_text(&self, question: String, answer: String) -> Result<(), String> {
        self.interject(
            Command::ReplyText,
            String::new(),
            Some(ReplyText { question, answer }),
            None,
            None,
        )
    }
    pub fn automatic_reply(
        &self,
        question: String,
        answer: String,
        ticket: AutomaticReplyTicket,
    ) -> Result<(), String> {
        self.guarded_reply(question, answer, ticket, None)
    }

    pub fn reviewed_reply(
        &self,
        question: String,
        answer: String,
        ticket: AutomaticReplyTicket,
        expected_sequence: u64,
    ) -> Result<(), String> {
        self.guarded_reply(question, answer, ticket, Some(expected_sequence))
    }

    fn guarded_reply(
        &self,
        question: String,
        answer: String,
        ticket: AutomaticReplyTicket,
        expected_sequence: Option<u64>,
    ) -> Result<(), String> {
        if ticket.round == 0 || ticket.round != self.local_playback_round() {
            return Err("REPLY_NOT_AVAILABLE".into());
        }
        self.interject(
            Command::ReplyText,
            String::new(),
            Some(ReplyText { question, answer }),
            Some(ticket),
            expected_sequence,
        )
    }
    pub fn ask(&self, question: String) -> Result<(), String> {
        self.interject(Command::Ask, question, None, None, None)
    }
    fn interject(
        &self,
        command: Command,
        text: String,
        reply: Option<ReplyText>,
        automatic: Option<AutomaticReplyTicket>,
        expected_sequence: Option<u64>,
    ) -> Result<(), String> {
        let view = self.status();
        if !can_interject(&view)
            || expected_sequence.is_some_and(|seq| seq != view.request_sequence)
        {
            return Err("REPLY_NOT_AVAILABLE".into());
        }
        let request = Request {
            version: 1,
            sequence: 1,
            command: command as i32,
            text: text.clone(),
            reply: reply.clone(),
            ..Default::default()
        };
        if !studio_live_validation::request(&request, 0) {
            return Err("TEXT_INVALID".into());
        }
        if self
            .0
            .pending
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err("BUSY".into());
        }
        if self
            .0
            .actions
            .try_send(Action::Control(
                command,
                text,
                reply,
                automatic.map(|ticket| (ticket, view.request_sequence)),
            ))
            .is_err()
        {
            self.0.pending.store(false, Ordering::Release);
            return Err("IPC_FAILED".into());
        }
        Ok(())
    }
    pub fn prepare_content(&self, text: String) -> Result<(), String> {
        self.content_action(Command::PrepareContent, text)
    }
    pub fn play_prepared(&self, text: String) -> Result<(), String> {
        if !self.status().content_prepared {
            return Err("CONTENT_NOT_PREPARED".into());
        }
        self.content_action(Command::PlayPrepared, text)
    }
    pub fn play_prepared_obs(&self, text: String) -> Result<(), String> {
        let status = self.status();
        if status.obs_port.is_none() {
            return Err("OBS_NOT_CONFIGURED".into());
        }
        if !status.content_prepared {
            return Err("CONTENT_NOT_PREPARED".into());
        }
        self.content_action(Command::PlayPreparedObs, text)
    }
    fn content_action(&self, command: Command, text: String) -> Result<(), String> {
        let state = self.status();
        if !state.visual_prepared || !state.tts_prepared {
            return Err("NOT_PREPARED".into());
        }
        if text.trim().is_empty() || text.chars().count() > 1024 || text.len() > 4096 {
            return Err("TEXT_INVALID".into());
        }
        self.send(command, text)
    }
    pub fn shutdown_wait(&self) -> Result<(), String> {
        self.0.shutdown.store(true, Ordering::Release);
        let began = Instant::now();
        while !self.0.terminated.load(Ordering::Acquire) {
            if began.elapsed() > Duration::from_secs(5) {
                return Err("SESSION_EXITED".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }
    fn send(&self, command: Command, text: String) -> Result<(), String> {
        self.submit(Action::Control(command, text, None, None))
    }
    fn submit(&self, action: Action) -> Result<(), String> {
        if self.status().busy
            || self
                .0
                .pending
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            return Err("BUSY".into());
        }
        if self.0.actions.try_send(action).is_err() {
            self.0.pending.store(false, Ordering::Release);
            return Err("IPC_FAILED".into());
        }
        Ok(())
    }
}
fn packet(input: &mut impl Read, last: u64) -> Result<Event, ()> {
    let mut prefix = [0; 4];
    input.read_exact(&mut prefix).map_err(|_| ())?;
    let n = u32::from_le_bytes(prefix) as usize;
    if n == 0 || n > 4096 {
        return Err(());
    }
    let mut bytes = vec![0; n];
    input.read_exact(&mut bytes).map_err(|_| ())?;
    let e = Event::decode(bytes.as_slice()).map_err(|_| ())?;
    if !studio_live_validation::event(&e, last) {
        return Err(());
    }
    Ok(e)
}
struct Reap(Child);
impl Drop for Reap {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn supervise(
    inner: Arc<Inner>,
    actions: mpsc::Receiver<Action>,
    engine: PathBuf,
    audio: PathBuf,
    profile: PathBuf,
    artifacts: PathBuf,
) {
    let result = (|| -> Result<(), ()> {
        let embedded = engine == audio && std::env::current_exe().is_ok_and(|path| path == engine);
        let mut first = None;
        if embedded {
            while !inner.shutdown.load(Ordering::Acquire) {
                if inner.stop.swap(false, Ordering::AcqRel) {
                    while actions.try_recv().is_ok() {}
                    inner.pending.store(false, Ordering::Release);
                }
                match actions.recv_timeout(Duration::from_millis(10)) {
                    Ok(action) => {
                        first = Some(action);
                        break;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                }
            }
            if inner.shutdown.load(Ordering::Acquire) {
                return Ok(());
            }
        }
        let mut command = std::process::Command::new(engine);
        command.env_clear();
        for key in [
            "SystemRoot",
            "WINDIR",
            "PATH",
            "INCLUDE",
            "LIB",
            "LIBPATH",
            "CUDA_PATH",
            "CUDA_HOME",
        ] {
            if let Some(v) = std::env::var_os(key) {
                command.env(key, v);
            }
        }
        if embedded {
            command.arg("--private-video-control");
        }
        command
            .arg(profile)
            .arg(audio)
            .arg(&artifacts)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr({
                std::fs::create_dir_all(&artifacts).map_err(|_| ())?;
                Stdio::from(
                    std::fs::File::create_new(artifacts.join("session.stderr.log"))
                        .map_err(|_| ())?,
                )
            });
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = Reap(command.spawn().map_err(|_| ())?);
        let mut input = child.0.stdin.take().ok_or(())?;
        let mut out = child.0.stdout.take().ok_or(())?;
        let (events_tx, events) = mpsc::sync_channel(8);
        let (writes, rx) = mpsc::sync_channel::<(Request, Option<AutomaticReplyTicket>)>(2);
        std::thread::spawn(move || {
            let mut last = 0;
            loop {
                let event = packet(&mut out, last);
                if let Ok(e) = &event {
                    last = e.sequence;
                }
                let failed = event.is_err();
                if events_tx.send(event).is_err() || failed {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            for (mut request, ticket) in rx {
                if let Some(ticket) = ticket {
                    let Some(budget) = ticket.remaining_ms(Instant::now()) else {
                        // A sequence was already allocated. Close the pipe instead of
                        // emitting a stale reply or skipping a sequence.
                        break;
                    };
                    request.automatic_reply_budget_ms = Some(budget);
                }
                let bytes = request.encode_to_vec();
                if input
                    .write_all(&(bytes.len() as u32).to_le_bytes())
                    .and_then(|_| input.write_all(&bytes))
                    .and_then(|_| input.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        let mut seq = 0u64;
        let mut expected = 0;
        let mut stopping = None;
        let mut shutdown = false;
        let mut local = None::<(Command, String)>;
        let mut advance = None;
        let mut active_automatic = None::<(u64, AutomaticReplyTicket)>;
        loop {
            let exiting = inner.shutdown.load(Ordering::Acquire);
            let stop = inner.stop.swap(false, Ordering::AcqRel);
            if (exiting && !shutdown) || stop {
                active_automatic = None;
                inner.local_round.store(0, Ordering::Release);
            } else if active_automatic
                .as_ref()
                .is_some_and(|(_, ticket)| ticket.remaining_ms(Instant::now()).is_none())
            {
                let (target, _) = active_automatic.take().ok_or(())?;
                writes
                    .try_send((revoke_request(seq.checked_add(1).ok_or(())?, target), None))
                    .map_err(|_| ())?;
            }
            let action = if (exiting && !shutdown) || stop {
                first = None;
                while actions.try_recv().is_ok() {}
                local = None;
                advance = None;
                shutdown |= exiting;
                stopping = Some(Instant::now());
                Some((
                    if exiting {
                        Command::Shutdown
                    } else {
                        Command::Stop
                    },
                    String::new(),
                    None,
                    None,
                ))
            } else if !shutdown {
                if let Some(command) = advance.take() {
                    let (stage, text) = local.as_mut().ok_or(())?;
                    *stage = command;
                    Some((command, text.clone(), None, None))
                } else {
                    match first.take().or_else(|| actions.try_recv().ok()) {
                        Some(Action::Control(command, text, reply, automatic)) => {
                            Some((command, text, reply, automatic))
                        }
                        Some(Action::BeginLocal(text)) => {
                            let view = inner.view.lock().map_err(|_| ())?;
                            let stage = if view.visual_prepared && view.tts_prepared {
                                Command::PrepareContent
                            } else {
                                Command::Prepare
                            };
                            local = Some((stage, text.clone()));
                            Some((
                                stage,
                                if stage == Command::Prepare {
                                    String::new()
                                } else {
                                    text
                                },
                                None,
                                None,
                            ))
                        }
                        None => None,
                    }
                }
            } else {
                None
            };
            if let Some((command, text, reply, automatic)) = action {
                if !matches!(command, Command::Stop | Command::Shutdown)
                    && (inner.stop.load(Ordering::Acquire)
                        || inner.shutdown.load(Ordering::Acquire))
                {
                    continue;
                }
                let budget = if let Some((ticket, playback_sequence)) = &automatic {
                    let view = inner.view.lock().map_err(|_| ())?;
                    let Some(budget) = ticket.remaining_ms(Instant::now()).filter(|_| {
                        view.request_sequence == *playback_sequence
                            && expected == *playback_sequence
                            && can_interject(&view)
                            && ticket.round == inner.local_round.load(Ordering::Acquire)
                    }) else {
                        inner.pending.store(false, Ordering::Release);
                        continue;
                    };
                    Some(budget)
                } else {
                    None
                };
                seq = seq.checked_add(1).ok_or(())?;
                expected = seq;
                if command == Command::PlayPrepared {
                    inner.local_round.store(seq, Ordering::Release);
                }
                let ticket = automatic.map(|(ticket, _)| ticket);
                if let Some(ticket) = &ticket {
                    active_automatic = Some((seq, ticket.clone()));
                }
                writes
                    .try_send((
                        Request {
                            version: 1,
                            sequence: seq,
                            command: command as i32,
                            text,
                            reply,
                            automatic_reply_budget_ms: budget,
                            ..Default::default()
                        },
                        ticket,
                    ))
                    .map_err(|_| ())?;
            }
            for _ in 0..8 {
                match events.try_recv() {
                    Ok(Ok(event)) => {
                        if event.request_sequence >= expected {
                            if let Some((sequence, ticket)) = &active_automatic {
                                ticket.observe_answer(*sequence, &event);
                                if ticket.answer_played() {
                                    active_automatic = None;
                                }
                            }
                            if !event.busy {
                                if matches!(
                                    Kind::try_from(event.kind),
                                    Ok(Kind::Completed
                                        | Kind::Failed
                                        | Kind::Stopped
                                        | Kind::Unprepared)
                                ) {
                                    inner.local_round.store(0, Ordering::Release);
                                }
                                if active_automatic.as_ref().is_some_and(|(sequence, _)| {
                                    *sequence == event.request_sequence
                                }) {
                                    active_automatic = None;
                                }
                                stopping = None;
                                if let Some((stage, _)) = local.as_ref() {
                                    if event.request_sequence == expected {
                                        advance = next_local_stage(*stage, &event);
                                    }
                                    if advance.is_none() {
                                        local = None;
                                    }
                                }
                            } else if local.as_ref().is_some_and(|(stage, _)| {
                                *stage == Command::PlayPrepared
                                    && event.request_sequence == expected
                            }) {
                                // Normal playing state permits the existing question entry.
                                local = None;
                            }
                            let mut view = inner.view.lock().map_err(|_| ())?;
                            *view = event;
                            inner.pending.store(local.is_some(), Ordering::Release);
                        }
                    }
                    Ok(Err(_)) => return if shutdown { Ok(()) } else { Err(()) },
                    Err(_) => break,
                }
            }
            if child.0.try_wait().map_err(|_| ())?.is_some() {
                return if shutdown { Ok(()) } else { Err(()) };
            }
            if stopping.is_some_and(|at: Instant| at.elapsed() > Duration::from_secs(4)) {
                return Err(());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    })();
    inner.pending.store(false, Ordering::Release);
    if result.is_err()
        && let Ok(mut view) = inner.view.lock()
    {
        *view = Event {
            version: 1,
            kind: Kind::Failed as i32,
            code: "SESSION_EXITED".into(),
            ..Default::default()
        };
    }
    inner.terminated.store(true, Ordering::Release);
}

impl nai_studio::faq::drill::ReplyTicket for AutomaticReplyTicket {
    fn revoke(&self) {
        self.revoked.store(true, Ordering::Release);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn answer_receipt_requires_matching_sequence_and_all_samples() {
        let ticket = AutomaticReplyTicket::new(Instant::now() + Duration::from_secs(5), 1);
        let mut event = Event {
            request_sequence: 8,
            kind: Kind::Starting as i32,
            code: "REPLY_ANSWER_PLAYED".into(),
            samples: Some(120),
            played_samples: Some(119),
            ..Default::default()
        };
        ticket.observe_answer(8, &event);
        assert!(!ticket.answer_played());
        event.played_samples = Some(120);
        ticket.observe_answer(9, &event);
        assert!(!ticket.answer_played());
        event.code = "REPLY_COMPLETED".into();
        ticket.observe_answer(8, &event);
        assert!(!ticket.answer_played());
        event.code = "REPLY_ANSWER_PLAYED".into();
        ticket.clone().observe_answer(8, &event);
        assert!(ticket.answer_played());
    }

    #[test]
    fn revoked_queued_ticket_has_no_budget_and_wire_revocation_keeps_reply_identity() {
        let now = Instant::now();
        let ticket = AutomaticReplyTicket::new(now + Duration::from_secs(2), 4);
        let queued = ticket.clone();
        assert_eq!(queued.remaining_ms(now), Some(2000));
        assert_eq!(queued.remaining_ms(now + Duration::from_secs(2)), None);
        ticket.revoke();
        assert_eq!(queued.remaining_ms(now), None);

        let revoke = revoke_request(8, 7);
        assert!(studio_live_validation::request(&revoke, 7));
        assert_eq!(revoke.revoke_automatic_request_sequence, Some(7));
        assert!(studio_live_validation::request(
            &Request {
                version: 1,
                sequence: 8,
                command: Command::Stop as i32,
                ..Default::default()
            },
            7
        ));
    }
    #[test]
    fn supplied_reply_has_one_pending_slot_and_stop_never_waits_for_it() {
        let (tx, rx) = mpsc::sync_channel(2);
        let c = Controller(Arc::new(Inner {
            view: Mutex::new(Event {
                version: 1,
                kind: Kind::Starting as i32,
                busy: true,
                code: "PLAYING_PREPARED".into(),
                content_prepared: true,
                request_sequence: 4,
                ..Default::default()
            }),
            pending: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            shutdown: AtomicBool::new(false),
            terminated: AtomicBool::new(false),
            local_round: AtomicU64::new(2),
            actions: tx,
        }));
        assert!(c.reply_text("提问".into(), "回答".into()).is_ok());
        assert_eq!(
            c.reply_text("另一个问题".into(), "回答".into()),
            Err("BUSY".into())
        );
        let Action::Control(kind, text, reply, None) = rx.try_recv().unwrap() else {
            panic!("expected supplied reply");
        };
        assert_eq!(kind, Command::ReplyText);
        assert!(text.is_empty());
        assert_eq!(reply.unwrap().question, "提问");
        c.0.pending.store(false, Ordering::Release);
        let ticket = AutomaticReplyTicket::new(Instant::now() + Duration::from_secs(2), 2);
        assert_eq!(
            c.reviewed_reply("提问".into(), "回答".into(), ticket.clone(), 3),
            Err("REPLY_NOT_AVAILABLE".into())
        );
        assert!(rx.try_recv().is_err());
        c.reviewed_reply("提问".into(), "回答".into(), ticket.clone(), 4)
            .unwrap();
        let Action::Control(Command::ReplyText, _, _, Some((queued, 4))) = rx.try_recv().unwrap()
        else {
            panic!("expected same-sequence guarded reply");
        };
        ticket.revoke();
        assert!(queued.remaining_ms(Instant::now()).is_none());
        c.stop();
        assert!(c.0.stop.load(Ordering::Acquire));
        assert!(c.0.pending.load(Ordering::Acquire));
    }
    #[test]
    fn local_sequence_requires_explicit_preparation_receipts() {
        let mut event = Event {
            kind: Kind::Prepared as i32,
            visual_prepared: true,
            tts_prepared: true,
            ..Default::default()
        };
        assert_eq!(
            next_local_stage(Command::Prepare, &event),
            Some(Command::PrepareContent)
        );
        assert_eq!(next_local_stage(Command::PrepareContent, &event), None);
        event.kind = Kind::ContentPrepared as i32;
        assert_eq!(next_local_stage(Command::PrepareContent, &event), None);
        event.content_prepared = true;
        assert_eq!(
            next_local_stage(Command::PrepareContent, &event),
            Some(Command::PlayPrepared)
        );
        event.kind = Kind::Stopped as i32;
        assert_eq!(next_local_stage(Command::PrepareContent, &event), None);
    }
    #[test]
    fn unexpected_binary_and_profile_rejected() {
        assert!(
            Controller::new(
                PathBuf::from("x"),
                PathBuf::from("y"),
                PathBuf::from("z"),
                PathBuf::from("a")
            )
            .is_err()
        );
    }
    #[test]
    fn recognizes_current_embedded_program_without_a_fixed_basename() {
        let exe = std::env::current_exe().unwrap();
        let root = tempfile::tempdir().unwrap();
        let profile = root.path().join("session.json");
        std::fs::write(&profile, b"{}").unwrap();
        let artifacts = root.path().join("artifacts");
        let controller = Controller::new(exe.clone(), exe, profile, artifacts.clone()).unwrap();
        controller.shutdown_wait().unwrap();
        assert!(!artifacts.exists());
    }
    #[test]
    fn malformed_event_rejected() {
        assert!(packet(&mut &[0, 0, 0, 0][..], 0).is_err());
        assert!(packet(&mut &[1, 0, 0, 0, 255][..], 0).is_err());
    }
}
