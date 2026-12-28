use nai_contracts::studio_live::{Event, Kind};
use serde::{Deserialize, Serialize};
pub(super) mod drill;
pub(super) mod fixture;
pub(super) mod semantic;
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    path::Path,
    time::{Duration, Instant},
};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Document {
    pub version: u32,
    pub revision: u32,
    pub entries: Vec<Entry>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    question: String,
    answer: String,
    confirmed: bool,
    subject: Option<String>,
    follow_up: Option<String>,
}

pub(super) struct Answer {
    pub text: String,
    pub subject: Option<String>,
    uses_context: bool,
}

#[derive(Clone, Serialize)]
pub(super) struct Preview {
    outcome: &'static str,
    rule: &'static str,
    revision: Option<u32>,
    answer: Option<String>,
}

#[derive(Default)]
pub(super) struct ConfirmedFaq {
    pub revision: Option<u32>,
    entries: BTreeMap<String, Answer>,
    follow_ups: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Clone, Default)]
pub(super) struct Memory {
    people: BTreeMap<String, (String, Instant)>,
    pending: Option<(u64, String, Option<String>, Instant)>,
}

impl Memory {
    pub fn observe(&mut self, view: &Event, now: Instant) {
        self.expire(now);
        if view.code == "PLAYING_PREPARED" {
            *self = Self::default();
            return;
        }
        if view.code != "REPLY_ANSWER_PLAYED"
            || view.kind != Kind::Starting as i32
            || !view.busy
            || view.epoch == 0
            || !view
                .samples
                .is_some_and(|n| n > 0 && view.played_samples == Some(n))
        {
            return;
        }
        self.complete(view.request_sequence, now);
    }

    pub fn expire(&mut self, now: Instant) {
        self.people.retain(|_, (_, since)| {
            now.saturating_duration_since(*since) < Duration::from_secs(120)
        });
    }

    pub fn discard_pending(&mut self) {
        self.pending = None;
    }

    pub fn complete(&mut self, sequence: u64, now: Instant) {
        if self
            .pending
            .as_ref()
            .is_none_or(|(seq, _, _, _)| *seq != sequence)
        {
            return;
        }
        let Some((_, person, subject, since)) = self.pending.take() else {
            return;
        };
        if now.saturating_duration_since(since) >= Duration::from_secs(120) {
            return;
        }
        let Some(subject) = subject else {
            self.people.remove(&person);
            return;
        };
        if self.people.len() >= 8
            && !self.people.contains_key(&person)
            && let Some(oldest) = self
                .people
                .iter()
                .min_by_key(|(_, (_, since))| *since)
                .map(|(id, _)| id.clone())
        {
            self.people.remove(&oldest);
        }
        self.people.insert(person, (subject, since));
    }

    pub fn queued(&mut self, previous: u64, person: &str, answer: Answer, now: Instant) {
        self.pending = previous
            .checked_add(1)
            .filter(|_| !person.is_empty())
            .map(|seq| (seq, person.to_owned(), answer.subject, now));
    }
}

impl ConfirmedFaq {
    pub fn candidates(&self) -> Vec<(String, String)> {
        self.entries
            .iter()
            .map(|(question, answer)| (question.clone(), answer.text.clone()))
            .collect()
    }
    pub fn answer(
        &self,
        question: &str,
        person: &str,
        memory: &Memory,
    ) -> Result<Answer, &'static str> {
        let question = key(question);
        if let Some(answer) = self.entries.get(question) {
            return Ok(Answer {
                text: answer.text.clone(),
                subject: answer.subject.clone(),
                uses_context: false,
            });
        }
        let topics = self.follow_ups.get(question).ok_or("FAQ_NO_MATCH")?;
        let (subject, _) = memory.people.get(person).ok_or("FAQ_CLARIFY")?;
        let text = topics.get(subject).ok_or("FAQ_CLARIFY")?;
        Ok(Answer {
            text: text.clone(),
            subject: Some(subject.clone()),
            uses_context: true,
        })
    }

    pub fn preview(&self, question: &str, person: &str, memory: &Memory) -> Preview {
        let (outcome, rule, answer) = match self.answer(question, person, memory) {
            Ok(answer) if answer.uses_context => {
                ("answer", "same_participant_topic", Some(answer.text))
            }
            Ok(answer) => ("answer", "exact_faq", Some(answer.text)),
            Err("FAQ_CLARIFY") => ("clarify", "topic_required", None),
            Err(_) => ("handoff", "no_confirmed_match", None),
        };
        Preview {
            outcome,
            rule,
            answer,
            revision: self.revision,
        }
    }
}

