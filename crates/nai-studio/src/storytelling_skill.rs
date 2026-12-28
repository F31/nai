//! P4 C02 原创故事与点题投票（纯逻辑，不依赖 Tauri、模型或设备）。
//!
//! 依赖倒置：核心状态机只依赖 `StoryGenerator` 与 `StoryStore` 两个端口；
//! 宿主绑定真实 LLM 与本地 CAS 设置，测试用内存实现与虚拟时钟。
//! 故事文本仅在本模块与播放输出中流转，类型上不持有 FAQ/确认事实/记忆写入端口。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA_VERSION: u32 = 1;

const DEFAULT_PARAGRAPH_MIN_SECS: u32 = 20;
const DEFAULT_PARAGRAPH_MAX_SECS: u32 = 40;
const DEFAULT_SENTENCE_MIN_SECS: u32 = 3;
const DEFAULT_SENTENCE_MAX_SECS: u32 = 8;
const DEFAULT_CHARS_PER_SECOND: u32 = 16;
const MAX_OUTLINE_ITEMS: usize = 32;
const MAX_PARAGRAPHS: usize = 64;
const MAX_SENTENCES: usize = 16;
const MAX_BRANCHES: usize = 8;
const MAX_VOTES: usize = 512;
const MAX_HISTORY: usize = 2048;
const MAX_SAVED_BYTES: usize = 180_000;

type Result<T> = std::result::Result<T, &'static str>;

/// 生成端口：只产出候选文本，不接触存储、许可或设备。
pub trait StoryGenerator {
    fn outline(&mut self, topic: &str, version: u64) -> Result<Vec<String>>;
    fn paragraph(
        &mut self,
        topic: &str,
        item: &str,
        index: usize,
        version: u64,
    ) -> Result<Vec<String>>;
}

/// 存储端口：CAS 写入与显式回滚。
pub trait StoryStore {
    fn load(&self) -> Result<Option<serde_json::Value>>;
    fn save_if_revision(
        &mut self,
        expected: Option<&serde_json::Value>,
        value: &serde_json::Value,
    ) -> Result<serde_json::Value>;
}

#[cfg(any(test, feature = "test-support"))]
#[derive(Default)]
pub struct MemoryStoryStore {
    #[cfg_attr(not(test), allow(dead_code))]
    value: Option<serde_json::Value>,
}

#[cfg(any(test, feature = "test-support"))]
impl StoryStore for MemoryStoryStore {
    fn load(&self) -> Result<Option<serde_json::Value>> {
        Ok(self.value.clone())
    }

    fn save_if_revision(
        &mut self,
        expected: Option<&serde_json::Value>,
        value: &serde_json::Value,
    ) -> Result<serde_json::Value> {
        if self.value.as_ref() != expected {
            return Err("STORY_CONFLICT");
        }
        self.value = Some(value.clone());
        Ok(value.clone())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub paragraph_min_secs: u32,
    pub paragraph_max_secs: u32,
    pub sentence_min_secs: u32,
    pub sentence_max_secs: u32,
    pub chars_per_second: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            paragraph_min_secs: DEFAULT_PARAGRAPH_MIN_SECS,
            paragraph_max_secs: DEFAULT_PARAGRAPH_MAX_SECS,
            sentence_min_secs: DEFAULT_SENTENCE_MIN_SECS,
            sentence_max_secs: DEFAULT_SENTENCE_MAX_SECS,
            chars_per_second: DEFAULT_CHARS_PER_SECOND,
        }
    }
}

