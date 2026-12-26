//! V6.1 D03 回执与断点：四类崩溃点注入、五态归位、部分位置、未知处置与去重事务。
//!
//! 纯 Rust 状态机；不持有设备、数据库或网络端口，时钟由调用方注入。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(crate) type Result<T> = std::result::Result<T, &'static str>;

pub(crate) const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum CheckpointState {
    Submitted,
    Playing,
    Partial,
    Complete,
    Unknown,
}

impl CheckpointState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Submitted => "submitted",
            Self::Playing => "playing",
            Self::Partial => "partial",
            Self::Complete => "complete",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum CrashPoint {
    PendingSynthesis,
    SynthesizedNotPlayed,
    AfterFirstSample,
    AfterLastSampleBeforeCommit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum UnknownDisposition {
    ExplicitDiscard,
    ExplicitCompleteAfterVerification,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TaskRecord {
    pub(crate) task_id: String,
    pub(crate) epoch: u64,
    pub(crate) expected_samples: u64,
    pub(crate) last_played_sample: u64,
    pub(crate) state: CheckpointState,
    pub(crate) synthesized: bool,
    pub(crate) prefetch_cancelled: bool,
    pub(crate) updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ClearedRecord {
    pub(crate) task_id: String,
    pub(crate) epoch: u64,
    pub(crate) reason: String,
    pub(crate) last_played_sample: u64,
    pub(crate) at_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Persisted {
    schema_version: u32,
    active: BTreeMap<String, TaskRecord>,
    cleared: Vec<ClearedRecord>,
    committed: BTreeMap<String, u64>,
    dispositions: Vec<ClearedRecord>,
    invalidated: BTreeMap<String, u64>,
    restart_epoch: u64,
    next_tx: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct View {
    pub(crate) schema_version: u32,
    pub(crate) active: Vec<TaskRecord>,
    pub(crate) cleared: Vec<ClearedRecord>,
    pub(crate) dispositions: Vec<ClearedRecord>,
    pub(crate) committed_tx_count: usize,
    pub(crate) restart_epoch: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlaybackCheckpoint {
    state: Persisted,
}

impl Default for PlaybackCheckpoint {
    fn default() -> Self {
        Self {
            state: Persisted {
                schema_version: SCHEMA_VERSION,
                ..Persisted::default()
            },
        }
    }
}

fn tx_key(task_id: &str, epoch: u64) -> String {
    format!("{task_id}|{epoch}")
}

impl PlaybackCheckpoint {
    pub(crate) fn open(value: Option<serde_json::Value>) -> Result<Self> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        let state: Persisted =
            serde_json::from_value(value).map_err(|_| "CHECKPOINT_STATE_INCOMPATIBLE")?;
        if state.schema_version != SCHEMA_VERSION {
            return Err("CHECKPOINT_STATE_INCOMPATIBLE");
        }
        Ok(Self { state })
    }

    pub(crate) fn persist(&self) -> Result<serde_json::Value> {
        serde_json::to_value(&self.state).map_err(|_| "CHECKPOINT_IO")
    }

    fn active_mut(&mut self, task_id: &str, epoch: u64) -> Result<&mut TaskRecord> {
        if self
            .state
            .invalidated
            .get(task_id)
            .is_some_and(|&stale| epoch <= stale)
        {
            return Err("CHECKPOINT_STALE_EPOCH");
        }
        let record = self
            .state
            .active
            .get_mut(task_id)
            .ok_or("CHECKPOINT_UNKNOWN_TASK")?;
        if record.epoch != epoch {
            return Err("CHECKPOINT_STALE_EPOCH");
        }
        Ok(record)
    }

    pub(crate) fn prepare(
        &mut self,
        task_id: &str,
        epoch: u64,
        expected_samples: u64,
        now_ms: u64,
    ) -> Result<View> {
        if task_id.trim().is_empty() || expected_samples == 0 {
            return Err("CHECKPOINT_INVALID_TASK");
        }
        if self
            .state
            .invalidated
            .get(task_id)
            .is_some_and(|&stale| epoch <= stale)
        {
            return Err("CHECKPOINT_STALE_EPOCH");
        }
        if let Some(existing) = self.state.active.get(task_id) {
            if existing.epoch != epoch {
                return Err("CHECKPOINT_STALE_EPOCH");
            }
            return Ok(self.view());
        }
        self.state.active.insert(
            task_id.to_owned(),
            TaskRecord {
                task_id: task_id.to_owned(),
                epoch,
                expected_samples,
                last_played_sample: 0,
                state: CheckpointState::Submitted,
                synthesized: false,
                prefetch_cancelled: false,
                updated_at_ms: now_ms,
            },
        );
        Ok(self.view())
    }

    pub(crate) fn synthesized(&mut self, task_id: &str, epoch: u64, now_ms: u64) -> Result<View> {
        let record = self.active_mut(task_id, epoch)?;
        if record.state != CheckpointState::Submitted {
            return Err("CHECKPOINT_STATE_CONFLICT");
        }
        record.synthesized = true;
        record.updated_at_ms = now_ms;
        Ok(self.view())
    }

    pub(crate) fn sample(
        &mut self,
        task_id: &str,
        epoch: u64,
        sample_offset: u64,
        now_ms: u64,
    ) -> Result<View> {
        let record = self.active_mut(task_id, epoch)?;
        if record.state != CheckpointState::Submitted && record.state != CheckpointState::Playing {
            return Err("CHECKPOINT_STATE_CONFLICT");
        }
        if sample_offset == 0 || sample_offset > record.expected_samples {
            return Err("CHECKPOINT_SAMPLE_INVALID");
        }
        record.last_played_sample = sample_offset;
        record.state = CheckpointState::Playing;
        record.updated_at_ms = now_ms;
        Ok(self.view())
    }

    fn commit_complete(record: &mut TaskRecord, confirmed_samples: u64, now_ms: u64) {
        record.last_played_sample = confirmed_samples;
        record.state = CheckpointState::Complete;
        record.prefetch_cancelled = false;
        record.updated_at_ms = now_ms;
    }

    /// 设备终态回执：仅正采样数与预期一致时提交 Complete；重复回执事务幂等。
    pub(crate) fn device_complete(
        &mut self,
        task_id: &str,
        epoch: u64,
        confirmed_samples: u64,
        now_ms: u64,
    ) -> Result<View> {
        let key = tx_key(task_id, epoch);
        if self.state.committed.contains_key(&key) {
            let record = self.state.active.get(task_id);
            if record.is_some_and(|r| r.epoch == epoch && r.state == CheckpointState::Complete) {
                return Ok(self.view());
            }
            return Err("CHECKPOINT_DUPLICATE_COMMIT");
        }
        let record = self.active_mut(task_id, epoch)?;
        if record.state != CheckpointState::Submitted && record.state != CheckpointState::Playing {
            return Err("CHECKPOINT_STATE_CONFLICT");
        }
        if confirmed_samples == 0 || confirmed_samples > record.expected_samples {
            return Err("CHECKPOINT_SAMPLE_INVALID");
        }
        if confirmed_samples != record.expected_samples {
            record.last_played_sample = confirmed_samples;
            record.state = CheckpointState::Partial;
            record.prefetch_cancelled = true;
            record.updated_at_ms = now_ms;
            return Ok(self.view());
        }
        Self::commit_complete(record, confirmed_samples, now_ms);
        let tx = self.state.next_tx.saturating_add(1);
        self.state.next_tx = tx;
        self.state.committed.insert(key, tx);
        Ok(self.view())
    }

    fn clear(&mut self, task_id: &str, reason: &str, now_ms: u64) {
        if let Some(record) = self.state.active.remove(task_id) {
            self.state.cleared.push(ClearedRecord {
                task_id: record.task_id,
                epoch: record.epoch,
                reason: reason.to_owned(),
                last_played_sample: record.last_played_sample,
                at_ms: now_ms,
            });
        }
    }

    /// 注入四类崩溃点并执行确定性归位；清退、Partial、Unknown 均不得自动续播。
    pub(crate) fn crash(&mut self, task_id: &str, point: CrashPoint, now_ms: u64) -> Result<View> {
        let record = self.active_mut(
            task_id,
            self.state.active.get(task_id).map_or(0, |r| r.epoch),
        )?;
        let epoch = record.epoch;
        match point {
            CrashPoint::PendingSynthesis | CrashPoint::SynthesizedNotPlayed => {
                if record.last_played_sample != 0 {
                    return Err("CHECKPOINT_CRASH_CONFLICT");
                }
                self.clear(task_id, point.as_str_name(), now_ms);
            }
            CrashPoint::AfterFirstSample | CrashPoint::AfterLastSampleBeforeCommit => {
                if record.last_played_sample == 0 {
                    return Err("CHECKPOINT_CRASH_CONFLICT");
                }
                let record = self.active_mut(task_id, epoch)?;
                record.state = if point == CrashPoint::AfterFirstSample {
                    CheckpointState::Partial
                } else {
                    CheckpointState::Unknown
                };
                record.prefetch_cancelled = true;
                record.updated_at_ms = now_ms;
            }
        }
        Ok(self.view())
    }

    /// 重启恢复：清退未出声任务，其余保持 Partial/Unknown 并 immobilize 旧 epoch。
    pub(crate) fn restart(&mut self, now_ms: u64) -> Result<View> {
        let ids: Vec<String> = self.state.active.keys().cloned().collect();
        for id in ids {
            let Some(record) = self.state.active.get(&id) else {
                continue;
            };
            if record.state == CheckpointState::Complete {
                continue;
            }
            let (stale_epoch, last_played, synthesized, expected) = (
                record.epoch,
                record.last_played_sample,
                record.synthesized,
                record.expected_samples,
            );
            self.state.invalidated.insert(id.clone(), stale_epoch);
            if last_played == 0 {
                self.clear(&id, "restart-before-first-sample", now_ms);
            } else {
                let record = self.state.active.get_mut(&id).expect("checked present");
                record.state = if synthesized && last_played >= expected {
                    CheckpointState::Unknown
                } else {
                    CheckpointState::Partial
                };
                record.prefetch_cancelled = true;
                record.updated_at_ms = now_ms;
            }
        }
        self.state.restart_epoch = self.state.restart_epoch.saturating_add(1);
        Ok(self.view())
    }

    /// 未知状态必须由操作员显式处置；未经验证不得升级为 Complete。
    pub(crate) fn resolve_unknown(
        &mut self,
        task_id: &str,
        disposition: UnknownDisposition,
        verified_samples: Option<u64>,
        now_ms: u64,
    ) -> Result<View> {
        let epoch = self
            .state
            .active
            .get(task_id)
            .ok_or("CHECKPOINT_UNKNOWN_TASK")?
            .epoch;
        let (expected_samples, last_played_sample) = {
            let record = self
                .state
                .active
                .get(task_id)
                .ok_or("CHECKPOINT_UNKNOWN_TASK")?;
            if record.state != CheckpointState::Unknown {
                return Err("CHECKPOINT_STATE_CONFLICT");
            }
            (record.expected_samples, record.last_played_sample)
        };
        let key = tx_key(task_id, epoch);
        match disposition {
            UnknownDisposition::ExplicitDiscard => {
                let record = self
                    .state
                    .active
                    .get_mut(task_id)
                    .ok_or("CHECKPOINT_UNKNOWN_TASK")?;
                record.prefetch_cancelled = true;
                record.updated_at_ms = now_ms;
                self.state.dispositions.push(ClearedRecord {
                    task_id: task_id.to_owned(),
                    epoch,
                    reason: "explicit-discard".to_owned(),
                    last_played_sample,
                    at_ms: now_ms,
                });
                self.clear(task_id, "explicit-discard", now_ms);
            }
            UnknownDisposition::ExplicitCompleteAfterVerification => {
                let confirmed = verified_samples.ok_or("CHECKPOINT_VERIFICATION_REQUIRED")?;
                if confirmed != expected_samples {
                    return Err("CHECKPOINT_SAMPLE_INVALID");
                }
                if self.state.committed.contains_key(&key) {
                    return Err("CHECKPOINT_DUPLICATE_COMMIT");
                }
                let record = self
                    .state
                    .active
                    .get_mut(task_id)
                    .ok_or("CHECKPOINT_UNKNOWN_TASK")?;
                Self::commit_complete(record, confirmed, now_ms);
                let tx = self.state.next_tx.saturating_add(1);
                self.state.next_tx = tx;
                self.state.committed.insert(key, tx);
                self.state.dispositions.push(ClearedRecord {
                    task_id: task_id.to_owned(),
                    epoch,
                    reason: "explicit-complete-after-verification".to_owned(),
                    last_played_sample: confirmed,
                    at_ms: now_ms,
                });
            }
        }
        Ok(self.view())
    }

    pub(crate) fn cancel(&mut self, task_id: &str, now_ms: u64) -> Result<View> {
        let record = self
            .state
            .active
            .get_mut(task_id)
            .ok_or("CHECKPOINT_UNKNOWN_TASK")?;
        if record.state == CheckpointState::Complete || record.state == CheckpointState::Unknown {
            return Err("CHECKPOINT_STATE_CONFLICT");
        }
        if record.last_played_sample == 0 {
            self.clear(task_id, "cancelled-before-playback", now_ms);
        } else {
            record.state = CheckpointState::Partial;
            record.prefetch_cancelled = true;
            record.updated_at_ms = now_ms;
        }
        Ok(self.view())
    }

    pub(crate) fn view(&self) -> View {
        View {
            schema_version: SCHEMA_VERSION,
            active: self.state.active.values().cloned().collect(),
            cleared: self.state.cleared.clone(),
            dispositions: self.state.dispositions.clone(),
            committed_tx_count: self.state.committed.len(),
            restart_epoch: self.state.restart_epoch,
        }
    }
}

impl CrashPoint {
    fn as_str_name(self) -> &'static str {
        match self {
            Self::PendingSynthesis => "crash-pending-synthesis",
            Self::SynthesizedNotPlayed => "crash-synthesized-not-played",
            Self::AfterFirstSample => "crash-after-first-sample",
            Self::AfterLastSampleBeforeCommit => "crash-after-last-sample-before-commit",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prepared(id: &str, epoch: u64) -> PlaybackCheckpoint {
        let mut cp = PlaybackCheckpoint::default();
        cp.prepare(id, epoch, 4800, 100).unwrap();
        cp
    }

    #[test]
    fn pending_and_synthesized_crashes_clear_with_zero_played_sample() {
        let mut cp = prepared("t-1", 1);
        cp.crash("t-1", CrashPoint::PendingSynthesis, 110).unwrap();
        assert!(cp.view().active.is_empty());
        assert_eq!(cp.view().cleared.len(), 1);
        assert_eq!(cp.view().cleared[0].last_played_sample, 0);
        assert_eq!(cp.view().committed_tx_count, 0);

        let mut cp = prepared("t-2", 1);
        cp.synthesized("t-2", 1, 105).unwrap();
        cp.crash("t-2", CrashPoint::SynthesizedNotPlayed, 110)
            .unwrap();
        assert!(cp.view().active.is_empty());
        assert_eq!(cp.view().cleared[0].reason, "crash-synthesized-not-played");
    }

    #[test]
    fn first_sample_crash_keeps_partial_position_and_cancels_prefetch() {
        let mut cp = prepared("t-3", 1);
        cp.sample("t-3", 1, 960, 110).unwrap();
        cp.crash("t-3", CrashPoint::AfterFirstSample, 120).unwrap();
        let record = &cp.view().active[0];
        assert_eq!(record.state, CheckpointState::Partial);
        assert_eq!(record.last_played_sample, 960);
        assert!(record.prefetch_cancelled);
        assert_eq!(cp.view().committed_tx_count, 0);
        assert_eq!(
            cp.device_complete("t-3", 1, 4800, 130),
            Err("CHECKPOINT_STATE_CONFLICT")
        );
    }

    #[test]
    fn last_sample_before_commit_crash_marks_unknown_and_requires_disposition() {
        let mut cp = prepared("t-4", 1);
        cp.sample("t-4", 1, 4800, 110).unwrap();
        cp.crash("t-4", CrashPoint::AfterLastSampleBeforeCommit, 120)
            .unwrap();
        let record = &cp.view().active[0];
        assert_eq!(record.state, CheckpointState::Unknown);
        assert_eq!(record.last_played_sample, 4800);
        assert_eq!(
            cp.resolve_unknown(
                "t-4",
                UnknownDisposition::ExplicitCompleteAfterVerification,
                None,
                130
            ),
            Err("CHECKPOINT_VERIFICATION_REQUIRED")
        );
        cp.resolve_unknown(
            "t-4",
            UnknownDisposition::ExplicitCompleteAfterVerification,
            Some(4800),
            140,
        )
        .unwrap();
        assert_eq!(cp.view().committed_tx_count, 1);
        assert_eq!(cp.view().dispositions.len(), 1);
    }

    #[test]
    fn duplicate_device_complete_is_idempotent_and_partial_never_commits() {
        let mut cp = prepared("t-5", 1);
        cp.sample("t-5", 1, 2400, 110).unwrap();
        cp.device_complete("t-5", 1, 2400, 120).unwrap();
        assert_eq!(cp.view().active[0].state, CheckpointState::Partial);
        assert_eq!(cp.view().committed_tx_count, 0);
        assert_eq!(
            cp.device_complete("t-5", 1, 4800, 125),
            Err("CHECKPOINT_STATE_CONFLICT")
        );

        let mut cp = prepared("t-6", 1);
        cp.device_complete("t-6", 1, 4800, 130).unwrap();
        cp.device_complete("t-6", 1, 4800, 131).unwrap();
        assert_eq!(cp.view().committed_tx_count, 1);
    }

    #[test]
    fn restart_invalidates_stale_epoch_and_preserves_disposition_audit() {
        let mut cp = prepared("t-7", 3);
        cp.synthesized("t-7", 3, 105).unwrap();
        cp.sample("t-7", 3, 4800, 110).unwrap();
        cp.restart(120).unwrap();
        assert_eq!(cp.view().restart_epoch, 1);
        assert_eq!(cp.view().active[0].state, CheckpointState::Unknown);
        assert_eq!(
            cp.sample("t-7", 3, 4800, 130),
            Err("CHECKPOINT_STALE_EPOCH")
        );
        cp.resolve_unknown("t-7", UnknownDisposition::ExplicitDiscard, None, 140)
            .unwrap();
        assert!(cp.view().active.is_empty());
        assert_eq!(cp.view().dispositions.len(), 1);
        assert_eq!(cp.view().committed_tx_count, 0);
    }

    #[test]
    fn persisted_state_roundtrip_rejects_unknown_version() {
        let mut cp = prepared("t-8", 1);
        cp.device_complete("t-8", 1, 4800, 110).unwrap();
        let value = cp.persist().unwrap();
        let reopened = PlaybackCheckpoint::open(Some(value)).unwrap();
        assert_eq!(reopened.view().committed_tx_count, 1);
        assert_eq!(
            PlaybackCheckpoint::open(Some(serde_json::json!({ "schema_version": 99 }))),
            Err("CHECKPOINT_STATE_INCOMPATIBLE")
        );
    }
}
