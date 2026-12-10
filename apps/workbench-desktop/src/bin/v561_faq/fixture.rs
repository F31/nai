use super::{ConfirmedFaq, Memory, Preview};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

const EVENT_WINDOW_MS: u64 = 30_000;
const MAX_FIXTURE_SPAN_MS: u64 = 86_400_000;
const MAX_TIMESTAMP_MS: u64 = 9_007_199_254_740_991;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Comment {
    source: String,
    event_id: String,
    participant: String,
    sent_at_ms: u64,
    text: String,
}

#[derive(Serialize)]
pub(in super::super) struct Outcome {
    event_id: String,
    decision: Option<Preview>,
    skipped: Option<&'static str>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Input {
    Batch(Vec<Comment>),
    Scenario(Scenario),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scenario {
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    Advance {
        at_ms: u64,
    },
    Connect {
        room: String,
        generation: u32,
    },
    Disconnect {
        generation: u32,
    },
    Revoke {
        generation: u32,
    },
    Comment {
        room: String,
        generation: u32,
        event: Comment,
    },
}

fn valid(comment: &Comment) -> bool {
    comment.source == "douyin_companion_fixture"
        && synthetic(&comment.event_id)
        && synthetic(&comment.participant)
        && (1..=MAX_TIMESTAMP_MS).contains(&comment.sent_at_ms)
        && !comment.text.trim().is_empty()
        && comment.text.chars().count() <= 256
        && !comment.text.chars().any(char::is_control)
}

fn synthetic(id: &str) -> bool {
    id.strip_prefix("fixture-").is_some_and(|suffix| {
        (1..=48).contains(&suffix.len())
            && suffix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    })
}

pub(in super::super) fn replay(
    raw: &str,
    faq: &ConfirmedFaq,
) -> Result<Vec<Outcome>, &'static str> {
    let invalid = "FIXTURE_INVALID";
    if raw.len() > 65536 {
        return Err(invalid);
    }
    let steps = match serde_json::from_str(raw).map_err(|_| invalid)? {
        Input::Scenario(scenario) => scenario.steps,
        Input::Batch(events) if events.len() <= 64 => {
            let room = "fixture-legacy".to_owned();
            let mut steps = vec![Step::Connect {
                room: room.clone(),
                generation: 1,
            }];
            steps.extend(events.into_iter().map(|event| Step::Comment {
                room: room.clone(),
                generation: 1,
                event,
            }));
            steps
        }
        Input::Batch(_) => return Err(invalid),
    };
    if steps.len() > 65 {
        return Err(invalid);
    }
    let mut seen = HashSet::new();
    let mut memory = Memory::default();
    let mut outcomes = Vec::with_capacity(steps.len());
    let mut room = None;
    let mut generation = 0;
    let mut revoked = false;
    let mut timestamps = HashMap::<String, u64>::new();
    let real_origin = Instant::now();
    let mut origin = None;
    let mut clock = None;
    for (index, step) in steps.into_iter().enumerate() {
        let (event_room, event_generation, comment) = match step {
            Step::Advance { at_ms } => {
                if !(1..=MAX_TIMESTAMP_MS).contains(&at_ms)
                    || clock.is_some_and(|previous| at_ms < previous)
                    || at_ms.saturating_sub(*origin.get_or_insert(at_ms)) > MAX_FIXTURE_SPAN_MS
                {
                    return Err(invalid);
                }
                clock = Some(at_ms);
                continue;
            }
            Step::Connect {
                room: next,
                generation: next_generation,
            } => {
                if !synthetic(&next) || next_generation <= generation {
                    return Err(invalid);
                }
                room = Some(next);
                generation = next_generation;
                revoked = false;
                timestamps.clear();
                memory = Memory::default();
                continue;
            }
            Step::Disconnect {
                generation: closing,
            } => {
                if room.is_none() || closing != generation {
                    return Err(invalid);
                }
                room = None;
                timestamps.clear();
                memory = Memory::default();
                continue;
            }
            Step::Revoke {
                generation: closing,
            } => {
                if room.is_none() || closing != generation {
                    return Err(invalid);
                }
                room = None;
                revoked = true;
                timestamps.clear();
                memory = Memory::default();
                continue;
            }
            Step::Comment {
                room,
                generation,
                event,
            } => (room, generation, event),
        };
        if !synthetic(&event_room) || event_generation == 0 || !valid(&comment) {
            return Err(invalid);
        }
        let key = (event_room, comment.event_id.clone());
        let skipped = if generation != 0 && event_generation != generation {
            Some("old_connection")
        } else if room.is_none() {
            Some(if revoked { "revoked" } else { "disconnected" })
        } else if room.as_deref() != Some(key.0.as_str()) {
            Some("wrong_room")
        } else if seen.contains(&key) {
            Some("duplicate")
        } else if let Some(at) = clock {
            if comment.sent_at_ms > at {
                Some("future_event")
            } else if at - comment.sent_at_ms > EVENT_WINDOW_MS {
                Some("expired_event")
            } else if timestamps
                .get(&comment.participant)
                .is_some_and(|last| comment.sent_at_ms < *last)
            {
                Some("out_of_order")
            } else {
                None
            }
        } else {
            None
        };
        let decision = if skipped.is_none() {
            seen.insert(key);
            if clock.is_some() {
                timestamps.insert(comment.participant.clone(), comment.sent_at_ms);
            }
            let offset = clock.zip(origin).map_or(0, |(at, origin)| at - origin);
            let now = real_origin
                .checked_add(Duration::from_millis(offset))
                .ok_or(invalid)?;
            let decision = faq.preview(&comment.text, &comment.participant, &memory);
            if let Ok(answer) = faq.answer(&comment.text, &comment.participant, &memory) {
                let sequence = index as u64;
                memory.queued(sequence, &comment.participant, answer, now);
                memory.complete(sequence + 1, now);
            }
            Some(decision)
        } else {
            None
        };
        outcomes.push(Outcome {
            event_id: comment.event_id,
            decision,
            skipped,
        });
    }
    Ok(outcomes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_distinguishes_same_viewer_duplicates_and_handoff() {
        let faq = super::super::decode(br#"{"version":1,"revision":2,"entries":[
            {"question":"size","answer":"500 ml","confirmed":true,"subject":"A"},
            {"question":"clean A","answer":"hand wash","confirmed":true,"subject":"A","follow_up":"clean it"}
        ]}"#).unwrap();
        let event = |id, who, text| {
            serde_json::json!({
                "source":"douyin_companion_fixture","eventId":id,"participant":who,"sentAtMs":123,"text":text
            })
        };
        let input = serde_json::json!([
            event("fixture-1", "fixture-a", "size"),
            event("fixture-1", "fixture-a", "size"),
            event("fixture-2", "fixture-b", "clean it"),
            event("fixture-3", "fixture-a", "clean it"),
            event("fixture-4", "fixture-a", "unknown")
        ]);
        let rows = replay(&input.to_string(), &faq).unwrap();
        assert_eq!(rows[0].decision.as_ref().unwrap().rule, "exact_faq");
        assert!(rows[1].decision.is_none());
        assert_eq!(rows[1].skipped, Some("duplicate"));
        assert_eq!(rows[2].decision.as_ref().unwrap().outcome, "clarify");
        assert_eq!(
            rows[3].decision.as_ref().unwrap().rule,
            "same_participant_topic"
        );
        assert_eq!(rows[4].decision.as_ref().unwrap().outcome, "handoff");
        assert!(
            replay(
                &serde_json::json!([event("real", "fixture-a", "size")]).to_string(),
                &faq
            )
            .is_err()
        );
    }