impl Config {
    pub fn normalize(&self) -> Result<()> {
        if self.chars_per_second == 0
            || self.paragraph_min_secs == 0
            || self.paragraph_min_secs > self.paragraph_max_secs
            || self.sentence_min_secs == 0
            || self.sentence_min_secs > self.sentence_max_secs
            || self.sentence_max_secs > self.paragraph_max_secs
            || self.paragraph_max_secs > 120
        {
            return Err("STORY_CONFIG_INVALID");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paragraph {
    pub index: usize,
    pub sentences: Vec<String>,
    pub duration_secs: u32,
    pub approved_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayRecord {
    pub branch_id: String,
    pub version: u64,
    pub paragraph_index: usize,
    pub sentence_index: usize,
    pub played_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Branch {
    pub id: String,
    pub version: u64,
    pub origin: String,
    pub outline: Vec<String>,
    pub paragraphs: Vec<Paragraph>,
    pub revoked: bool,
    pub revoked_at_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vote {
    pub platform: String,
    pub room: String,
    pub uid: String,
    pub branch_id: String,
    pub at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prefetch {
    pub branch_id: String,
    pub version: u64,
    pub paragraph_index: usize,
    pub sentences: Vec<String>,
    pub duration_secs: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InFlight {
    pub request_id: u64,
    pub branch_id: String,
    pub version: u64,
    pub paragraph_index: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    config: Config,
    topic: String,
    version: u64,
    next_request_id: u64,
    active_branch: Option<String>,
    branches: BTreeMap<String, Branch>,
    prefetch: Option<Prefetch>,
    in_flight: Vec<InFlight>,
    votes: Vec<Vote>,
    vote_round: u64,
    vote_closes_at_ms: Option<u64>,
    history: Vec<PlayRecord>,
    last_failure: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoryState {
    schema_version: u32,
    revision: u64,
    previous: Option<Box<Snapshot>>,
    #[serde(flatten)]
    snapshot: Snapshot,
}

impl Default for StoryState {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            revision: 0,
            previous: None,
            snapshot: Snapshot {
                config: Config::default(),
                ..Snapshot::default()
            },
        }
    }
}

/// 只读视图，供宿主与 UI 展示；不暴露可变状态。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct View {
    pub topic: String,
    pub version: u64,
    pub active_branch: Option<String>,
    pub branches: Vec<Branch>,
    pub votes: Vec<Vote>,
    pub vote_round: u64,
    pub vote_closes_at_ms: Option<u64>,
    pub prefetch: Option<Prefetch>,
    pub in_flight_count: usize,
    pub history_len: usize,
    pub last_failure: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoteOutcome {
    Adopted { branch_id: String },
    Kept { reason: &'static str },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallbackDecision {
    UseAuthorizedFallback,
    EndGracefully,
}

pub struct StorySkill<G: StoryGenerator, S: StoryStore> {
    generator: G,
    store: S,
    expected: Option<serde_json::Value>,
    state: StoryState,
}

impl<G: StoryGenerator, S: StoryStore> StorySkill<G, S> {
    pub fn open(config: Config, generator: G, store: S) -> Result<Self> {
        config.normalize()?;
        let expected = store.load()?;
        let state = match &expected {
            None => StoryState {
                snapshot: Snapshot {
                    config,
                    ..Snapshot::default()
                },
                ..StoryState::default()
            },
            Some(value) => {
                let state: StoryState = serde_json::from_value(value.clone())
                    .map_err(|_| "STORY_STATE_INCOMPATIBLE")?;
                if state.schema_version != SCHEMA_VERSION {
                    return Err("STORY_STATE_INCOMPATIBLE");
                }
                if state.snapshot.active_branch.is_some()
                    && state
                        .snapshot
                        .branches
                        .get(state.snapshot.active_branch.as_deref().unwrap_or_default())
                        .is_none_or(|branch| branch.revoked)
                {
                    return Err("STORY_STATE_INCOMPATIBLE");
                }
                state
            }
        };
        state.snapshot.config.normalize()?;
        Ok(Self {
            generator,
            store,
            expected,
            state,
        })
    }

    fn persist(&mut self) -> Result<()> {
        let value = serde_json::to_value(&self.state).map_err(|_| "STORY_IO")?;
        if serde_json::to_vec(&value).map_err(|_| "STORY_IO")?.len() > MAX_SAVED_BYTES {
            return Err("STORY_STATE_LIMIT");
        }
        let written = self
            .store
            .save_if_revision(self.expected.as_ref(), &value)?;
        self.expected = Some(written);
        Ok(())
    }

    fn commit_snapshot(&mut self) -> Result<()> {
        let previous = self
            .expected
            .as_ref()
            .and_then(|value| serde_json::from_value::<StoryState>(value.clone()).ok())
            .map(|state| state.snapshot)
            .unwrap_or_default();
        self.state.previous = Some(Box::new(previous));
        self.state.revision = self.state.revision.saturating_add(1);
        match self.persist() {
            Ok(()) => Ok(()),
            Err(code) => {
                if let Some(previous) = self.state.previous.take() {
                    self.state.snapshot = *previous;
                }
                self.state.revision = self.state.revision.saturating_sub(1);
                Err(code)
            }
        }
    }

    pub fn view(&self) -> View {
        let s = &self.state.snapshot;
        View {
            topic: s.topic.clone(),
            version: s.version,
            active_branch: s.active_branch.clone(),
            branches: s.branches.values().cloned().collect(),
            votes: s.votes.clone(),
            vote_round: s.vote_round,
            vote_closes_at_ms: s.vote_closes_at_ms,
            prefetch: s.prefetch.clone(),
            in_flight_count: s.in_flight.len(),
            history_len: s.history.len(),
            last_failure: s.last_failure.clone(),
        }
    }

    pub fn set_config(&mut self, config: Config) -> Result<View> {
        config.normalize()?;
        self.state.snapshot.config = config;
        self.commit_snapshot()?;
        Ok(self.view())
    }

    /// 以主题建立首分支并激活；重复调用会撤销旧分支，保留全部已播历史。
    pub fn start_topic(&mut self, topic: &str, now_ms: u64) -> Result<View> {
        self.new_top_branch(topic, "topic", now_ms, true)
    }

    /// 采纳点题：生成一个未激活的候选分支供本轮投票，当前活跃分支继续播出。
    pub fn propose_prompt(&mut self, prompt: &str, now_ms: u64) -> Result<View> {
        if self.state.snapshot.active_branch.is_none() {
            return Err("STORY_NOT_STARTED");
        }
        self.new_top_branch(prompt, "prompt", now_ms, false)
    }

    fn new_top_branch(
        &mut self,
        topic: &str,
        origin: &str,
        now_ms: u64,
        activate: bool,
    ) -> Result<View> {
        let topic = topic.trim();
        if topic.is_empty() || topic.chars().count() > 200 {
            return Err("STORY_TOPIC_INVALID");
        }
        if self.state.snapshot.branches.len() >= MAX_BRANCHES {
            return Err("STORY_BRANCH_LIMIT");
        }
        let version = self
            .state
            .snapshot
            .version
            .saturating_add(if activate { 1 } else { 0 });
        let outline = self.generator.outline(topic, version)?;
        if outline.is_empty()
            || outline.len() > MAX_OUTLINE_ITEMS
            || outline.iter().any(|item| !clean_text(item))
        {
            return Err("STORY_OUTLINE_INVALID");
        }
        if activate {
            self.revoke_all(now_ms);
        }
        let id = format!("b-{version}-{}", self.state.snapshot.branches.len() + 1);
        let s = &mut self.state.snapshot;
        if activate {
            s.topic = topic.to_owned();
            s.version = version;
            s.active_branch = Some(id.clone());
            s.prefetch = None;
            s.in_flight.clear();
            s.votes.clear();
            s.vote_round = s.vote_round.saturating_add(1);
            s.vote_closes_at_ms = None;
            s.last_failure = None;
        }
        s.branches.insert(
            id.clone(),
            Branch {
                id,
                version,
                origin: origin.to_owned(),
                outline,
                paragraphs: Vec::new(),
                revoked: false,
                revoked_at_ms: None,
            },
        );
        self.commit_snapshot()?;
        Ok(self.view())
    }

    fn revoke_all(&mut self, now_ms: u64) {
        let s = &mut self.state.snapshot;
        for branch in s.branches.values_mut() {
            if !branch.revoked {
                branch.revoked = true;
                branch.revoked_at_ms = Some(now_ms);
            }
        }
        s.prefetch = None;
        s.in_flight.clear();
    }

    pub fn begin_vote_round(&mut self, closes_at_ms: u64, now_ms: u64) -> Result<View> {
        if closes_at_ms <= now_ms {
            return Err("STORY_VOTE_WINDOW_INVALID");
        }
        if self.state.snapshot.active_branch.is_none() {
            return Err("STORY_NOT_STARTED");
        }
        let s = &mut self.state.snapshot;
        s.votes.clear();
        s.vote_round = s.vote_round.saturating_add(1);
        s.vote_closes_at_ms = Some(closes_at_ms);
        self.commit_snapshot()?;
        Ok(self.view())
    }

    /// 仅接受平台、房间、UID 齐备的可靠身份；同身份改票覆盖旧票。
    pub fn cast_vote(
        &mut self,
        platform: &str,
        room: &str,
        uid: &str,
        branch_id: &str,
        now_ms: u64,
    ) -> Result<View> {
        if platform.trim().is_empty() || room.trim().is_empty() || uid.trim().is_empty() {
            return Err("STORY_VOTE_IDENTITY_MISSING");
        }
        let s = &mut self.state.snapshot;
        let closes = s.vote_closes_at_ms.ok_or("STORY_VOTE_NOT_OPEN")?;
        if now_ms >= closes {
            return Err("STORY_VOTE_CLOSED");
        }
        if s.branches
            .get(branch_id)
            .is_none_or(|branch| branch.revoked)
        {
            return Err("STORY_STALE_BRANCH");
        }
        let platform = platform.to_owned();
        let room = room.to_owned();
        let uid = uid.to_owned();
        let existing = s
            .votes
            .iter()
            .position(|vote| vote.platform == platform && vote.room == room && vote.uid == uid);
        if let Some(index) = existing {
            s.votes.remove(index);
        } else if s.votes.len() >= MAX_VOTES {
            return Err("STORY_VOTE_LIMIT");
        }
        s.votes.push(Vote {
            platform,
            room,
            uid,
            branch_id: branch_id.to_owned(),
            at_ms: now_ms,
        });
        self.commit_snapshot()?;
        Ok(self.view())
    }

    pub fn resolve_vote(&mut self, now_ms: u64) -> Result<VoteOutcome> {
        let s = &self.state.snapshot;
        let closes = s.vote_closes_at_ms.ok_or("STORY_VOTE_NOT_OPEN")?;
        if now_ms < closes {
            return Err("STORY_VOTE_OPEN");
        }
        let counts = {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for vote in &s.votes {
                if s.branches.get(&vote.branch_id).is_some_and(|b| !b.revoked) {
                    *counts.entry(vote.branch_id.as_str()).or_default() += 1;
                }
            }
            let mut best: Option<(String, usize)> = None;
            let mut tie = false;
            for (branch_id, count) in counts {
                match &best {
                    None => best = Some((branch_id.to_owned(), count)),
                    Some((_, best_count)) if count > *best_count => {
                        best = Some((branch_id.to_owned(), count));
                        tie = false;
                    }
                    Some((_, best_count)) if count == *best_count => tie = true,
                    _ => {}
                }
            }
            (best, tie)
        };
        let (best, tie) = counts;
        let s = &mut self.state.snapshot;
        s.vote_closes_at_ms = None;
        let Some((winner, _)) = best else {
            self.commit_snapshot()?;
            return Ok(VoteOutcome::Kept {
                reason: "no_valid_votes",
            });
        };
        if tie {
            self.commit_snapshot()?;
            return Ok(VoteOutcome::Kept { reason: "tie" });
        }
        if s.active_branch.as_deref() == Some(winner.as_str()) {
            self.commit_snapshot()?;
            return Ok(VoteOutcome::Kept {
                reason: "already_active",
            });
        }
        let version = s.version.saturating_add(1);
        self.revoke_all(now_ms);
        let s = &mut self.state.snapshot;
        if let Some(branch) = s.branches.get_mut(&winner) {
            branch.revoked = false;
            branch.revoked_at_ms = None;
            branch.version = version;
        }
        s.version = version;
        s.active_branch = Some(winner.clone());
        s.votes.clear();
        s.vote_round = s.vote_round.saturating_add(1);
        self.commit_snapshot()?;
        Ok(VoteOutcome::Adopted { branch_id: winner })
    }

    /// 撤销指定分支并递增版本；已播历史保留，旧预取与在途请求失效。
    pub fn revoke_branch(&mut self, branch_id: &str, now_ms: u64) -> Result<View> {
        if !self.state.snapshot.branches.contains_key(branch_id) {
            return Err("STORY_NOT_FOUND");
        }
        let version = self.state.snapshot.version.saturating_add(1);
        self.revoke_all(now_ms);
        let s = &mut self.state.snapshot;
        if let Some(branch) = s.branches.get_mut(branch_id) {
            branch.revoked = true;
            branch.revoked_at_ms = Some(now_ms);
        }
        s.version = version;
        if s.active_branch.as_deref() == Some(branch_id) {
            s.active_branch = None;
        }
        s.votes.clear();
        s.vote_closes_at_ms = None;
        s.vote_round = s.vote_round.saturating_add(1);
        self.commit_snapshot()?;
        Ok(self.view())
    }

    /// 撤销当前活跃分支并递增版本；已播历史保留，旧预取与在途请求失效。
    pub fn revoke_active(&mut self, now_ms: u64) -> Result<View> {
        let current = self
            .state
            .snapshot
            .active_branch
            .clone()
            .ok_or("STORY_NOT_STARTED")?;
        self.revoke_branch(&current, now_ms)
    }

    fn active(&self) -> Result<(&str, u64, &Branch)> {
        let s = &self.state.snapshot;
        let id = s.active_branch.as_deref().ok_or("STORY_NOT_STARTED")?;
        let branch = s.branches.get(id).ok_or("STORY_STALE_BRANCH")?;
        if branch.revoked || branch.version != s.version {
            return Err("STORY_STALE_BRANCH");
        }
        Ok((id, s.version, branch))
    }

    /// 登记一个绑定分支版本的在途生成请求；用于演示迟到结果的零出声判据。
    pub fn request_paragraph(&mut self) -> Result<u64> {
        let (branch_id, version, paragraph_index) = {
            let (branch_id, version, branch) = self.active()?;
            if branch.paragraphs.len() >= MAX_PARAGRAPHS {
                return Err("STORY_PARAGRAPH_LIMIT");
            }
            (branch_id.to_owned(), version, branch.paragraphs.len())
        };
        let s = &mut self.state.snapshot;
        let request_id = s.next_request_id.saturating_add(1);
        s.next_request_id = request_id;
        s.in_flight.push(InFlight {
            request_id,
            branch_id,
            version,
            paragraph_index,
        });
        self.commit_snapshot()?;
        Ok(request_id)
    }

    /// 在途结果回传：版本过期或分支已撤销时直接丢弃（Ok(None)），绝不进入播放或历史。
    pub fn submit_paragraph(
        &mut self,
        request_id: u64,
        branch_id: &str,
        version: u64,
        sentences: Vec<String>,
        now_ms: u64,
    ) -> Result<Option<Paragraph>> {
        if request_id > self.state.snapshot.next_request_id {
            return Err("STORY_UNKNOWN_REQUEST");
        }
        let Some(request) = self
            .state
            .snapshot
            .in_flight
            .iter()
            .find(|r| r.request_id == request_id)
            .cloned()
        else {
            return Ok(None);
        };
        let active = self
            .active()
            .ok()
            .map(|(id, version, _)| (id.to_owned(), version));
        let (expected_branch, expected_version) = match active {
            Some(pair) => pair,
            None => {
                self.state
                    .snapshot
                    .in_flight
                    .retain(|r| r.request_id != request_id);
                self.commit_snapshot()?;
                return Ok(None);
            }
        };
        if branch_id != expected_branch
            || version != expected_version
            || request.branch_id != branch_id
            || request.version != version
        {
            self.state
                .snapshot
                .in_flight
                .retain(|r| r.request_id != request_id);
            self.commit_snapshot()?;
            return Ok(None);
        }
        let duration = self.validate_candidates(&sentences)?;
        if self.state.snapshot.version != version
            || self.state.snapshot.active_branch.as_deref() != Some(branch_id)
        {
            self.state
                .snapshot
                .in_flight
                .retain(|r| r.request_id != request_id);
            self.commit_snapshot()?;
            return Ok(None);
        }
        let paragraph = Paragraph {
            index: request.paragraph_index,
            sentences,
            duration_secs: duration,
            approved_at_ms: now_ms,
        };
        let s = &mut self.state.snapshot;
        s.in_flight.retain(|r| r.request_id != request_id);
        s.branches
            .get_mut(branch_id)
            .ok_or("STORY_STALE_BRANCH")?
            .paragraphs
            .push(paragraph.clone());
        s.last_failure = None;
        self.commit_snapshot()?;
        Ok(Some(paragraph))
    }

    /// 按主题与分支版本向生成端口请求新段落；逐段审查通过后才可进入预取。
    pub fn generate_paragraph(&mut self, now_ms: u64) -> Result<Paragraph> {
        let (branch_id, version, index, item) = {
            let (branch_id, version, branch) = self.active()?;
            if branch.paragraphs.len() >= MAX_PARAGRAPHS {
                return Err("STORY_PARAGRAPH_LIMIT");
            }
            let index = branch.paragraphs.len();
            let item = branch
                .outline
                .get(index % branch.outline.len())
                .cloned()
                .ok_or("STORY_OUTLINE_INVALID")?;
            (branch_id.to_owned(), version, index, item)
        };
        let topic = self.state.snapshot.topic.clone();
        let request_id = self.request_paragraph()?;
        let result = self
            .generator
            .paragraph(&topic, &item, index, version)
            .map_err(|code| {
                if code.starts_with("STORY_") {
                    code
                } else {
                    "STORY_GENERATION_FAILED"
                }
            });
        match result {
            Ok(sentences) => {
                match self.submit_paragraph(request_id, &branch_id, version, sentences, now_ms) {
                    Ok(Some(paragraph)) => Ok(paragraph),
                    Ok(None) => Err("STORY_STALE_BRANCH"),
                    Err(code) => {
                        self.state
                            .snapshot
                            .in_flight
                            .retain(|r| r.request_id != request_id);
                        self.state.snapshot.last_failure = Some(code.to_owned());
                        self.commit_snapshot()?;
                        Err(code)
                    }
                }
            }
            Err(code) => {
                self.state
                    .snapshot
                    .in_flight
                    .retain(|r| r.request_id != request_id);
                self.state.snapshot.last_failure = Some(code.to_owned());
                self.commit_snapshot()?;
                Err(code)
            }
        }
    }

    /// 绑定当前活跃分支版本建立唯一预取槽；分支切换会自动清空。
    pub fn prepare_prefetch(&mut self) -> Result<Option<Prefetch>> {
        let (branch_id, version, branch) = self.active()?;
        let paragraph_index = branch.paragraphs.len().saturating_sub(1);
        let paragraph = branch
            .paragraphs
            .get(paragraph_index)
            .ok_or("STORY_NO_PARAGRAPH")?;
        let prefetch = Prefetch {
            branch_id: branch_id.to_owned(),
            version,
            paragraph_index,
            sentences: paragraph.sentences.clone(),
            duration_secs: paragraph.duration_secs,
        };
        self.state.snapshot.prefetch = Some(prefetch.clone());
        self.commit_snapshot()?;
        Ok(Some(prefetch))
    }

    /// 出声前复检预取槽；旧分支或旧版本返回 None 且不产生播放候选。
    pub fn take_prefetch(
        &mut self,
        branch_id: &str,
        version: u64,
    ) -> Result<Option<Prefetch>> {
        let active = self
            .active()
            .ok()
            .map(|(id, version, _)| (id.to_owned(), version));
        let matched = match active {
            Some((expected_branch, expected_version)) => self
                .state
                .snapshot
                .prefetch
                .as_ref()
                .is_some_and(|prefetch| {
                    prefetch.branch_id == branch_id
                        && prefetch.version == version
                        && branch_id == expected_branch
                        && version == expected_version
                }),
            None => false,
        };
        if matched {
            let taken = self.state.snapshot.prefetch.take();
            self.commit_snapshot()?;
            Ok(taken)
        } else {
            if self.state.snapshot.prefetch.is_some() {
                self.state.snapshot.prefetch = None;
                self.commit_snapshot()?;
            }
            Ok(None)
        }
    }

    pub fn commit_played(
        &mut self,
        branch_id: &str,
        version: u64,
        paragraph_index: usize,
        sentence_index: usize,
        now_ms: u64,
    ) -> Result<()> {
        let (expected_branch, expected_version, branch) = self.active()?;
        if branch_id != expected_branch || version != expected_version {
            return Err("STORY_STALE_BRANCH");
        }
        if branch
            .paragraphs
            .get(paragraph_index)
            .is_none_or(|p| p.sentences.get(sentence_index).is_none())
        {
            return Err("STORY_POSITION_INVALID");
        }
        let s = &mut self.state.snapshot;
        s.history.push(PlayRecord {
            branch_id: branch_id.to_owned(),
            version,
            paragraph_index,
            sentence_index,
            played_at_ms: now_ms,
        });
        if s.history.len() > MAX_HISTORY {
            s.history.drain(..s.history.len() - MAX_HISTORY);
        }
        self.commit_snapshot()
    }

    /// 额度耗尽或生成失败：只转入已授权备用内容或有界收尾；本模块不持有事实库写入端口。
    pub fn fallback_on_failure(
        &mut self,
        reason: &str,
        has_authorized_fallback: bool,
    ) -> Result<FallbackDecision> {
        if reason != "STORY_QUOTA_EXHAUSTED" && reason != "STORY_GENERATION_FAILED" {
            return Err("STORY_FAILURE_UNCLASSIFIED");
        }
        self.state.snapshot.last_failure = Some(reason.to_owned());
        self.state.snapshot.in_flight.clear();
        self.state.snapshot.prefetch = None;
        self.commit_snapshot()?;
        Ok(if has_authorized_fallback {
            FallbackDecision::UseAuthorizedFallback
        } else {
            FallbackDecision::EndGracefully
        })
    }

    pub fn rollback(&mut self) -> Result<View> {
        let previous = self.state.previous.take().ok_or("STORY_NO_ROLLBACK")?;
        self.state.snapshot = *previous;
        self.state.revision = self.state.revision.saturating_add(1);
        self.persist()?;
        Ok(self.view())
    }

    fn validate_candidates(&self, sentences: &[String]) -> Result<u32> {
        let config = self.state.snapshot.config;
        if sentences.is_empty() || sentences.len() > MAX_SENTENCES {
            return Err("STORY_PARAGRAPH_OUT_OF_RANGE");
        }
        let mut total = 0u32;
        for sentence in sentences {
            if !clean_text(sentence) {
                return Err("STORY_SENTENCE_OUT_OF_RANGE");
            }
            let secs = estimate_secs(sentence, config.chars_per_second);
            if secs < config.sentence_min_secs || secs > config.sentence_max_secs {
                return Err("STORY_SENTENCE_OUT_OF_RANGE");
            }
            total = total.saturating_add(secs);
        }
        if total < config.paragraph_min_secs || total > config.paragraph_max_secs {
            return Err("STORY_PARAGRAPH_OUT_OF_RANGE");
        }
        Ok(total)
    }
}

fn clean_text(text: &str) -> bool {
    !text.trim().is_empty() && !text.chars().any(|c| c.is_control()) && text.chars().count() <= 2048
}

/// 有效发音字符估算时长：中文标点、空白与 ASCII 标点不计（与 TTS 长度地板口径一致）。
fn estimate_secs(text: &str, chars_per_second: u32) -> u32 {
    let chars = text
        .chars()
        .filter(|c| {
            !c.is_whitespace()
                && !c.is_ascii_punctuation()
                && !matches!(
                    c,
                    '，' | '。'
                        | '！'
                        | '？'
                        | '、'
                        | '；'
                        | '：'
                        | '“'
                        | '”'
                        | '‘'
                        | '’'
                        | '（'
                        | '）'
                        | '《'
                        | '》'
                        | '—'
                        | '…'
                )
        })
        .count() as u32;
    chars.div_ceil(chars_per_second.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        Config {
            paragraph_min_secs: 4,
            paragraph_max_secs: 10,
            sentence_min_secs: 2,
            sentence_max_secs: 5,
            chars_per_second: 2,
        }
    }

    /// 按 chars_per_second=2 生成精确字数的短句，便于虚拟时钟单测。
    fn sentence(chars: usize) -> String {
        "字".repeat(chars)
    }

    fn valid_sentences() -> Vec<String> {
        vec![sentence(4), sentence(6)]
    }

    #[derive(Default)]
    struct ScriptedGenerator {
        outlines: Vec<Vec<String>>,
        paragraphs: Vec<Result<Vec<String>>>,
        seen_versions: Vec<u64>,
    }

    impl StoryGenerator for ScriptedGenerator {
        fn outline(&mut self, _topic: &str, version: u64) -> Result<Vec<String>> {
            self.seen_versions.push(version);
            Ok(self
                .outlines
                .first()
                .cloned()
                .unwrap_or_else(|| vec!["开篇".to_owned(), "展开".to_owned()]))
        }

        fn paragraph(
            &mut self,
            _topic: &str,
            _item: &str,
            _index: usize,
            version: u64,
        ) -> Result<Vec<String>> {
            self.seen_versions.push(version);
            if self.paragraphs.is_empty() {
                return Ok(valid_sentences());
            }
            self.paragraphs.remove(0)
        }
    }

    fn skill() -> StorySkill<ScriptedGenerator, MemoryStoryStore> {
        StorySkill::open(
            config(),
            ScriptedGenerator::default(),
            MemoryStoryStore::default(),
        )
        .unwrap()
    }

    #[test]
    fn outline_and_paragraph_gate_keeps_rejected_candidates_out() {
        let mut story = skill();
        let view = story.start_topic("夜航故事", 100).unwrap();
        assert_eq!(view.version, 1);
        assert_eq!(view.branches.len(), 1);
        assert_eq!(story.generate_paragraph(110).unwrap().duration_secs, 5);

        let bad = ScriptedGenerator {
            paragraphs: vec![Ok(vec![sentence(20)]), Ok(vec![sentence(4)])],
            ..ScriptedGenerator::default()
        };
        let mut story = StorySkill::open(config(), bad, MemoryStoryStore::default()).unwrap();
        story.start_topic("夜航故事", 100).unwrap();
        assert_eq!(
            story.generate_paragraph(110),
            Err("STORY_SENTENCE_OUT_OF_RANGE")
        );
        assert_eq!(story.view().branches[0].paragraphs.len(), 0);
        assert!(story.view().last_failure.is_some());
        assert_eq!(
            story.generate_paragraph(120),
            Err("STORY_PARAGRAPH_OUT_OF_RANGE")
        );
        assert_eq!(story.view().branches[0].paragraphs.len(), 0);
    }

    #[test]
    fn same_uid_change_vote_counts_only_last_and_ignores_amount() {
        let mut story = skill();
        story.start_topic("主题", 100).unwrap();
        let first = story.view().active_branch.clone().unwrap();
        story.propose_prompt("点题", 110).unwrap();
        let second = story.view().active_branch.clone().unwrap();
        assert_eq!(second, first); // 点题只建候选分支，不抢当前播放权
        assert_eq!(story.view().branches.len(), 2);
        let candidate = story
            .view()
            .branches
            .iter()
            .find(|b| b.id != first)
            .unwrap()
            .id
            .clone();

        story.begin_vote_round(200, 120).unwrap();
        story
            .cast_vote("douyin", "room-1", "u1", &first, 130)
            .unwrap();
        story
            .cast_vote("douyin", "room-1", "u1", &candidate, 140)
            .unwrap();
        story
            .cast_vote("douyin", "room-1", "", &first, 145)
            .expect_err("anonymous vote must be rejected");
        assert_eq!(story.view().votes.len(), 1);
        assert_eq!(story.view().votes[0].branch_id, candidate);
        assert_eq!(story.resolve_vote(199), Err("STORY_VOTE_OPEN"));
        assert_eq!(
            story.resolve_vote(200),
            Ok(VoteOutcome::Adopted {
                branch_id: candidate.clone()
            })
        );
        assert_eq!(story.view().active_branch, Some(candidate));
        assert_eq!(story.view().version, 2);
    }

    #[test]
    fn tied_or_empty_vote_keeps_original_branch() {
        let mut story = skill();
        story.start_topic("主题", 100).unwrap();
        let first = story.view().active_branch.clone().unwrap();
        story.propose_prompt("点题甲", 110).unwrap();
        story.propose_prompt("点题乙", 111).unwrap();
        let candidates: Vec<String> = story
            .view()
            .branches
            .iter()
            .filter(|b| b.id != first)
            .map(|b| b.id.clone())
            .collect();
        assert_eq!(candidates.len(), 2);

        story.begin_vote_round(200, 120).unwrap();
        story
            .cast_vote("douyin", "room-1", "u1", &candidates[0], 130)
            .unwrap();
        story
            .cast_vote("douyin", "room-1", "u2", &candidates[1], 131)
            .unwrap();
        assert_eq!(
            story.resolve_vote(200),
            Ok(VoteOutcome::Kept { reason: "tie" })
        );
        assert_eq!(story.view().active_branch, Some(first.clone()));
        assert_eq!(story.view().version, 1);

        story.begin_vote_round(300, 210).unwrap();
        assert_eq!(
            story.resolve_vote(300),
            Ok(VoteOutcome::Kept {
                reason: "no_valid_votes"
            })
        );
        assert_eq!(story.view().active_branch, Some(first));
    }

    #[test]
    fn vote_adoption_invalidates_old_prefetch_and_late_in_flight_result() {
        let mut story = skill();
        story.start_topic("主题", 100).unwrap();
        let b1 = story.view().active_branch.clone().unwrap();
        story.generate_paragraph(110).unwrap();
        story.commit_played(&b1, 1, 0, 0, 115).unwrap();
        story.prepare_prefetch().unwrap();
        let request = story.request_paragraph().unwrap();

        story.propose_prompt("点题", 120).unwrap();
        let candidate = story
            .view()
            .branches
            .iter()
            .find(|b| b.id != b1)
            .unwrap()
            .id
            .clone();
        story.begin_vote_round(200, 125).unwrap();
        story
            .cast_vote("douyin", "room-1", "u1", &candidate, 130)
            .unwrap();
        story
            .cast_vote("douyin", "room-1", "u2", &candidate, 131)
            .unwrap();
        story.cast_vote("douyin", "room-1", "u3", &b1, 132).unwrap();
        assert_eq!(
            story.resolve_vote(200),
            Ok(VoteOutcome::Adopted {
                branch_id: candidate.clone()
            })
        );
        assert_eq!(story.view().prefetch, None);
        assert_eq!(story.view().in_flight_count, 0);
        assert_eq!(story.view().version, 2);

        // 旧分支迟到结果必须丢弃，零出声、零新历史，已播历史保留。
        assert_eq!(
            story.submit_paragraph(request, &b1, 1, valid_sentences(), 210),
            Ok(None)
        );
        assert_eq!(story.take_prefetch(&b1, 1), Ok(None));
        assert_eq!(
            story.commit_played(&b1, 1, 0, 1, 221),
            Err("STORY_STALE_BRANCH")
        );
        assert_eq!(story.view().history_len, 1);
        let _ = story.generate_paragraph(230).unwrap();
        let prefetch = story.prepare_prefetch().unwrap().unwrap();
        assert_eq!(story.take_prefetch(&candidate, 2), Ok(Some(prefetch)));
    }

    #[test]
    fn revocation_invalidates_prefetch_and_late_in_flight_result() {
        let mut story = skill();
        story.start_topic("主题", 100).unwrap();
        let b1 = story.view().active_branch.clone().unwrap();
        story.generate_paragraph(110).unwrap();
        story.prepare_prefetch().unwrap();
        let request = story.request_paragraph().unwrap();
        story.commit_played(&b1, 1, 0, 0, 115).unwrap();

        let view = story.revoke_active(120).unwrap();
        assert_eq!(view.active_branch, None);
        assert_eq!(view.version, 2);
        assert_eq!(view.prefetch, None);
        assert_eq!(view.in_flight_count, 0);
        assert_eq!(view.history_len, 1);
        assert_eq!(story.take_prefetch(&b1, 1), Ok(None));
        assert_eq!(
            story.submit_paragraph(request, &b1, 1, valid_sentences(), 130),
            Ok(None)
        );
        assert_eq!(story.generate_paragraph(140), Err("STORY_NOT_STARTED"));
    }

    #[test]
    fn quota_exhaustion_falls_back_to_authorized_content_without_fact_writes() {
        let generator = ScriptedGenerator {
            paragraphs: vec![Err("STORY_QUOTA_EXHAUSTED")],
            ..ScriptedGenerator::default()
        };
        let mut story = StorySkill::open(config(), generator, MemoryStoryStore::default()).unwrap();
        story.start_topic("主题", 100).unwrap();
        assert_eq!(story.generate_paragraph(110), Err("STORY_QUOTA_EXHAUSTED"));
        assert_eq!(story.view().in_flight_count, 0);
        assert_eq!(
            story.fallback_on_failure("STORY_QUOTA_EXHAUSTED", true),
            Ok(FallbackDecision::UseAuthorizedFallback)
        );
        assert_eq!(
            story.fallback_on_failure("STORY_QUOTA_EXHAUSTED", false),
            Ok(FallbackDecision::EndGracefully)
        );
        assert_eq!(
            story.fallback_on_failure("STORY_UNCLASSIFIED", true),
            Err("STORY_FAILURE_UNCLASSIFIED")
        );
        assert_eq!(story.view().branches[0].paragraphs.len(), 0);
        assert_eq!(story.view().history_len, 0);
    }

    #[test]
    fn opening_without_saved_state_does_not_write_until_first_action() {
        let mut story = StorySkill::open(
            config(),
            ScriptedGenerator::default(),
            MemoryStoryStore::default(),
        )
        .unwrap();
        assert!(story.store.value.is_none());
        story.start_topic("主题", 100).unwrap();
        assert!(story.store.value.is_some());
    }

    #[test]
    fn rollback_restores_previous_snapshot_and_rejects_incompatible_state() {
        let mut story = skill();
        story.start_topic("主题", 100).unwrap();
        story.generate_paragraph(110).unwrap();
        let before = story.view();
        story.revoke_active(120).unwrap();
        assert_eq!(story.view().active_branch, None);
        let restored = story.rollback().unwrap();
        assert_eq!(restored.active_branch, before.active_branch);
        assert_eq!(restored.version, before.version);
        assert_eq!(restored.branches[0].paragraphs.len(), 1);

        let store = MemoryStoryStore {
            value: Some(serde_json::json!({ "schema_version": 99 })),
        };
        assert_eq!(
            StorySkill::open(config(), ScriptedGenerator::default(), store).err(),
            Some("STORY_STATE_INCOMPATIBLE")
        );
    }
}
