use super::Preview;
use nai_workbench_host::v561_live::AutomaticReplyTicket;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", tag = "action", deny_unknown_fields)]
pub(in super::super) enum Action {
    Status,
    Enable,
    EnablePlayback,
    Disable,
    Event {
        generation: u32,
        id: u32,
        question: String,
        participant: Option<String>,
    },
}

#[derive(Serialize)]
pub(in super::super) struct Status {
    enabled: bool,
    generation: u32,
    last_event: u32,
    pending_event: Option<u32>,
    decision: Option<Preview>,
    playback: bool,
}

struct Candidate {
    id: u32,
    until: Instant,
    decision: Preview,
    ticket: Option<AutomaticReplyTicket>,
}

#[derive(Default)]
pub(in super::super) struct Drill {
    generation: u32,
    expires: Option<Instant>,
    last_event: u32,
    pending: Option<Candidate>,
    playback_round: Option<u64>,
}

impl Drill {
    pub(in super::super) fn disable(&mut self) {
        self.expires = None;
        self.playback_round = None;
        self.clear_candidate();
    }

    fn clear_candidate(&mut self) {
        if let Some(candidate) = self.pending.take()
            && let Some(ticket) = candidate.ticket
        {
            ticket.revoke();
        }
    }

    pub(in super::super) fn check_round(&mut self, round: u64) {
        if self
            .playback_round
            .is_some_and(|expected| expected != round)
        {
            self.disable();
        }
    }

    fn prune(&mut self, now: Instant) {
        if self.expires.is_some_and(|until| now >= until) {
            self.disable();
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|candidate| now >= candidate.until)
        {
            self.clear_candidate();
        }
    }

    pub(in super::super) fn status(&mut self, now: Instant) -> Status {
        self.prune(now);
        Status {
            enabled: self.expires.is_some(),
            generation: self.generation,
            last_event: self.last_event,
            pending_event: self.pending.as_ref().map(|candidate| candidate.id),
            decision: self
                .pending
                .as_ref()
                .map(|candidate| candidate.decision.clone()),
            playback: self.playback_round.is_some(),
        }
    }

    pub(in super::super) fn enable(
        &mut self,
        now: Instant,
        playback_round: Option<u64>,
    ) -> Result<Status, &'static str> {
        self.disable();
        self.generation = self.generation.checked_add(1).ok_or("DRILL_EXHAUSTED")?;
        self.last_event = 0;
        self.expires = Some(now + Duration::from_secs(60));
        self.playback_round = playback_round;
        Ok(self.status(now))
    }

    pub(in super::super) fn submit(
        &mut self,
        generation: u32,
        id: u32,
        now: Instant,
        decide: impl FnOnce() -> Result<Preview, String>,
        dispatch: impl FnOnce(&str, AutomaticReplyTicket) -> Result<(), String>,
    ) -> Result<Status, String> {
        self.prune(now);
        let until = self.expires.ok_or("DRILL_NOT_ENABLED")?;
        if generation != self.generation || id <= self.last_event {
            return Err("DRILL_STALE".into());
        }
        if self.pending.is_some() {
            return Err("DRILL_BUSY".into());
        }
        let decision = decide()?;
        self.last_event = id;
        if let Some(answer) = decision.answer.as_deref() {
            let until = until.min(now + Duration::from_secs(15));
            let ticket = if let Some(round) = self.playback_round {
                let ticket = AutomaticReplyTicket::new(until, round);
                dispatch(answer, ticket.clone())?;
                Some(ticket)
            } else {
                None
            };
            self.pending = Some(Candidate {
                id,
                until,
                decision,
                ticket,
            });
            return Ok(self.status(now));
        }
        let mut status = self.status(now);
        status.decision = Some(decision);
        Ok(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playback_drill_issues_one_candidate_and_new_round_revokes_authorization() {
        let now = Instant::now();
        let mut drill = Drill::default();
        let generation = drill.enable(now, Some(4)).unwrap().generation;
        let result = drill
            .submit(
                generation,
                1,
                now,
                || {
                    Ok(Preview {
                        outcome: "answer",
                        rule: "exact_faq",
                        revision: Some(2),
                        answer: Some("已确认".into()),
                    })
                },
                |answer, _| {
                    assert_eq!(answer, "已确认");
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(result.pending_event, Some(1));
        assert!(result.playback);
        drill.check_round(5);
        let status = drill.status(now);
        assert!(!status.enabled);
        assert!(status.pending_event.is_none());
    }

    #[test]
    fn expired_revoked_and_replayed_events_never_create_candidates() {
        let now = Instant::now();
        let mut drill = Drill::default();
        let decide = || {
            Ok(Preview {
                outcome: "answer",
                rule: "exact_faq",
                revision: Some(2),
                answer: Some("已确认".into()),
            })
        };
        let no_dispatch = |_: &str, _| panic!("read-only drill cannot dispatch");
        let first = drill.enable(now, None).unwrap().generation;
        assert_eq!(
            drill
                .submit(first, 1, now, decide, no_dispatch)
                .unwrap()
                .pending_event,
            Some(1)
        );
        assert!(
            matches!(drill.submit(first, 1, now, decide, no_dispatch), Err(error) if error == "DRILL_STALE")
        );
        assert!(
            matches!(drill.submit(first, 2, now, decide, no_dispatch), Err(error) if error == "DRILL_BUSY")
        );
        assert!(
            drill
                .status(now + Duration::from_secs(15))
                .pending_event
                .is_none()
        );
        assert!(
            matches!(drill.submit(first, 1, now + Duration::from_secs(15), decide, no_dispatch), Err(error) if error == "DRILL_STALE")
        );
        drill
            .submit(first, 2, now + Duration::from_secs(15), decide, no_dispatch)
            .unwrap();
        drill.disable();
        assert!(drill.status(now).pending_event.is_none());
        assert!(
            matches!(drill.submit(first, 3, now, decide, no_dispatch), Err(error) if error == "DRILL_NOT_ENABLED")
        );
        let next = drill.enable(now, None).unwrap().generation;
        assert!(
            matches!(drill.submit(first, 3, now, decide, no_dispatch), Err(error) if error == "DRILL_STALE")
        );
        assert!(
            matches!(drill.submit(next, 1, now + Duration::from_secs(60), decide, no_dispatch), Err(error) if error == "DRILL_NOT_ENABLED")
        );
    }
}
