use super::Preview;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// 自动回复许可票据端口：由宿主实现并在撤销时失效，领域层只依赖撤销语义。
pub trait ReplyTicket: Clone {
    fn revoke(&self);
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", tag = "action", deny_unknown_fields)]
pub enum Action {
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
pub struct Status {
    enabled: bool,
    generation: u32,
    last_event: u32,
    pending_event: Option<u32>,
    decision: Option<Preview>,
    playback: bool,
}

struct Candidate<T: ReplyTicket> {
    id: u32,
    until: Instant,
    decision: Preview,
    ticket: Option<T>,
}

pub struct Drill<T: ReplyTicket> {
    generation: u32,
    expires: Option<Instant>,
    last_event: u32,
    pending: Option<Candidate<T>>,
    playback_round: Option<u64>,
}

impl<T: ReplyTicket> Default for Drill<T> {
    fn default() -> Self {
        Self {
            generation: 0,
            expires: None,
            last_event: 0,
            pending: None,
            playback_round: None,
        }
    }
}

impl<T: ReplyTicket> Drill<T> {
    pub fn disable(&mut self) {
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

    pub fn check_round(&mut self, round: u64) {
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

    pub fn status(&mut self, now: Instant) -> Status {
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

    pub fn enable(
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

    pub fn submit(
        &mut self,
        generation: u32,
        id: u32,
        now: Instant,
        decide: impl FnOnce() -> Result<Preview, String>,
        make_ticket: impl FnOnce(Instant, u64) -> T,
        dispatch: impl FnOnce(&str, T) -> Result<(), String>,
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
                let ticket = make_ticket(until, round);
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
    use std::cell::Cell;
    use std::rc::Rc;

    #[derive(Clone)]
    struct TestTicket(Rc<Cell<bool>>);

    impl ReplyTicket for TestTicket {
        fn revoke(&self) {
            self.0.set(true);
        }
    }

    fn ticket(_: Instant, _: u64) -> TestTicket {
        TestTicket(Rc::new(Cell::new(false)))
    }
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
                ticket,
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
                .submit(first, 1, now, decide, ticket, no_dispatch)
                .unwrap()
                .pending_event,
            Some(1)
        );
        assert!(
            matches!(drill.submit(first, 1, now, decide, ticket, no_dispatch), Err(error) if error == "DRILL_STALE")
        );
        assert!(
            matches!(drill.submit(first, 2, now, decide, ticket, no_dispatch), Err(error) if error == "DRILL_BUSY")
        );
        assert!(
            drill
                .status(now + Duration::from_secs(15))
                .pending_event
                .is_none()
        );
        assert!(
            matches!(drill.submit(first, 1, now + Duration::from_secs(15), decide, ticket, no_dispatch), Err(error) if error == "DRILL_STALE")
        );
        drill
            .submit(
                first,
                2,
                now + Duration::from_secs(15),
                decide,
                ticket,
                no_dispatch,
            )
            .unwrap();
        drill.disable();
        assert!(drill.status(now).pending_event.is_none());
        assert!(
            matches!(drill.submit(first, 3, now, decide, ticket, no_dispatch), Err(error) if error == "DRILL_NOT_ENABLED")
        );
        let next = drill.enable(now, None).unwrap().generation;
        assert!(
            matches!(drill.submit(first, 3, now, decide, ticket, no_dispatch), Err(error) if error == "DRILL_STALE")
        );
        assert!(
            matches!(drill.submit(next, 1, now + Duration::from_secs(60), decide, ticket, no_dispatch), Err(error) if error == "DRILL_NOT_ENABLED")
        );
    }
}
