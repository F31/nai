//! P2 授权内容库与最小断点（纯逻辑，不依赖 Tauri、设备或模型）。
//!
//! 依赖倒置：核心状态机只依赖 `LibraryStore`，生产适配器把 trait 绑到
//! `V561DataRoot` 的 CAS 设置，测试用内存实现配合虚拟时钟。

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, Metadata},
    path::{Path, PathBuf},
};

pub const SCHEMA_VERSION: u32 = 1;
pub const NARRATION_SENTENCE_LIMIT: usize = 64;

const MAX_REFERENCES: usize = 8;
const MAX_ENTRIES: usize = 2000;
const MAX_DEPTH: usize = 12;
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_HISTORY: usize = 2048;
const MAX_SAVED_BYTES: usize = 180_000;

type Result<T> = std::result::Result<T, &'static str>;

/// 存储端口：CAS 写入与显式回滚，核心状态机不关心底层实现。
pub trait LibraryStore {
    fn load(&self) -> Result<Option<serde_json::Value>>;
    fn save_if_revision(
        &mut self,
        expected: Option<&serde_json::Value>,
        value: &serde_json::Value,
    ) -> Result<serde_json::Value>;
}

#[cfg(test)]
#[derive(Default)]
pub struct MemoryStore {
    value: Option<serde_json::Value>,
}

#[cfg(test)]
impl LibraryStore for MemoryStore {
    fn load(&self) -> Result<Option<serde_json::Value>> {
        Ok(self.value.clone())
    }

