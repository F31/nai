//! V6.1 I03 七域记忆：域隔离、身份与可用范围、跨场续讲、纠错遗忘与预取失效。
//!
//! 纯 Rust 状态机；只依赖 `MemoryStore`（CAS 保存与显式回滚）与传入时钟。
//! 已播出事实独立只追加，纠错、遗忘与过期均不改写既有播出历史。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(crate) type Result<T> = std::result::Result<T, &'static str>;

pub(crate) const SCHEMA_VERSION: u32 = 1;
const MAX_LOGICAL_KEY_CHARS: usize = 200;
const MAX_CONTENT_CHARS: usize = 4000;
const MAX_TEMP_CONTEXTS: usize = 64;
const MAX_HISTORY: usize = 256;
const MAX_PLAYED_FACTS: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum MemoryDomain {
    Work,
    Session,
    Audience,
    Program,
    Story,
    Operations,
    Persona,
}

impl MemoryDomain {
    pub(crate) const ALL: [Self; 7] = [
        Self::Work,
        Self::Session,
        Self::Audience,
        Self::Program,
        Self::Story,
        Self::Operations,
        Self::Persona,
    ];

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Session => "session",
            Self::Audience => "audience",
            Self::Program => "program",
            Self::Story => "story",
            Self::Operations => "operations",
            Self::Persona => "persona",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum MemoryScope {
    Decision,
    Summary,
    Prefetch,
    Playback,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct MemorySubject {
    pub(crate) platform: String,
    pub(crate) room: String,
    pub(crate) uid: String,
}

impl MemorySubject {
    fn validate(&self) -> Result<()> {
        for field in [&self.platform, &self.room, &self.uid] {
            if field.chars().any(|c| c == '\0' || c == '|' || c == '\n') {
                return Err("MEMORY_IDENTITY_INVALID");
            }
        }
        if self.platform.is_empty() || self.platform.chars().count() > 80 {
            return Err("MEMORY_IDENTITY_INVALID");
        }
        if self.room.is_empty() || self.room.chars().count() > 120 {
            return Err("MEMORY_IDENTITY_INVALID");
        }
        if self.uid.chars().count() > 120 {
            return Err("MEMORY_IDENTITY_INVALID");
        }
        Ok(())
    }

    pub(crate) fn key(&self) -> String {
        format!("{}|{}|{}", self.platform, self.room, self.uid)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct MemoryWrite {
    pub(crate) domain: MemoryDomain,
    pub(crate) subject: MemorySubject,
    pub(crate) logical_key: String,
    pub(crate) source: String,
    pub(crate) usable_scope: MemoryScope,
    pub(crate) content: String,
    pub(crate) expires_at_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct MemoryEntry {
    pub(crate) key: String,
    pub(crate) domain: MemoryDomain,
    pub(crate) subject: MemorySubject,
    pub(crate) logical_key: String,
    pub(crate) source: String,
    pub(crate) version: u64,
    pub(crate) expires_at_ms: Option<u64>,
    pub(crate) usable_scope: MemoryScope,
    pub(crate) content: String,
}

impl MemoryEntry {
    fn expired(&self, now_ms: u64) -> bool {
        self.expires_at_ms
            .is_some_and(|deadline| now_ms >= deadline)
    }
}

/// 只追加的已播出事实；与记忆条目分离，纠错/遗忘/过期绝不改写。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlayedFact {
    pub(crate) program_id: String,
    pub(crate) branch_id: String,
    pub(crate) domain: MemoryDomain,
    pub(crate) subject: MemorySubject,
    pub(crate) source: String,
    pub(crate) version: u64,
    pub(crate) content: String,
    pub(crate) at_ms: u64,
}

/// 无 UID 事件的有界临时上下文，仅属于 Session 域。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TempContext {
    pub(crate) platform: String,
    pub(crate) room: String,
    pub(crate) source: String,
    pub(crate) content: String,
    pub(crate) expires_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ResumeCursor {
    pub(crate) program_id: String,
    pub(crate) branch_id: String,
    pub(crate) version: u64,
    pub(crate) sample_offset: u64,
    pub(crate) sentence_index: usize,
    pub(crate) source: String,
    pub(crate) at_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Snapshot {
    pub(crate) entries: BTreeMap<String, MemoryEntry>,
    pub(crate) history: Vec<MemoryEntry>,
    pub(crate) tombstones: BTreeMap<String, u64>,
    pub(crate) played_facts: Vec<PlayedFact>,
    pub(crate) temp_contexts: Vec<TempContext>,
    pub(crate) resume: Option<ResumeCursor>,
    pub(crate) prefetch_epoch: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Persisted {
    schema_version: u32,
    snapshot: Snapshot,
    /// 上一次已提交快照，供真实宿主跨命令/跨进程回滚；旧状态缺省为 None。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    previous: Option<Box<Snapshot>>,
}

#[derive(Clone, Debug, Default)]
struct State {
    snapshot: Snapshot,
    previous: Option<Box<Snapshot>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct View {
    pub(crate) schema_version: u32,
    pub(crate) domains: Vec<&'static str>,
    pub(crate) entries: Vec<MemoryEntry>,
    pub(crate) tombstone_count: usize,
    pub(crate) temp_context_count: usize,
    pub(crate) played_fact_count: usize,
    pub(crate) history_len: usize,
    pub(crate) resume: Option<ResumeCursor>,
    pub(crate) prefetch_epoch: u64,
}

pub(crate) trait MemoryStore {
    fn load(&self) -> Result<Option<serde_json::Value>>;
    fn save_if_revision(
        &mut self,
        expected: Option<&serde_json::Value>,
        value: &serde_json::Value,
    ) -> Result<serde_json::Value>;
}

#[cfg(test)]
#[derive(Default)]
pub(crate) struct MemoryMemoryStore {
    value: Option<serde_json::Value>,
}

#[cfg(test)]
impl MemoryStore for MemoryMemoryStore {
    fn load(&self) -> Result<Option<serde_json::Value>> {
        Ok(self.value.clone())
    }

    fn save_if_revision(
        &mut self,
        expected: Option<&serde_json::Value>,
        value: &serde_json::Value,
    ) -> Result<serde_json::Value> {
        if self.value.as_ref() != expected {
            return Err("MEMORY_CONFLICT");
        }
        self.value = Some(value.clone());
        Ok(value.clone())
    }
}

pub(crate) struct SevenDomainMemory<S: MemoryStore> {
    store: S,
    expected: Option<serde_json::Value>,
    state: State,
}

impl<S: MemoryStore> SevenDomainMemory<S> {
    pub(crate) fn open(store: S) -> Result<Self> {
        let expected = store.load()?;
        let state = match &expected {
            None => State::default(),
            Some(value) => {
                let persisted: Persisted = serde_json::from_value(value.clone())
                    .map_err(|_| "MEMORY_STATE_INCOMPATIBLE")?;
                if persisted.schema_version != SCHEMA_VERSION {
                    return Err("MEMORY_STATE_INCOMPATIBLE");
                }
                State {
                    snapshot: persisted.snapshot,
                    previous: persisted.previous,
                }
            }
        };
        Ok(Self {
            store,
            expected,
            state,
        })
    }

    fn commit(&mut self) -> Result<()> {
        // 回滚目标为提交前的已持久化快照；旧版状态无 previous 时首轮回滚仍报 MEMORY_NO_PREVIOUS。
        let previous = match &self.expected {
            Some(value) => serde_json::from_value::<Persisted>(value.clone())
                .ok()
                .map(|persisted| Box::new(persisted.snapshot)),
            None => None,
        };
        let snapshot = self.state.snapshot.clone();
        let persisted = Persisted {
            schema_version: SCHEMA_VERSION,
            snapshot,
            previous,
        };
        let value = serde_json::to_value(&persisted).map_err(|_| "MEMORY_IO")?;
        let saved = self
            .store
            .save_if_revision(self.expected.as_ref(), &value)?;
        self.state.previous = persisted.previous;
        self.state.snapshot = persisted.snapshot;
        self.expected = Some(saved);
        Ok(())
    }

    pub(crate) fn rollback(&mut self) -> Result<View> {
        let previous = self.state.previous.clone().ok_or("MEMORY_NO_PREVIOUS")?;
        let mut restored = (*previous).clone();
        // 已播事实只追加：回滚不删除提交后新产生的播出事实。
        for fact in &self.state.snapshot.played_facts {
            if !restored.played_facts.contains(fact) {
                restored.played_facts.push(fact.clone());
            }
        }
        restored.played_facts.truncate(MAX_PLAYED_FACTS);
        self.state.snapshot = restored;
        self.commit()?;
        Ok(self.view())
    }

    fn entry_key(
        domain: MemoryDomain,
        subject: &MemorySubject,
        logical_key: &str,
    ) -> Result<String> {
        subject.validate()?;
        if domain == MemoryDomain::Audience && subject.uid.is_empty() {
            return Err("MEMORY_IDENTITY_REQUIRED");
        }
        let key_chars = logical_key.chars().count();
        if key_chars == 0 || key_chars > MAX_LOGICAL_KEY_CHARS {
            return Err("MEMORY_KEY_INVALID");
        }
        if logical_key
            .chars()
            .any(|c| c == '\0' || c == '|' || c == '\n')
        {
            return Err("MEMORY_KEY_INVALID");
        }
        Ok(format!(
            "{}|{}|{}",
            domain.as_str(),
            subject.key(),
            logical_key
        ))
    }

    fn validate_write(
        domain: MemoryDomain,
        subject: &MemorySubject,
        logical_key: &str,
        source: &str,
        content: &str,
    ) -> Result<String> {
        let key = Self::entry_key(domain, subject, logical_key)?;
        if source.trim().is_empty() || source.chars().count() > 200 {
            return Err("MEMORY_SOURCE_INVALID");
        }
        let content_chars = content.chars().count();
        if content_chars == 0 || content_chars > MAX_CONTENT_CHARS {
            return Err("MEMORY_CONTENT_INVALID");
        }
        Ok(key)
    }

    /// 写入或按新版本纠错；预取代次递增使旧预取失效。
    fn write_entry(
        &mut self,
        input: MemoryWrite,
        now_ms: u64,
        require_existing: bool,
    ) -> Result<View> {
        let key = Self::validate_write(
            input.domain,
            &input.subject,
            &input.logical_key,
            &input.source,
            &input.content,
        )?;
        if input
            .expires_at_ms
            .is_some_and(|deadline| deadline <= now_ms)
        {
            return Err("MEMORY_EXPIRED");
        }
        let version = match self.state.snapshot.entries.get(&key) {
            Some(existing) => {
                self.state.snapshot.history.push(existing.clone());
                self.state.snapshot.history.truncate(MAX_HISTORY);
                existing.version.saturating_add(1)
            }
            None => {
                if require_existing {
                    return Err("MEMORY_NOT_FOUND");
                }
                1
            }
        };
        self.state.snapshot.entries.insert(
            key.clone(),
            MemoryEntry {
                key: key.clone(),
                domain: input.domain,
                subject: input.subject,
                logical_key: input.logical_key,
                source: input.source,
                version,
                expires_at_ms: input.expires_at_ms,
                usable_scope: input.usable_scope,
                content: input.content,
            },
        );
        self.state.snapshot.tombstones.remove(&key);
        self.state.snapshot.prefetch_epoch = self.state.snapshot.prefetch_epoch.saturating_add(1);
        self.commit()?;
        Ok(self.view())
    }

    pub(crate) fn remember(&mut self, input: MemoryWrite, now_ms: u64) -> Result<View> {
        self.write_entry(input, now_ms, false)
    }

    pub(crate) fn correct(&mut self, input: MemoryWrite, now_ms: u64) -> Result<View> {
        self.write_entry(input, now_ms, true)
    }

    /// 缺 UID 事件只进入 Session 域有界临时上下文，不进入观众域长期记忆。
    pub(crate) fn temporary_context(
        &mut self,
        platform: &str,
        room: &str,
        source: &str,
        content: &str,
        ttl_ms: u64,
        now_ms: u64,
    ) -> Result<View> {
        let subject = MemorySubject {
            platform: platform.to_owned(),
            room: room.to_owned(),
            uid: String::new(),
        };
        subject.validate()?;
        if ttl_ms == 0 || ttl_ms > 600_000 {
            return Err("MEMORY_TTL_INVALID");
        }
        if source.trim().is_empty() || content.trim().is_empty() {
            return Err("MEMORY_CONTENT_INVALID");
        }
        if content.chars().count() > MAX_CONTENT_CHARS {
            return Err("MEMORY_CONTENT_INVALID");
        }
        let expires_at_ms = now_ms.saturating_add(ttl_ms);
        self.state.snapshot.temp_contexts.retain(|ctx| {
            ctx.expires_at_ms > now_ms
                && !(ctx.platform == platform && ctx.room == room && ctx.source == source)
        });
        self.state.snapshot.temp_contexts.push(TempContext {
            platform: platform.to_owned(),
            room: room.to_owned(),
            source: source.to_owned(),
            content: content.to_owned(),
            expires_at_ms,
        });
        self.state
            .snapshot
            .temp_contexts
            .truncate(MAX_TEMP_CONTEXTS);
        self.state.snapshot.prefetch_epoch = self.state.snapshot.prefetch_epoch.saturating_add(1);
        self.commit()?;
        Ok(self.view())
    }

    pub(crate) fn forget(
        &mut self,
        domain: MemoryDomain,
        subject: &MemorySubject,
        logical_key: &str,
        now_ms: u64,
    ) -> Result<View> {
        let key = Self::entry_key(domain, subject, logical_key)?;
        if self.state.snapshot.entries.remove(&key).is_none() {
            return Err("MEMORY_NOT_FOUND");
        }
        self.state.snapshot.tombstones.insert(key, now_ms);
        self.state.snapshot.prefetch_epoch = self.state.snapshot.prefetch_epoch.saturating_add(1);
        self.commit()?;
        Ok(self.view())
    }

    /// 按期限清理失效条目与临时上下文；不改变续讲游标与已播事实。
    pub(crate) fn purge_expired(&mut self, now_ms: u64) -> Result<View> {
        let expired: Vec<String> = self
            .state
            .snapshot
            .entries
            .iter()
            .filter(|(_, entry)| entry.expired(now_ms))
            .map(|(key, _)| key.clone())
            .collect();
        for key in &expired {
            self.state.snapshot.entries.remove(key);
            self.state.snapshot.tombstones.insert(key.clone(), now_ms);
        }
        let before = self.state.snapshot.temp_contexts.len();
        self.state
            .snapshot
            .temp_contexts
            .retain(|ctx| ctx.expires_at_ms > now_ms);
        if expired.is_empty() && before == self.state.snapshot.temp_contexts.len() {
            return Ok(self.view());
        }
        self.state.snapshot.prefetch_epoch = self.state.snapshot.prefetch_epoch.saturating_add(1);
        self.commit()?;
        Ok(self.view())
    }

    /// 已播出事实只追加；任何纠错、遗忘或过期都不改写它。
    pub(crate) fn record_played_fact(&mut self, mut fact: PlayedFact, now_ms: u64) -> Result<View> {
        if fact.program_id.trim().is_empty() || fact.branch_id.trim().is_empty() {
            return Err("MEMORY_IDENTITY_INVALID");
        }
        fact.subject.validate()?;
        if fact.source.trim().is_empty() || fact.content.trim().is_empty() {
            return Err("MEMORY_CONTENT_INVALID");
        }
        fact.at_ms = now_ms;
        if !self.state.snapshot.played_facts.contains(&fact) {
            self.state.snapshot.played_facts.push(fact);
            self.state.snapshot.played_facts.truncate(MAX_PLAYED_FACTS);
            self.commit()?;
        }
        Ok(self.view())
    }

    /// 只有设备 `Complete` 确认才推进续讲游标；Partial/Unknown 一律拒绝。
    pub(crate) fn commit_resume(
        &mut self,
        mut cursor: ResumeCursor,
        playback_state: &str,
        now_ms: u64,
    ) -> Result<View> {
        if playback_state != "Complete" {
            return Err("MEMORY_INCOMPLETE_PLAYBACK");
        }
        if cursor.program_id.trim().is_empty()
            || cursor.branch_id.trim().is_empty()
            || cursor.source.trim().is_empty()
        {
            return Err("MEMORY_IDENTITY_INVALID");
        }
        cursor.at_ms = now_ms;
        self.state.snapshot.resume = Some(cursor);
        self.commit()?;
        Ok(self.view())
    }

    /// 按域、三元组身份与可用范围检索；过期、墓碑与身份不匹配的条目不可见。
    pub(crate) fn query(
        &self,
        domain: MemoryDomain,
        subject: &MemorySubject,
        usable_scope: MemoryScope,
        now_ms: u64,
    ) -> Vec<&MemoryEntry> {
        subject.validate().ok().map_or_else(Vec::new, |_| {
            self.state
                .snapshot
                .entries
                .values()
                .filter(|entry| {
                    entry.domain == domain
                        && entry.usable_scope == usable_scope
                        && entry.subject == *subject
                        && !entry.expired(now_ms)
                        && !self.state.snapshot.tombstones.contains_key(&entry.key)
                })
                .collect()
        })
    }

    /// 跨场摘要视图：仅返回指定范围、未过期的节目/剧情/人设记忆与续讲游标。
    pub(crate) fn summary(&self, usable_scope: MemoryScope, now_ms: u64) -> Vec<&MemoryEntry> {
        self.state
            .snapshot
            .entries
            .values()
            .filter(|entry| {
                matches!(
                    entry.domain,
                    MemoryDomain::Program | MemoryDomain::Story | MemoryDomain::Persona
                ) && entry.usable_scope == usable_scope
                    && !entry.expired(now_ms)
                    && !self.state.snapshot.tombstones.contains_key(&entry.key)
            })
            .collect()
    }

    pub(crate) fn prefetch_valid(&self, epoch: u64) -> bool {
        epoch == self.state.snapshot.prefetch_epoch
    }

    pub(crate) fn view(&self) -> View {
        View {
            schema_version: SCHEMA_VERSION,
            domains: MemoryDomain::ALL.iter().map(|d| d.as_str()).collect(),
            entries: self.state.snapshot.entries.values().cloned().collect(),
            tombstone_count: self.state.snapshot.tombstones.len(),
            temp_context_count: self.state.snapshot.temp_contexts.len(),
            played_fact_count: self.state.snapshot.played_facts.len(),
            history_len: self.state.snapshot.history.len(),
            resume: self.state.snapshot.resume.clone(),
            prefetch_epoch: self.state.snapshot.prefetch_epoch,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subject(uid: &str) -> MemorySubject {
        MemorySubject {
            platform: "douyin".to_owned(),
            room: "room-1".to_owned(),
            uid: uid.to_owned(),
        }
    }

    fn write(
        domain: MemoryDomain,
        subject: MemorySubject,
        key: &str,
        source: &str,
        scope: MemoryScope,
        content: &str,
        expires_at_ms: Option<u64>,
    ) -> MemoryWrite {
        MemoryWrite {
            domain,
            subject,
            logical_key: key.to_owned(),
            source: source.to_owned(),
            usable_scope: scope,
            content: content.to_owned(),
            expires_at_ms,
        }
    }

    fn fact(subject: MemorySubject, version: u64, content: &str) -> PlayedFact {
        PlayedFact {
            program_id: "program-1".to_owned(),
            branch_id: "b-1".to_owned(),
            domain: MemoryDomain::Story,
            subject,
            source: "device:complete".to_owned(),
            version,
            content: content.to_owned(),
            at_ms: 0,
        }
    }

    fn cursor(version: u64, sample_offset: u64) -> ResumeCursor {
        ResumeCursor {
            program_id: "program-1".to_owned(),
            branch_id: "b-1".to_owned(),
            version,
            sample_offset,
            sentence_index: 2,
            source: "device".to_owned(),
            at_ms: 0,
        }
    }

    fn memory() -> SevenDomainMemory<MemoryMemoryStore> {
        SevenDomainMemory::open(MemoryMemoryStore::default()).unwrap()
    }

    #[test]
    fn seven_domains_and_identities_are_isolated_and_nicknames_never_merge() {
        let mut mem = memory();
        let u1 = subject("uid-1");
        let u2 = subject("uid-2");
        let other_room = MemorySubject {
            room: "room-2".to_owned(),
            ..u1.clone()
        };
        mem.remember(
            write(
                MemoryDomain::Audience,
                u1.clone(),
                "nickname",
                "danmaku:v1:1",
                MemoryScope::Decision,
                "小星",
                None,
            ),
            100,
        )
        .unwrap();
        mem.remember(
            write(
                MemoryDomain::Audience,
                u2.clone(),
                "nickname",
                "danmaku:v1:2",
                MemoryScope::Decision,
                "小星",
                None,
            ),
            101,
        )
        .unwrap();
        mem.remember(
            write(
                MemoryDomain::Audience,
                other_room.clone(),
                "nickname",
                "danmaku:v1:3",
                MemoryScope::Decision,
                "小星",
                None,
            ),
            102,
        )
        .unwrap();
        assert_eq!(mem.view().entries.len(), 3);
        assert_eq!(
            mem.query(MemoryDomain::Audience, &u1, MemoryScope::Decision, 200)
                .len(),
            1
        );
        assert_eq!(
            mem.query(MemoryDomain::Audience, &u2, MemoryScope::Decision, 200)
                .len(),
            1
        );
        assert_eq!(
            mem.query(
                MemoryDomain::Audience,
                &other_room,
                MemoryScope::Decision,
                200
            )
            .len(),
            1
        );
        assert_eq!(
            mem.remember(
                write(
                    MemoryDomain::Audience,
                    subject(""),
                    "nickname",
                    "danmaku:v1:4",
                    MemoryScope::Decision,
                    "匿名",
                    None
                ),
                103
            ),
            Err("MEMORY_IDENTITY_REQUIRED")
        );
    }

    #[test]
    fn anonymous_event_only_writes_bounded_session_temp_context() {
        let mut mem = memory();
        mem.temporary_context("douyin", "room-1", "danmaku:v1:1", "无 UID 弹幕", 1000, 100)
            .unwrap();
        assert_eq!(mem.view().temp_context_count, 1);
        assert_eq!(mem.view().entries.len(), 0);
        mem.purge_expired(1100).unwrap();
        assert_eq!(mem.view().temp_context_count, 0);
    }

    #[test]
    fn correction_and_forget_invalidate_prefetch_but_never_rewrite_played_fact() {
        let mut mem = memory();
        let u1 = subject("uid-1");
        mem.remember(
            write(
                MemoryDomain::Persona,
                u1.clone(),
                "tone",
                "operator:ui",
                MemoryScope::Prefetch,
                "温和",
                None,
            ),
            100,
        )
        .unwrap();
        let epoch = mem.view().prefetch_epoch;
        assert!(mem.prefetch_valid(epoch));
        mem.record_played_fact(fact(u1.clone(), 1, "已播首句"), 110)
            .unwrap();
        mem.correct(
            write(
                MemoryDomain::Persona,
                u1.clone(),
                "tone",
                "operator:ui",
                MemoryScope::Prefetch,
                "沉稳",
                None,
            ),
            120,
        )
        .unwrap();
        assert!(!mem.prefetch_valid(epoch));
        let found = mem.query(MemoryDomain::Persona, &u1, MemoryScope::Prefetch, 130);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].version, 2);
        assert_eq!(found[0].content, "沉稳");
        assert_eq!(mem.view().history_len, 1);
        assert_eq!(mem.view().played_fact_count, 1);
        mem.forget(MemoryDomain::Persona, &u1, "tone", 140).unwrap();
        assert!(
            mem.query(MemoryDomain::Persona, &u1, MemoryScope::Prefetch, 150)
                .is_empty()
        );
        assert_eq!(mem.view().played_fact_count, 1);
    }

    #[test]
    fn expired_entries_disappear_from_query_summary_and_prefetch() {
        let mut mem = memory();
        let u1 = subject("uid-1");
        mem.remember(
            write(
                MemoryDomain::Story,
                u1.clone(),
                "clue",
                "story:complete",
                MemoryScope::Summary,
                "旧线索",
                Some(150),
            ),
            100,
        )
        .unwrap();
        assert_eq!(mem.summary(MemoryScope::Summary, 120).len(), 1);
        assert!(mem.summary(MemoryScope::Summary, 150).is_empty());
        assert!(
            mem.query(MemoryDomain::Story, &u1, MemoryScope::Summary, 150)
                .is_empty()
        );
        let epoch_before = mem.view().prefetch_epoch;
        mem.purge_expired(150).unwrap();
        assert!(mem.view().prefetch_epoch > epoch_before);
        assert_eq!(mem.view().tombstone_count, 1);
    }

    #[test]
    fn resume_requires_device_complete_and_matches_program_and_branch() {
        let mut mem = memory();
        assert_eq!(
            mem.commit_resume(cursor(1, 9600), "Partial", 100),
            Err("MEMORY_INCOMPLETE_PLAYBACK")
        );
        assert_eq!(
            mem.commit_resume(cursor(1, 9600), "Unknown", 100),
            Err("MEMORY_INCOMPLETE_PLAYBACK")
        );
        assert_eq!(mem.view().resume, None);
        mem.commit_resume(cursor(1, 9600), "Complete", 110).unwrap();
        let cursor = mem.view().resume.unwrap();
        assert_eq!(cursor.program_id, "program-1");
        assert_eq!(cursor.branch_id, "b-1");
        assert_eq!(cursor.sample_offset, 9600);
        assert_eq!(cursor.sentence_index, 2);
    }

    #[test]
    fn scope_filter_and_rollback_preserve_new_played_facts() {
        let mut mem = memory();
        let u1 = subject("uid-1");
        mem.remember(
            write(
                MemoryDomain::Operations,
                u1.clone(),
                "budget",
                "operator:ui",
                MemoryScope::Decision,
                "预算上限",
                None,
            ),
            100,
        )
        .unwrap();
        assert!(
            mem.query(MemoryDomain::Operations, &u1, MemoryScope::Prefetch, 110)
                .is_empty()
        );
        mem.record_played_fact(fact(u1.clone(), 2, "落盘后事实"), 120)
            .unwrap();
        mem.rollback().unwrap();
        assert_eq!(mem.view().entries.len(), 1);
        assert_eq!(mem.view().played_fact_count, 1);
    }

    #[test]
    fn persisted_rollback_restores_previous_commit_and_keeps_facts_across_reopen() {
        let mut mem = memory();
        let u1 = subject("uid-1");
        let write_entry = |mem: &mut SevenDomainMemory<MemoryMemoryStore>, key: &str, content: &str| {
            mem.remember(
                write(
                    MemoryDomain::Program,
                    u1.clone(),
                    key,
                    "operator:rollback-drill",
                    MemoryScope::Summary,
                    content,
                    None,
                ),
                100,
            )
            .unwrap();
        };
        write_entry(&mut mem, "base", "基线条目");
        write_entry(&mut mem, "added", "追加条目");
        mem.record_played_fact(fact(u1.clone(), 2, "回滚前事实"), 110)
            .unwrap();
        write_entry(&mut mem, "scratch", "回滚撤销条目");
        assert_eq!(mem.view().entries.len(), 3);
        assert_eq!(mem.view().played_fact_count, 1);
        let epoch_before_scratch = mem.view().prefetch_epoch.saturating_sub(1);
        let rolled = mem.rollback().unwrap();
        assert_eq!(rolled.entries.len(), 2);
        assert_eq!(rolled.played_fact_count, 1);
        assert_eq!(rolled.prefetch_epoch, epoch_before_scratch);
        assert!(!rolled.entries.iter().any(|entry| entry.logical_key == "scratch"));
        assert!(rolled.entries.iter().any(|entry| entry.logical_key == "base"));
        assert!(rolled.entries.iter().any(|entry| entry.logical_key == "added"));

        // 重新打开（等价于真实宿主每次命令/重启后的新实例）后仍可回滚并保留新事实。
        let persisted = mem.store.value.clone();
        let mut reopened =
            SevenDomainMemory::open(MemoryMemoryStore { value: persisted }).unwrap();
        reopened
            .record_played_fact(fact(u1.clone(), 3, "重开后事实"), 120)
            .unwrap();
        let rolled_again = reopened.rollback().unwrap();
        assert_eq!(rolled_again.entries.len(), 2);
        assert_eq!(rolled_again.played_fact_count, 2);
        assert!(!rolled_again.entries.iter().any(|entry| entry.logical_key == "scratch"));
    }

    #[test]
    fn unknown_schema_version_and_cas_conflict_are_rejected() {
        let store = MemoryMemoryStore {
            value: Some(serde_json::json!({ "schema_version": 99, "snapshot": {} })),
        };
        assert_eq!(
            SevenDomainMemory::open(store).err(),
            Some("MEMORY_STATE_INCOMPATIBLE")
        );
        let mut mem = memory();
        mem.remember(
            write(
                MemoryDomain::Work,
                subject("uid-1"),
                "task",
                "operator:ui",
                MemoryScope::Decision,
                "待办",
                None,
            ),
            100,
        )
        .unwrap();
        let stale = mem.expected.clone();
        mem.remember(
            write(
                MemoryDomain::Work,
                subject("uid-1"),
                "task2",
                "operator:ui",
                MemoryScope::Decision,
                "新待办",
                None,
            ),
            101,
        )
        .unwrap();
        mem.expected = stale;
        assert_eq!(
            mem.remember(
                write(
                    MemoryDomain::Work,
                    subject("uid-1"),
                    "task3",
                    "operator:ui",
                    MemoryScope::Decision,
                    "冲突待办",
                    None
                ),
                102
            ),
            Err("MEMORY_CONFLICT")
        );
    }
}
