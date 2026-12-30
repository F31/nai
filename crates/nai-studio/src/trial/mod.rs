use nai_contracts::studio_audition::{Event, Kind};
use nai_workbench_host::audition_supervisor::Controller;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Trial {
    pub epoch: u32,
    pub opened: bool,
    pub audio: Option<Controller>,
    pub voice_memory: crate::faq::Memory,
    pub semantic: Option<nai_runtime_core::foundation::Operation>,
    pub candidate: Option<Candidate>,
    pub bridge: Option<crate::danmaku_bridge::Bridge>,
    pending_bridge_reply: Option<(u32, String)>,
    last_bridge_reply: Option<(u32, String, Instant)>,
    candidate_seq: u32,
    context: bool,
    last_request: u32,
    pending: Option<(u32, bool)>,
}

pub struct Candidate {
    pub id: u32,
    pub revision: u32,
    pub participant: String,
    pub answer: crate::faq::Answer,
    pub expires: Instant,
    pub from_bridge: bool,
}

impl Trial {
    pub fn stage_candidate(
        &mut self,
        revision: u32,
        participant: String,
        answer: crate::faq::Answer,
        now: Instant,
    ) -> Result<&Candidate, &'static str> {
        self.candidate_seq = self.candidate_seq.checked_add(1).ok_or("STATE_FAILED")?;
        self.candidate = Some(Candidate {
            id: self.candidate_seq,
            revision,
            participant,
            answer,
            expires: now + Duration::from_secs(30),
            from_bridge: false,
        });
        self.candidate.as_ref().ok_or("STATE_FAILED")
    }

    pub fn take_candidate(
        &mut self,
        id: u32,
        revision: Option<u32>,
        now: Instant,
    ) -> Result<Candidate, &'static str> {
        let candidate = self.candidate.as_ref().ok_or("TRIAL_STALE")?;
        if candidate.id != id || Some(candidate.revision) != revision || candidate.expires <= now {
            return Err("TRIAL_STALE");
        }
        self.candidate.take().ok_or("TRIAL_STALE")
    }
}

impl Trial {
    pub fn enter(&mut self) -> Result<u32, &'static str> {
        if self.opened || self.audio.as_ref().is_some_and(|audio| audio.status().busy) {
            return Err("BUSY");
        }
        self.epoch = self.epoch.checked_add(1).ok_or("STATE_FAILED")?;
        self.opened = true;
        self.last_request = 0;
        self.context = false;
        self.candidate = None;
        self.pending = None;
        self.voice_memory = Default::default();
        // Drop the previous controller so the new epoch starts from a clean
        // IDLE frame instead of exposing the last terminal event, and so its
        // completion cannot repopulate the freshly reset voice memory.
        self.audio = None;
        Ok(self.epoch)
    }

    pub fn check(&self, epoch: u32) -> Result<(), &'static str> {
        if self.opened && epoch == self.epoch {
            Ok(())
        } else {
            Err("TRIAL_CLOSED")
        }
    }

    pub fn leave(&mut self) {
        self.bridge = None;
        if let Some(op) = self.semantic.take() {
            op.cancel();
        }
        self.reset_bridge_memory();
        self.opened = false;
        self.pending = None;
        self.context = false;
        self.candidate = None;
        self.voice_memory = Default::default();
        if let Some(audio) = &self.audio {
            audio.stop();
        }
    }

    pub fn reset_bridge_memory(&mut self) {
        self.pending_bridge_reply = None;
        self.last_bridge_reply = None;
    }

    pub fn track_bridge_reply(&mut self, reply: Option<(u32, String)>) {
        self.pending_bridge_reply = reply;
    }

    pub fn recently_played_bridge_reply(&self, revision: u32, text: &str, now: Instant) -> bool {
        self.last_bridge_reply
            .as_ref()
            .is_some_and(|(version, answer, played)| {
                *version == revision
                    && answer == text
                    && now.saturating_duration_since(*played) < Duration::from_secs(30)
            })
    }

    pub fn observe_audio(&mut self, event: &Event, now: Instant) {
        self.voice_memory.expire(now);
        if !event.busy
            && event.kind == Kind::Completed as i32
            && event.code == "COMPLETED"
            && event
                .samples
                .is_some_and(|samples| samples > 0 && event.played_samples == Some(samples))
        {
            self.voice_memory.complete(event.request_sequence, now);
            // Every private reply uses a fresh controller whose first request is sequence 1.
            if event.request_sequence == 1
                && let Some((revision, answer)) = self.pending_bridge_reply.take()
            {
                self.last_bridge_reply = Some((revision, answer, now));
            }
        } else if !event.busy
            && matches!(
                Kind::try_from(event.kind),
                Ok(Kind::Cancelled | Kind::Failed)
            )
        {
            self.voice_memory.discard_pending();
            self.pending_bridge_reply = None;
        }
    }

    pub fn ask(
        &mut self,
        epoch: u32,
        request: u32,
        question: &str,
    ) -> Result<&'static str, &'static str> {
        self.check(epoch)?;
        if request <= self.last_request || self.pending.is_some() {
            return Err("BUSY");
        }
        if question.len() > 1024 {
            return Err("TEXT_INVALID");
        }
        let question = question
            .trim()
            .trim_end_matches(['？', '?', '。'])
            .trim_end();
        let (answer, bind_subject) = match question {
            "A款有什么规格" | "A 款有什么规格" => (
                "回答：A 款容量为 500 毫升。依据：示例 FAQ「A 款规格」。",
                true,
            ),
            "它能放洗碗机吗" if self.context => (
                "回答：A 款建议手洗。依据：示例 FAQ「A 款清洁」；沿用已显示的 A 款上下文。",
                true,
            ),
            "它能放洗碗机吗" => ("澄清：请先说明你指的是哪一款。", false),
            "" => return Err("TEXT_INVALID"),
            _ => ("转人工：练习知识中没有已确认的答案。", false),
        };
        self.last_request = request;
        self.pending = Some((request, bind_subject));
        Ok(answer)
    }

    pub fn displayed(&mut self, epoch: u32, request: u32) -> Result<(), &'static str> {
        self.check(epoch)?;
        let Some((pending, bind_subject)) = self.pending else {
            return Err("TRIAL_STALE");
        };
        if pending != request {
            return Err("TRIAL_STALE");
        }
        self.pending = None;
        self.context |= bind_subject;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_reply_memory_requires_full_playback_and_expires() {
        let mut trial = Trial::default();
        let now = Instant::now();
        trial.track_bridge_reply(Some((3, "已确认答复".into())));
        let mut event = Event {
            kind: Kind::Completed as i32,
            code: "COMPLETED".into(),
            request_sequence: 1,
            samples: Some(100),
            played_samples: Some(99),
            ..Default::default()
        };
        trial.observe_audio(&event, now);
        assert!(!trial.recently_played_bridge_reply(3, "已确认答复", now));
        event.played_samples = Some(100);
        trial.observe_audio(&event, now);
        assert!(trial.recently_played_bridge_reply(3, "已确认答复", now));
        assert!(!trial.recently_played_bridge_reply(4, "已确认答复", now));
        assert!(!trial.recently_played_bridge_reply(
            3,
            "已确认答复",
            now + Duration::from_secs(30)
        ));
        trial.reset_bridge_memory();
        assert!(!trial.recently_played_bridge_reply(3, "已确认答复", now));
    }

    #[test]
    fn follow_up_uses_only_acknowledged_context_in_current_trial() {
        let mut trial = Trial::default();
        let epoch = trial.enter().unwrap();
        assert!(
            trial
                .ask(epoch, 1, "它能放洗碗机吗？")
                .unwrap()
                .contains("澄清")
        );
        trial.displayed(epoch, 1).unwrap();
        assert!(
            trial
                .ask(epoch, 2, "A 款有什么规格？")
                .unwrap()
                .contains("500")
        );
        assert!(trial.displayed(epoch, 1).is_err());
        assert!(trial.ask(epoch, 3, "它能放洗碗机吗？").is_err());
        trial.displayed(epoch, 2).unwrap();
        assert!(
            trial
                .ask(epoch, 3, "它能放洗碗机吗？")
                .unwrap()
                .contains("手洗")
        );
        trial.leave();
        let next = trial.enter().unwrap();
        assert!(trial.displayed(epoch, 3).is_err());
        assert!(
            trial
                .ask(next, 1, "它能放洗碗机吗？")
                .unwrap()
                .contains("澄清")
        );
        trial.displayed(next, 1).unwrap();
        assert!(trial.ask(next, 2, "运费多少？").unwrap().contains("转人工"));
    }
}