pub(super) fn key(question: &str) -> &str {
    question.trim().trim_end_matches(['?', '？']).trim_end()
}

pub(super) fn read_document(path: &Path) -> Result<Option<Document>, &'static str> {
    const LIMIT: u64 = 32768;
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(None);
        }
        Err(_) => return Err("FAQ_CONFIG_INVALID"),
    };
    let mut bytes = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "FAQ_CONFIG_INVALID")?;
    if bytes.len() as u64 > LIMIT {
        return Err("FAQ_CONFIG_INVALID");
    }
    serde_json::from_slice(&bytes).map(Some).map_err(|_| "FAQ_CONFIG_INVALID")
}

#[cfg(test)]
pub(super) fn load(path: &Path) -> Result<ConfirmedFaq, &'static str> {
    read_document(path)?.map(compile).transpose().map(Option::unwrap_or_default)
}

#[cfg(test)]
fn decode(bytes: &[u8]) -> Result<ConfirmedFaq, &'static str> {
    compile(serde_json::from_slice(bytes).map_err(|_| "FAQ_CONFIG_INVALID")?)
}

pub(super) fn compile(document: Document) -> Result<ConfirmedFaq, &'static str> {
    let invalid = "FAQ_CONFIG_INVALID";
    if document.version != 1 || document.revision == 0 || document.entries.len() > 16 {
        return Err(invalid);
    }
    let mut faq = BTreeMap::new();
    let mut follow_ups = BTreeMap::<String, BTreeMap<String, String>>::new();
    for entry in document.entries {
        let question = key(&entry.question);
        if !entry.confirmed
            || question.is_empty()
            || entry.question.chars().count() > 128
            || entry.answer.trim().is_empty()
            || entry.answer.chars().count() > 256
            || faq.contains_key(question)
            || entry.subject.as_ref().is_some_and(|subject| {
                subject.trim().is_empty()
                    || subject.trim() != subject
                    || subject.chars().count() > 64
            })
        {
            return Err(invalid);
        }
        if let Some(follow_up) = entry.follow_up {
            let subject = entry.subject.as_ref().ok_or(invalid)?;
            let normalized = key(&follow_up);
            if normalized.is_empty()
                || follow_up.chars().count() > 128
                || follow_ups
                    .entry(normalized.to_owned())
                    .or_default()
                    .insert(subject.clone(), entry.answer.clone())
                    .is_some()
            {
                return Err(invalid);
            }
        }
        faq.insert(
            question.to_owned(),
            Answer {
                text: entry.answer,
                subject: entry.subject,
                uses_context: false,
            },
        );
    }
    Ok(ConfirmedFaq {
        revision: Some(document.revision),
        entries: faq,
        follow_ups,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_voice_requires_complete_audio_and_resets_on_exit() {
        use nai_contracts::studio_audition::{Event, Kind};
        let faq = decode(br#"{"version":1,"revision":1,"entries":[
            {"question":"size","answer":"small","confirmed":true,"subject":"A"},
            {"question":"clean A","answer":"hand wash","confirmed":true,"subject":"A","follow_up":"clean it"}
        ]}"#).unwrap();
        let mut trial = super::super::v561_trial::Trial::default();
        trial.enter().unwrap();
        let now = Instant::now();
        let seed = |trial: &mut super::super::v561_trial::Trial| {
            let answer = faq.answer("size", "a", &trial.voice_memory).unwrap();
            trial.voice_memory.queued(0, "a", answer, now);
        };
        seed(&mut trial);
        let mut receipt = Event {
            request_sequence: 1,
            kind: Kind::Cancelled as i32,
            ..Default::default()
        };
        trial.observe_audio(&receipt, now);
        receipt.kind = Kind::Completed as i32;
        receipt.code = "COMPLETED".into();
        receipt.samples = Some(10);
        receipt.played_samples = Some(10);
        trial.observe_audio(&receipt, now);
        assert!(faq.answer("clean it", "a", &trial.voice_memory).is_err());
        seed(&mut trial);
        receipt.played_samples = Some(9);
        trial.observe_audio(&receipt, now);
        assert!(faq.answer("clean it", "a", &trial.voice_memory).is_err());
        receipt.played_samples = Some(10);
        trial.observe_audio(&receipt, now);
        assert_eq!(
            faq.answer("clean it", "a", &trial.voice_memory)
                .unwrap()
                .text,
            "hand wash"
        );
        assert!(faq.answer("clean it", "b", &trial.voice_memory).is_err());
        trial.leave();
        trial.enter().unwrap();
        assert!(faq.answer("clean it", "a", &trial.voice_memory).is_err());
    }

    #[test]
    fn only_unambiguous_confirmed_questions_are_loaded() {
        let mut doc = serde_json::json!({
            "version": 1, "revision": 2,
            "entries": [{"question": "容量？", "answer": "五百毫升。", "confirmed": true}]
        });
        let decode_doc = |doc: &serde_json::Value| decode(&serde_json::to_vec(doc).unwrap());
        let faq = decode_doc(&doc).unwrap();
        assert_eq!(faq.revision, Some(2));
        assert_eq!(faq.entries[key(" 容量? ")].text, "五百毫升。");
        assert!(!faq.entries.contains_key(key("可以机洗吗？")));
        doc["entries"][0]["confirmed"] = false.into();
        assert!(decode_doc(&doc).is_err());
        doc["entries"][0]["confirmed"] = true.into();
        doc["entries"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "question": "容量", "answer": "一升。", "confirmed": true
            }));
        assert!(decode_doc(&doc).is_err());
    }

    #[test]
    fn follow_up_requires_the_same_participant_and_the_matching_playback_receipt() {
        let faq = decode(
            r#"{"version":1,"revision":1,"entries":[
                {"question":"A 款规格","answer":"五百毫升。","confirmed":true,"subject":"A"},
                {"question":"A 款清洁方式","answer":"请手洗。","confirmed":true,"subject":"A","follow_up":"它可以机洗吗？"}
            ]}"#
                .as_bytes(),
        )
        .unwrap();
        let now = Instant::now();
        let mut memory = Memory::default();
        let preview = faq.preview("A 款规格", "观众甲", &memory);
        assert_eq!(
            (preview.outcome, preview.rule, preview.revision),
            ("answer", "exact_faq", Some(1))
        );
        assert_eq!(
            faq.preview("它可以机洗吗?", "观众甲", &memory).outcome,
            "clarify"
        );
        assert_eq!(
            faq.preview("未知问题", "观众甲", &memory).outcome,
            "handoff"
        );
        let initial = faq.answer("A 款规格", "观众甲", &memory).unwrap();
        memory.queued(8, "观众甲", initial, now);
        let clarify = |person, memory: &Memory| {
            assert!(matches!(
                faq.answer("它可以机洗吗?", person, memory),
                Err("FAQ_CLARIFY")
            ));
        };
        let mut receipt = Event {
            request_sequence: 8,
            kind: Kind::Starting as i32,
            busy: true,
            code: "REPLY_ANSWER_PLAYED".into(),
            epoch: 2,
            samples: Some(24000),
            played_samples: Some(24000),
            ..Default::default()
        };
        memory.observe(&receipt, now);
        clarify("观众甲", &memory);
        receipt.request_sequence = 9;
        receipt.played_samples = Some(23999);
        memory.observe(&receipt, now);
        clarify("观众甲", &memory);
        receipt.played_samples = receipt.samples;
        let mut preview_memory = memory.clone();
        preview_memory.observe(&receipt, now);
        assert_eq!(
            faq.preview("它可以机洗吗?", "观众甲", &preview_memory).rule,
            "same_participant_topic"
        );
        clarify("观众甲", &memory);
        memory.observe(&receipt, now);
        assert_eq!(
            faq.answer("它可以机洗吗?", "观众甲", &memory).unwrap().text,
            "请手洗。"
        );
        clarify("观众乙", &memory);
        let mut new_play = Event {
            code: "PLAYING_PREPARED".into(),
            ..Default::default()
        };
        memory.observe(&new_play, now);
        clarify("观众甲", &memory);
        memory.queued(
            9,
            "观众甲",
            faq.answer("A 款规格", "观众甲", &memory).unwrap(),
            now,
        );
        receipt.request_sequence = 10;
        memory.observe(&receipt, now);
        new_play.code.clear();
        memory.observe(&new_play, now + Duration::from_secs(120));
        clarify("观众甲", &memory);
    }
}