    fn save_if_revision(
        &mut self,
        expected: Option<&serde_json::Value>,
        value: &serde_json::Value,
    ) -> Result<serde_json::Value> {
        if self.value.as_ref() != expected {
            return Err("NARRATIVE_CONFLICT");
        }
        self.value = Some(value.clone());
        Ok(value.clone())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Selection {
    Sequential,
    #[default]
    RandomWithoutReplacement,
    InterestWeighted,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum OnExhaustion {
    Rotate,
    #[default]
    End,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryConfig {
    pub selection: Selection,
    pub on_exhaustion: OnExhaustion,
    pub default_weight: u32,
}

impl Default for LibraryConfig {
    fn default() -> Self {
        Self {
            selection: Selection::RandomWithoutReplacement,
            on_exhaustion: OnExhaustion::Rotate,
            default_weight: 1,
        }
    }
}

impl LibraryConfig {
    pub fn normalize(&self) -> Result<()> {
        if !(1..=100).contains(&self.default_weight) {
            return Err("NARRATIVE_CONFIG_INVALID");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    pub path: PathBuf,
    pub authorized_until_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub content_id: String,
    pub sources: Vec<PathBuf>,
    pub weight: u32,
    pub authorized_until_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayRecord {
    pub content_id: String,
    pub round: u32,
    pub sentence_index: usize,
    pub committed_at_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    pub content_id: String,
    pub version: String,
    pub round: u32,
    pub sentence_index: usize,
    pub pending: bool,
    pub unknown: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    config: LibraryConfig,
    references: Vec<Reference>,
    entries: Vec<Entry>,
    history: Vec<PlayRecord>,
    round: u32,
    used_in_round: Vec<String>,
    checkpoint: Option<Checkpoint>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LibraryState {
    schema_version: u32,
    revision: u64,
    previous: Option<Box<Snapshot>>,
    #[serde(flatten)]
    snapshot: Snapshot,
}

impl Default for LibraryState {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            revision: 0,
            previous: None,
            snapshot: Snapshot {
                config: LibraryConfig::default(),
                references: Vec::new(),
                entries: Vec::new(),
                history: Vec::new(),
                round: 1,
                used_in_round: Vec::new(),
                checkpoint: None,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Candidate {
    pub content_id: String,
    pub version: String,
    pub path: PathBuf,
    pub round: u32,
    pub sentence_index: usize,
    pub sentences: Vec<String>,
    pub remaining_in_round: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReferenceView {
    pub path: PathBuf,
    pub authorized_until_ms: Option<u64>,
    pub status: Option<&'static str>,
    pub files: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CatalogView {
    pub config: LibraryConfig,
    pub references: Vec<ReferenceView>,
    pub entries: usize,
    pub round: u32,
    pub used_in_round: usize,
    pub remaining_in_round: usize,
    pub history: usize,
    pub checkpoint: Option<Checkpoint>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Request {
    List,
    SetConfig {
        config: LibraryConfig,
    },
    AddReference {
        path: PathBuf,
        authorized_until_ms: Option<u64>,
    },
    RemoveReference {
        path: PathBuf,
    },
    RelocateReference {
        from: PathBuf,
        to: PathBuf,
    },
    Refresh,
    Rollback,
    ClearUnknown,
}

pub struct NarrativeLibrary<S: LibraryStore> {
    store: S,
    expected: Option<serde_json::Value>,
    state: LibraryState,
}

impl<S: LibraryStore> NarrativeLibrary<S> {
    pub fn open(store: S) -> Result<Self> {
        let expected = store.load()?;
        let state = match &expected {
            None => LibraryState::default(),
            Some(value) => {
                let state: LibraryState = serde_json::from_value(value.clone())
                    .map_err(|_| "NARRATIVE_STATE_INCOMPATIBLE")?;
                if state.schema_version != SCHEMA_VERSION {
                    return Err("NARRATIVE_STATE_INCOMPATIBLE");
                }
                state
            }
        };
        Ok(Self {
            store,
            expected,
            state,
        })
    }

    fn persist(&mut self) -> Result<()> {
        let value = serde_json::to_value(&self.state).map_err(|_| "NARRATIVE_IO")?;
        if serde_json::to_vec(&value)
            .map_err(|_| "NARRATIVE_IO")?
            .len()
            > MAX_SAVED_BYTES
        {
            return Err("NARRATIVE_STATE_LIMIT");
        }
        let written = self
            .store
            .save_if_revision(self.expected.as_ref(), &value)?;
        self.expected = Some(written);
        Ok(())
    }

    fn snapshot(&self) -> Snapshot {
        self.state.snapshot.clone()
    }

    fn check_authorization(&self, reference: &Reference, now_ms: u64) -> bool {
        reference
            .authorized_until_ms
            .is_none_or(|until| now_ms < until)
    }

    pub fn set_config(&mut self, config: LibraryConfig) -> Result<CatalogView> {
        config.normalize()?;
        self.state.previous = Some(Box::new(self.snapshot()));
        self.state.revision += 1;
        self.state.snapshot.config = config;
        self.persist()?;
        Ok(self.catalog(0))
    }

    pub fn add_reference(
        &mut self,
        path: PathBuf,
        authorized_until_ms: Option<u64>,
        now_ms: u64,
    ) -> Result<CatalogView> {
        require_reference_path(&path)?;
        if !path.is_dir() {
            return Err("NARRATIVE_REFERENCE_UNAVAILABLE");
        }
        let path = fs::canonicalize(path).map_err(|_| "NARRATIVE_REFERENCE_UNAVAILABLE")?;
        require_reference_path(&path)?;
        if self.state.snapshot.references.len() >= MAX_REFERENCES
            && !self
                .state
                .snapshot
                .references
                .iter()
                .any(|r| same_path(&r.path, &path))
        {
            return Err("NARRATIVE_REFERENCE_LIMIT");
        }
        if authorized_until_ms.is_some_and(|until| until <= now_ms) {
            return Err("NARRATIVE_AUTHORIZATION_EXPIRED");
        }
        self.state.previous = Some(Box::new(self.snapshot()));
        self.state.revision += 1;
        self.state
            .snapshot
            .references
            .retain(|reference| !same_path(&reference.path, &path));
        self.state.snapshot.references.push(Reference {
            path,
            authorized_until_ms,
        });
        self.state
            .snapshot
            .references
            .sort_by(|a, b| a.path.cmp(&b.path));
        self.persist()?;
        self.refresh(now_ms)
    }

    pub fn remove_reference(&mut self, path: &Path, now_ms: u64) -> Result<CatalogView> {
        let before = self.state.snapshot.references.len();
        self.state
            .snapshot
            .references
            .retain(|reference| !same_path(&reference.path, path));
        if self.state.snapshot.references.len() == before {
            return Err("NARRATIVE_REFERENCE_NOT_FOUND");
        }
        self.state.previous = Some(Box::new(self.snapshot()));
        self.state.revision += 1;
        self.persist()?;
        self.refresh(now_ms)
    }

    /// UI04 素材失效重定位：只改引用路径，不复制目录、不改动文件内容。
    pub fn relocate_reference(
        &mut self,
        from: &Path,
        to: PathBuf,
        now_ms: u64,
    ) -> Result<CatalogView> {
        require_reference_path(&to)?;
        if !to.is_dir() {
            return Err("NARRATIVE_REFERENCE_UNAVAILABLE");
        }
        let to = fs::canonicalize(to).map_err(|_| "NARRATIVE_REFERENCE_UNAVAILABLE")?;
        require_reference_path(&to)?;
        if !self
            .state
            .snapshot
            .references
            .iter()
            .any(|r| same_path(&r.path, from))
        {
            return Err("NARRATIVE_REFERENCE_NOT_FOUND");
        }
        self.state.previous = Some(Box::new(self.snapshot()));
        if let Some(reference) = self
            .state
            .snapshot
            .references
            .iter_mut()
            .find(|reference| same_path(&reference.path, from))
        {
            reference.path = to.clone();
        }
        self.state
            .snapshot
            .references
            .sort_by(|a, b| a.path.cmp(&b.path));
        self.state.revision += 1;
        self.persist()?;
        self.refresh(now_ms)
    }

    /// 复检授权目录并重建可播条目，保留已播历史与断点。
    pub fn refresh(&mut self, now_ms: u64) -> Result<CatalogView> {
        let mut grouped: BTreeMap<String, (Vec<PathBuf>, u32, Option<u64>)> = BTreeMap::new();
        let mut scanned = MAX_ENTRIES;
        for reference in &self.state.snapshot.references {
            if !self.check_authorization(reference, now_ms) {
                continue;
            }
            for file in scan_directory(&reference.path, &mut scanned)? {
                let Ok(bytes) = fs::read(&file) else {
                    continue;
                };
                let text = String::from_utf8_lossy(&bytes);
                let content_id = content_id(&text);
                if content_id.is_empty() {
                    continue;
                }
                let slot = grouped.entry(content_id).or_insert_with(|| {
                    (
                        Vec::new(),
                        reference
                            .authorized_until_ms
                            .map(|_| 1)
                            .unwrap_or(self.state.snapshot.config.default_weight),
                        reference.authorized_until_ms,
                    )
                });
                slot.0.push(file);
                if slot.2.is_none() {
                    slot.2 = reference.authorized_until_ms;
                }
            }
        }
        let mut entries: Vec<Entry> = grouped
            .into_iter()
            .map(|(content_id, (mut sources, weight, authorized_until_ms))| {
                sources.sort();
                sources.dedup();
                Entry {
                    content_id,
                    sources,
                    weight,
                    authorized_until_ms,
                }
            })
            .collect();
        // 顺序策略按首个来源路径稳定排序，不依赖正文哈希顺序。
        entries.sort_by(|a, b| a.sources[0].cmp(&b.sources[0]));
        self.state.snapshot.entries = entries;
        self.state.revision += 1;
        self.persist()?;
        Ok(self.catalog(now_ms))
    }

    pub fn catalog(&self, now_ms: u64) -> CatalogView {
        let used: BTreeSet<&str> = self
            .state
            .snapshot
            .used_in_round
            .iter()
            .map(String::as_str)
            .collect();
        let remaining_in_round = self
            .state
            .snapshot
            .entries
            .iter()
            .filter(|entry| !used.contains(entry.content_id.as_str()))
            .count();
        let references = self
            .state
            .snapshot
            .references
            .iter()
            .map(|reference| {
                let mut files = 0usize;
                let status = if !self.check_authorization(reference, now_ms) {
                    Some("NARRATIVE_UNAUTHORIZED")
                } else if !reference.path.is_dir() {
                    Some("NARRATIVE_REFERENCE_UNAVAILABLE")
                } else {
                    let mut budget = MAX_ENTRIES;
                    match scan_directory(&reference.path, &mut budget) {
                        Ok(list) => {
                            files = list.len();
                            None
                        }
                        Err(code) => Some(code),
                    }
                };
                ReferenceView {
                    path: reference.path.clone(),
                    authorized_until_ms: reference.authorized_until_ms,
                    status,
                    files,
                }
            })
            .collect();
        CatalogView {
            config: self.state.snapshot.config.clone(),
            references,
            entries: self.state.snapshot.entries.len(),
            round: self.state.snapshot.round,
            used_in_round: used.len(),
            remaining_in_round,
            history: self.state.snapshot.history.len(),
            checkpoint: self.state.snapshot.checkpoint.clone(),
        }
    }

    /// 在选材前逐条复检源文件与授权，返回当前轮次内的下一个有效候选。
    pub fn next_candidate(&mut self, now_ms: u64, seed: u64) -> Result<Candidate> {
        if let Some(checkpoint) = &self.state.snapshot.checkpoint {
            if checkpoint.unknown {
                return Err("NARRATIVE_UNKNOWN_POSITION");
            }
            if checkpoint.pending {
                return Err("NARRATIVE_PENDING_COMMIT");
            }
        }
        let used: BTreeSet<&str> = self
            .state
            .snapshot
            .used_in_round
            .iter()
            .map(String::as_str)
            .collect();
        let mut available: Vec<(usize, PathBuf, String, u32)> = Vec::new();
        for (index, entry) in self.state.snapshot.entries.iter().enumerate() {
            if used.contains(entry.content_id.as_str()) {
                continue;
            }
            if entry
                .authorized_until_ms
                .is_some_and(|until| now_ms >= until)
            {
                continue;
            }
            if let Some((path, version)) = self.valid_source(entry) {
                available.push((index, path, version, entry.weight));
            }
        }
        if available.is_empty() {
            let any_live_reference = self.state.snapshot.references.iter().any(|reference| {
                self.check_authorization(reference, now_ms) && reference.path.is_dir()
            });
            if !any_live_reference {
                return Err("NARRATIVE_REFERENCE_UNAVAILABLE");
            }
            return match self.state.snapshot.config.on_exhaustion {
                OnExhaustion::End => Err("NARRATIVE_EXHAUSTED"),
                OnExhaustion::Rotate => {
                    self.state.previous = Some(Box::new(self.snapshot()));
                    self.state.snapshot.round += 1;
                    self.state.snapshot.used_in_round.clear();
                    self.state.revision += 1;
                    self.persist()?;
                    Err("NARRATIVE_ROUND_ROTATED")
                }
            };
        }
        let pick = match self.state.snapshot.config.selection {
            Selection::Sequential => 0,
            Selection::RandomWithoutReplacement => deterministic_pick(available.len(), seed),
            Selection::InterestWeighted => weighted_pick(&available, seed),
        };
        let (index, path, version, _) = available.remove(pick);
        let bytes = fs::read(&path).map_err(|_| "NARRATIVE_REFERENCE_UNAVAILABLE")?;
        let text = String::from_utf8_lossy(&bytes);
        let sentences = split_sentences(&text);
        if sentences.is_empty() {
            return Err("NARRATIVE_EMPTY_CONTENT");
        }
        let entry = &self.state.snapshot.entries[index];
        Ok(Candidate {
            content_id: entry.content_id.clone(),
            version,
            path,
            round: self.state.snapshot.round,
            sentence_index: 0,
            sentences,
            remaining_in_round: available.len(),
        })
    }

    fn valid_source(&self, entry: &Entry) -> Option<(PathBuf, String)> {
        for path in &entry.sources {
            let Ok(bytes) = fs::read(path) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            if content_id(&text) != entry.content_id {
                continue;
            }
            let Ok(meta) = fs::metadata(path) else {
                continue;
            };
            return Some((path.clone(), source_version(&meta, &bytes)));
        }
        None
    }

    pub fn mark_pending(
        &mut self,
        candidate: &Candidate,
        sentence_index: usize,
    ) -> Result<()> {
        self.state.snapshot.checkpoint = Some(Checkpoint {
            content_id: candidate.content_id.clone(),
            version: candidate.version.clone(),
            round: candidate.round,
            sentence_index,
            pending: true,
            unknown: false,
        });
        self.persist()
    }

    /// 仅在设备 `Complete` 回执后调用：同一 CAS 事务提交断点与播放历史。
    pub fn commit_sentence(&mut self, now_ms: u64) -> Result<Option<String>> {
        let Some(checkpoint) = self.state.snapshot.checkpoint.clone() else {
            return Err("NARRATIVE_NO_CHECKPOINT");
        };
        if !checkpoint.pending || checkpoint.unknown {
            return Err("NARRATIVE_UNKNOWN_POSITION");
        }
        if checkpoint.round != self.state.snapshot.round {
            return Err("NARRATIVE_STALE_ROUND");
        }
        let entry = self
            .state
            .snapshot
            .entries
            .iter()
            .find(|entry| entry.content_id == checkpoint.content_id)
            .ok_or("NARRATIVE_UNAUTHORIZED")?;
        let source_path = entry
            .sources
            .iter()
            .find(|path| fs::metadata(path).is_ok())
            .ok_or("NARRATIVE_SOURCE_CHANGED")?;
        let bytes = fs::read(source_path).map_err(|_| "NARRATIVE_SOURCE_CHANGED")?;
        let meta = fs::metadata(source_path).map_err(|_| "NARRATIVE_SOURCE_CHANGED")?;
        if source_version(&meta, &bytes) != checkpoint.version {
            return Err("NARRATIVE_SOURCE_CHANGED");
        }
        self.state.previous = Some(Box::new(self.snapshot()));
        self.state.snapshot.history.push(PlayRecord {
            content_id: checkpoint.content_id.clone(),
            round: checkpoint.round,
            sentence_index: checkpoint.sentence_index,
            committed_at_ms: now_ms,
        });
        if self.state.snapshot.history.len() > MAX_HISTORY {
            let excess = self.state.snapshot.history.len() - MAX_HISTORY;
            self.state.snapshot.history.drain(..excess);
        }
        let total = split_sentences(&String::from_utf8_lossy(&bytes)).len();
        let completed_content = checkpoint.sentence_index + 1 >= total;
        if completed_content
            && !self
                .state
                .snapshot
                .used_in_round
                .contains(&checkpoint.content_id)
        {
            self.state
                .snapshot
                .used_in_round
                .push(checkpoint.content_id.clone());
        }
        let committed_id = checkpoint.content_id.clone();
        self.state.snapshot.checkpoint = Some(Checkpoint {
            pending: false,
            unknown: false,
            sentence_index: if completed_content {
                0
            } else {
                checkpoint.sentence_index + 1
            },
            ..checkpoint
        });
        self.state.revision += 1;
        self.persist()?;
        Ok(completed_content.then_some(committed_id))
    }

    pub fn mark_unknown(&mut self) -> Result<()> {
        if let Some(checkpoint) = self.state.snapshot.checkpoint.as_mut() {
            if checkpoint.unknown {
                return Ok(());
            }
            checkpoint.unknown = true;
            checkpoint.pending = false;
            self.state.revision += 1;
            self.persist()?;
        }
        Ok(())
    }

    pub fn clear_unknown(&mut self) -> Result<CatalogView> {
        if self
            .state
            .snapshot
            .checkpoint
            .as_ref()
            .is_some_and(|c| c.unknown)
        {
            self.state.snapshot.checkpoint = None;
            self.state.revision += 1;
            self.persist()?;
        }
        Ok(self.catalog(0))
    }

    /// 显式回滚：恢复上一份已验证配置/引用/断点，history 只增不删以保留事实。
    pub fn rollback(&mut self) -> Result<CatalogView> {
        let Some(previous) = self.state.previous.clone() else {
            return Err("NARRATIVE_NO_ROLLBACK");
        };
        let mut merged = previous.history.clone();
        for record in &self.state.snapshot.history {
            if !merged.iter().any(|old| {
                old.content_id == record.content_id
                    && old.round == record.round
                    && old.sentence_index == record.sentence_index
                    && old.committed_at_ms == record.committed_at_ms
            }) {
                merged.push(record.clone());
            }
        }
        merged.sort_by(|a, b| {
            (a.committed_at_ms, &a.content_id, a.sentence_index).cmp(&(
                b.committed_at_ms,
                &b.content_id,
                b.sentence_index,
            ))
        });
        if merged.len() > MAX_HISTORY {
            let excess = merged.len() - MAX_HISTORY;
            merged.drain(..excess);
        }
        self.state.previous = Some(Box::new(self.snapshot()));
        let mut restored = *previous;
        if let Some(checkpoint) = restored.checkpoint.as_mut()
            && checkpoint.pending
        {
            // 回滚后未提交断点不再可信，显式标记未知位置交操作员处置。
            checkpoint.pending = false;
            checkpoint.unknown = true;
        }
        self.state.snapshot = Snapshot {
            history: merged,
            ..restored
        };
        self.state.revision += 1;
        self.persist()?;
        Ok(self.catalog(0))
    }
}

/// Windows canonicalize 会返回 `\\?\` 前缀，路径比较需忽略前缀、斜杠与大小写差异。
/// 规范化路径用于跨 Windows 短/长路径名比对。
///
/// Windows 上 `tempfile` 可能给出 8.3 短名祖先（如 `RUNNER~1`），而
/// `fs::canonicalize` 返回长名（`runneradmin`）。目录被删除后无法直接
/// canonicalize，因此先规范化最深仍存在的祖先，再补回缺失的尾部组件，
/// 避免已删除源目录的 `relocate_reference` 误判为 `NARRATIVE_REFERENCE_NOT_FOUND`。
fn comparable_path(path: &Path) -> String {
    let mut tail = Vec::new();
    let mut existing = path;
    while !existing.exists() {
        match existing.parent() {
            Some(parent) if parent != existing => {
                if let Some(name) = existing.file_name() {
                    tail.push(name.to_os_string());
                }
                existing = parent;
            }
            _ => break,
        }
    }
    let mut normalized = fs::canonicalize(existing).unwrap_or_else(|_| existing.to_owned());
    for name in tail.into_iter().rev() {
        normalized.push(name);
    }
    let raw = normalized.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    stripped.replace('\\', "/").to_ascii_lowercase()
}

fn same_path(left: &Path, right: &Path) -> bool {
    comparable_path(left) == comparable_path(right)
}

fn require_reference_path(path: &Path) -> Result<()> {
    if !path.is_absolute() || path.as_os_str().len() > 4096 {
        return Err("NARRATIVE_REFERENCE_UNAVAILABLE");
    }
    Ok(())
}

fn redirected(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn allowed_text(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "txt" | "md" | "markdown"
            )
        })
}

fn scan_directory(root: &Path, budget: &mut usize) -> Result<Vec<PathBuf>> {
    if !root.is_dir() {
        return Err("NARRATIVE_REFERENCE_UNAVAILABLE");
    }
    let mut files = Vec::new();
    let mut pending = vec![(root.to_owned(), 0usize)];
    while let Some((parent, depth)) = pending.pop() {
        let Ok(children) = fs::read_dir(&parent) else {
            return Err("NARRATIVE_REFERENCE_UNAVAILABLE");
        };
        for child in children {
            if *budget == 0 {
                return Err("NARRATIVE_SCAN_LIMIT");
            }
            *budget -= 1;
            let Ok(child) = child else {
                return Err("NARRATIVE_REFERENCE_UNAVAILABLE");
            };
            let path = child.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                return Err("NARRATIVE_REFERENCE_UNAVAILABLE");
            };
            if redirected(&meta) {
                continue;
            }
            if meta.is_dir() {
                if depth >= MAX_DEPTH {
                    return Err("NARRATIVE_SCAN_LIMIT");
                }
                pending.push((path, depth + 1));
            } else if meta.is_file() && allowed_text(&path) {
                if meta.len() > MAX_FILE_BYTES {
                    return Err("NARRATIVE_FILE_TOO_LARGE");
                }
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// 归一化正文：折叠连续空白并去首尾，避免同文因换行/空格差异被当成不同内容。
fn normalize_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn content_id(text: &str) -> String {
    let normalized = normalize_text(text);
    if normalized.is_empty() {
        return String::new();
    }
    let digest = Sha256::digest(normalized.as_bytes());
    digest
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn source_version(meta: &Metadata, bytes: &[u8]) -> String {
    let modified_ms = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    let digest = Sha256::digest(bytes);
    format!(
        "{}-{}-{}",
        meta.len(),
        modified_ms,
        &digest[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    )
}

/// 把长文本按句切分并合并超过上限的尾句，供讲述与内容库共用。
pub fn split_sentences(text: &str) -> Vec<String> {
    let mut sentences: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        current.push(ch);
        if matches!(ch, '。' | '！' | '？' | '；' | '!' | '?' | ';' | '\n') {
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                sentences.push(trimmed.to_owned());
            }
            current.clear();
        }
    }
    let trimmed = current.trim();
    if !trimmed.is_empty() {
        sentences.push(trimmed.to_owned());
    }
    if sentences.len() > NARRATION_SENTENCE_LIMIT {
        let tail = sentences.split_off(NARRATION_SENTENCE_LIMIT - 1).concat();
        sentences.push(tail);
    }
    sentences
}

fn deterministic_pick(len: usize, seed: u64) -> usize {
    if len <= 1 {
        return 0;
    }
    let mixed = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29) ^ (seed >> 17);
    (mixed % len as u64) as usize
}

fn weighted_pick(items: &[(usize, PathBuf, String, u32)], seed: u64) -> usize {
    let total: u64 = items.iter().map(|item| u64::from(item.3.max(1))).sum();
    let mut target = deterministic_pick(total as usize, seed) as u64 + 1;
    for (index, item) in items.iter().enumerate() {
        target = target.saturating_sub(u64::from(item.3.max(1)));
        if target == 0 {
            return index;
        }
    }
    items.len().saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, name: &str, text: &str) -> PathBuf {
        fs::create_dir_all(path).unwrap();
        let file = path.join(name);
        fs::write(&file, text).unwrap();
        file
    }

    fn library() -> NarrativeLibrary<MemoryStore> {
        NarrativeLibrary::open(MemoryStore::default()).unwrap()
    }

    #[test]
    fn indexes_authorized_text_and_deduplicates_same_content_across_paths() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        write(a.path(), "one.txt", "第一句。第二句！");
        write(b.path(), "copy.md", "  第一句。第二句！\n\n");
        let mut lib = library();
        lib.add_reference(a.path().to_owned(), None, 100).unwrap();
        lib.add_reference(b.path().to_owned(), Some(200), 100)
            .unwrap();
        let view = lib.catalog(100);
        assert_eq!(view.entries, 1);
        assert_eq!(view.remaining_in_round, 1);
        assert_eq!(lib.state.snapshot.entries[0].sources.len(), 2);
        let candidate = lib.next_candidate(100, 7).unwrap();
        assert_eq!(candidate.sentences, vec!["第一句。", "第二句！"]);
        assert_eq!(candidate.remaining_in_round, 0);
    }

    #[test]
    fn rejects_missing_reference_and_relocates_without_copying() {
        let missing = tempfile::tempdir().unwrap();
        let absent = missing.path().join("gone");
        let mut lib = library();
        assert_eq!(
            lib.add_reference(absent.clone(), None, 10),
            Err("NARRATIVE_REFERENCE_UNAVAILABLE")
        );
        let a = tempfile::tempdir().unwrap();
        write(a.path(), "story.txt", "甲。乙。");
        lib.add_reference(a.path().to_owned(), None, 10).unwrap();
        drop(missing);
        fs::remove_dir_all(a.path()).unwrap();
        let view = lib.catalog(20);
        assert_eq!(
            view.references[0].status,
            Some("NARRATIVE_REFERENCE_UNAVAILABLE")
        );
        assert_eq!(
            lib.next_candidate(20, 1),
            Err("NARRATIVE_REFERENCE_UNAVAILABLE")
        );
        let b = tempfile::tempdir().unwrap();
        write(b.path(), "story.txt", "甲。乙。");
        let view = lib
            .relocate_reference(a.path(), b.path().to_owned(), 30)
            .unwrap();
        assert_eq!(view.references[0].status, None);
        assert!(b.path().join("story.txt").is_file());
        assert!(lib.next_candidate(30, 1).is_ok());
    }

    #[test]
    fn same_path_compares_deleted_paths_via_existing_ancestor() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("removed-source");
        fs::create_dir_all(&target).unwrap();
        let canonical = fs::canonicalize(&target).unwrap();
        fs::remove_dir_all(&target).unwrap();
        assert!(same_path(&canonical, &target));
        assert!(same_path(&target, &canonical));
    }

    #[test]
    fn random_without_replacement_tracks_rounds_and_exhaustion() {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in [
            ("a.txt", "甲一。"),
            ("b.txt", "乙二。"),
            ("c.txt", "丙三。"),
        ] {
            write(dir.path(), name, text);
        }
        let mut lib = library();
        lib.add_reference(dir.path().to_owned(), None, 10).unwrap();
        let mut seen = BTreeSet::new();
        for seed in 1..=3 {
            let candidate = lib.next_candidate(10, seed).unwrap();
            assert!(seen.insert(candidate.content_id.clone()));
            lib.mark_pending(&candidate, 0).unwrap();
            assert_eq!(lib.commit_sentence(11), Ok(Some(candidate.content_id)));
        }
        assert_eq!(lib.catalog(12).remaining_in_round, 0);
        assert_eq!(lib.next_candidate(12, 9), Err("NARRATIVE_ROUND_ROTATED"));
        assert_eq!(lib.catalog(12).round, 2);
        assert!(lib.next_candidate(12, 9).is_ok());
        lib.set_config(LibraryConfig {
            selection: Selection::Sequential,
            on_exhaustion: OnExhaustion::End,
            default_weight: 1,
        })
        .unwrap();
        for _ in 0..3 {
            let candidate = lib.next_candidate(13, 1).unwrap();
            lib.mark_pending(&candidate, 0).unwrap();
            lib.commit_sentence(14).unwrap();
        }
        assert_eq!(lib.next_candidate(15, 1), Err("NARRATIVE_EXHAUSTED"));
    }

    #[test]
    fn revokes_stale_or_expired_candidate() {
        let dir = tempfile::tempdir().unwrap();
        let file = write(dir.path(), "a.txt", "原始内容甲。");
        let mut lib = library();
        lib.add_reference(dir.path().to_owned(), Some(100), 10)
            .unwrap();
        let candidate = lib.next_candidate(20, 1).unwrap();
        lib.mark_pending(&candidate, 0).unwrap();
        fs::write(&file, "改写后的乙内容更长。").unwrap();
        assert_eq!(lib.commit_sentence(21), Err("NARRATIVE_SOURCE_CHANGED"));
        lib.mark_unknown().unwrap();
        assert_eq!(lib.next_candidate(21, 1), Err("NARRATIVE_UNKNOWN_POSITION"));
        lib.clear_unknown().unwrap();
        lib.refresh(22).unwrap();
        assert_eq!(
            lib.catalog(120).references[0].status,
            Some("NARRATIVE_UNAUTHORIZED")
        );
        assert!(matches!(
            lib.next_candidate(120, 1),
            Err("NARRATIVE_REFERENCE_UNAVAILABLE") | Err("NARRATIVE_EXHAUSTED")
        ));
    }

    #[test]
    fn checkpoint_commits_only_on_complete_and_marks_unknown() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a.txt", "甲。乙。");
        let mut lib = library();
        lib.add_reference(dir.path().to_owned(), None, 10).unwrap();
        let candidate = lib.next_candidate(10, 1).unwrap();
        lib.mark_pending(&candidate, 0).unwrap();
        assert_eq!(lib.next_candidate(10, 2), Err("NARRATIVE_PENDING_COMMIT"));
        assert_eq!(lib.commit_sentence(11), Ok(None));
        let checkpoint = lib.catalog(12).checkpoint.unwrap();
        assert_eq!(checkpoint.sentence_index, 1);
        assert!(!checkpoint.pending);
        lib.mark_unknown().unwrap();
        assert_eq!(lib.next_candidate(12, 2), Err("NARRATIVE_UNKNOWN_POSITION"));
        assert_eq!(lib.catalog(12).history, 1);
        lib.clear_unknown().unwrap();
        assert!(lib.next_candidate(13, 2).is_ok());
    }

    #[test]
    fn migration_rejects_unknown_version_and_rollback_preserves_history() {
        let mut store = MemoryStore::default();
        let mut corrupt = serde_json::to_value(LibraryState::default()).unwrap();
        corrupt["schema_version"] = serde_json::json!(99);
        store.value = Some(corrupt);
        assert_eq!(
            NarrativeLibrary::open(store).err(),
            Some("NARRATIVE_STATE_INCOMPATIBLE")
        );
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a.txt", "甲。");
        let mut lib = library();
        lib.add_reference(dir.path().to_owned(), None, 10).unwrap();
        let before_revision = lib.catalog(10).round;
        let candidate = lib.next_candidate(10, 1).unwrap();
        lib.mark_pending(&candidate, 0).unwrap();
        assert_eq!(lib.commit_sentence(11), Ok(Some(candidate.content_id)));
        lib.rollback().unwrap();
        assert_eq!(lib.catalog(12).round, before_revision);
        assert_eq!(lib.catalog(12).history, 1);
        assert_eq!(lib.next_candidate(13, 2), Err("NARRATIVE_UNKNOWN_POSITION"));
        lib.clear_unknown().unwrap();
        assert!(lib.next_candidate(13, 2).is_ok());
    }

    #[test]
    fn interest_weighted_and_sequential_strategies_are_stable() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a.txt", "甲。");
        write(dir.path(), "b.txt", "乙。");
        let mut weighted_hits = 0;
        for seed in 1..=20 {
            let mut lib = library();
            lib.add_reference(dir.path().to_owned(), None, 10).unwrap();
            lib.set_config(LibraryConfig {
                selection: Selection::InterestWeighted,
                on_exhaustion: OnExhaustion::End,
                default_weight: 1,
            })
            .unwrap();
            for entry in &mut lib.state.snapshot.entries {
                if entry.sources.iter().any(|path| path.ends_with("a.txt")) {
                    entry.weight = 9;
                }
            }
            if lib.next_candidate(10, seed).unwrap().sentences == vec!["甲。"] {
                weighted_hits += 1;
            }
        }
        assert!(
            weighted_hits >= 12,
            "weight 9 should dominate: {weighted_hits}/20"
        );
        let mut lib = library();
        lib.add_reference(dir.path().to_owned(), None, 10).unwrap();
        lib.set_config(LibraryConfig {
            selection: Selection::Sequential,
            on_exhaustion: OnExhaustion::End,
            default_weight: 1,
        })
        .unwrap();
        assert_eq!(lib.next_candidate(10, 99).unwrap().sentences, vec!["甲。"]);
    }

    #[test]
    fn bounded_scan_and_shared_sentence_split() {
        assert!(split_sentences(" \n ").is_empty());
        assert_eq!(split_sentences("只有一句"), vec!["只有一句".to_owned()]);
        assert_eq!(
            split_sentences("第一句。第二句！第三句?\n\n第四句；"),
            vec!["第一句。", "第二句！", "第三句?", "第四句；"]
        );
        let long = "句。".repeat(NARRATION_SENTENCE_LIMIT + 2);
        let split = split_sentences(&long);
        assert_eq!(split.len(), NARRATION_SENTENCE_LIMIT);
        assert_eq!(split.last().unwrap().chars().count(), 3 * 2);
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "huge.txt",
            &"字".repeat((MAX_FILE_BYTES + 1) as usize),
        );
        let mut budget = MAX_ENTRIES;
        assert_eq!(
            scan_directory(dir.path(), &mut budget),
            Err("NARRATIVE_FILE_TOO_LARGE")
        );
    }
}