#[cfg(test)]
mod candidate_tests {
    use super::*;

    fn answer() -> crate::faq::Answer {
        let fixture = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(fixture.path(), br#"{"version":1,"revision":1,"entries":[{"question":"size","answer":"500 ml","confirmed":true}]}"#).unwrap();
        let faq = crate::faq::load(fixture.path()).unwrap();
        faq.answer("size", "", &Default::default()).unwrap()
    }

    #[test]
    fn candidate_is_one_shot_versioned_and_expires() {
        let mut trial = Trial::default();
        trial.enter().unwrap();
        let now = Instant::now();
        let first = trial
            .stage_candidate(1, "viewer".into(), answer(), now)
            .unwrap()
            .id;
        assert!(trial.take_candidate(first, Some(2), now).is_err());
        assert_eq!(
            trial
                .take_candidate(first, Some(1), now)
                .unwrap()
                .participant,
            "viewer"
        );
        assert!(trial.take_candidate(first, Some(1), now).is_err());
        let second = trial
            .stage_candidate(1, "viewer".into(), answer(), now)
            .unwrap()
            .id;
        assert!(
            trial
                .take_candidate(second, Some(1), now + Duration::from_secs(30))
                .is_err()
        );
        trial.leave();
        trial.enter().unwrap();
        assert!(trial.take_candidate(second, Some(1), now).is_err());
    }
}

#[cfg(test)]
mod epoch_tests {
    use super::*;
    use nai_contracts::identifiers::{AUDITION_CONTROL_STEM, STREAM_AUDIO_OUTPUT_STEM};

    #[test]
    fn enter_clears_the_previous_controller() {
        let dir = tempfile::tempdir().unwrap();
        let engine = dir.path().join(format!("{AUDITION_CONTROL_STEM}{}", std::env::consts::EXE_SUFFIX));
        let audio = dir.path().join(format!("{STREAM_AUDIO_OUTPUT_STEM}{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&engine, b"").unwrap();
        std::fs::write(&audio, b"").unwrap();
        let mut trial = Trial::default();
        trial.enter().unwrap();
        trial.audio = Some(
            nai_workbench_host::audition_supervisor::Controller::new(engine, audio, None).unwrap(),
        );
        trial.leave();
        assert!(
            trial.audio.is_some(),
            "leave stops but retains the controller until the next epoch starts"
        );
        trial.enter().unwrap();
        assert!(
            trial.audio.is_none(),
            "a new epoch must not expose the previous controller's terminal frame"
        );
    }
}