    #[test]
    fn reconnect_keeps_room_dedup_but_discards_previous_viewer_context() {
        let faq = super::super::decode(br#"{"version":1,"revision":2,"entries":[
            {"question":"size","answer":"500 ml","confirmed":true,"subject":"A"},
            {"question":"clean A","answer":"hand wash","confirmed":true,"subject":"A","follow_up":"clean it"}
        ]}"#).unwrap();
        let event = |room, generation, id, text| {
            serde_json::json!({
                "action":"comment","room":room,"generation":generation,
                "event":{"source":"douyin_companion_fixture","eventId":id,"participant":"fixture-a","sentAtMs":123,"text":text}
            })
        };
        let input = serde_json::json!({"steps":[
            {"action":"connect","room":"fixture-room","generation":1},
            event("fixture-room",1,"fixture-1","size"),
            {"action":"disconnect","generation":1},
            event("fixture-room",1,"fixture-2","clean it"),
            {"action":"connect","room":"fixture-room","generation":2},
            event("fixture-room",1,"fixture-2","clean it"),
            event("fixture-other",2,"fixture-2","clean it"),
            event("fixture-room",2,"fixture-1","size"),
            event("fixture-room",2,"fixture-2","clean it"),
            {"action":"connect","room":"fixture-other","generation":3},
            event("fixture-room",3,"fixture-3","size"),
            event("fixture-other",3,"fixture-1","size")
        ]});
        let rows = replay(&input.to_string(), &faq).unwrap();
        assert_eq!(
            rows.iter().map(|row| row.skipped).collect::<Vec<_>>(),
            [
                None,
                Some("disconnected"),
                Some("old_connection"),
                Some("wrong_room"),
                Some("duplicate"),
                None,
                Some("wrong_room"),
                None
            ]
        );
        assert_eq!(rows[5].decision.as_ref().unwrap().outcome, "clarify");
        assert_eq!(rows[7].decision.as_ref().unwrap().outcome, "answer");
    }

    #[test]
    fn timed_replay_rejects_expired_unordered_and_revoked_events() {
        let faq = super::super::decode(br#"{"version":1,"revision":1,"entries":[
            {"question":"\u89c4\u683c","answer":"500 ml","confirmed":true,"subject":"A"},
            {"question":"wash A","answer":"hand wash","confirmed":true,"subject":"A","follow_up":"\u600e\u4e48\u6e05\u6d17"}
        ]}"#).unwrap();
        let rows = replay(
            include_str!("../../../../../tests/v561/fixtures/douyin-timed-replay.json"),
            &faq,
        )
        .unwrap();
        assert_eq!(
            rows.iter().map(|row| row.skipped).collect::<Vec<_>>(),
            [
                None,
                Some("out_of_order"),
                Some("duplicate"),
                Some("expired_event"),
                Some("future_event"),
                Some("revoked"),
                Some("old_connection"),
                Some("wrong_room"),
                None
            ]
        );
        assert_eq!(rows[0].decision.as_ref().unwrap().outcome, "answer");
        assert_eq!(rows[8].decision.as_ref().unwrap().outcome, "clarify");
        assert!(
            replay(
                r#"{"steps":[{"action":"advance","at_ms":12},{"action":"advance","at_ms":11}]}"#,
                &faq
            )
            .is_err()
        );
        assert!(replay(r#"{"steps":[{"action":"connect","room":"fixture-room","generation":1},{"action":"revoke","generation":1},{"action":"connect","room":"fixture-room","generation":1}]}"#, &faq).is_err());
    }
}
