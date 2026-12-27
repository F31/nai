//! V6.1 S01 无人值守边界：启动前五项校验、独立硬截止与媒体租约、故障注入静音与延迟记账、
//! 恢复重检与显式重新武装、无响应与预算预设出口。
//!
//! 纯 Rust 状态机；时钟由调用方注入，静音判定不读取 UI、数据库或模型端口。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(crate) type Result<T> = std::result::Result<T, &'static str>;

pub(crate) const SCHEMA_VERSION: u32 = 1;
pub(crate) const MAX_HISTORY: usize = 64;

pub(crate) const DEFAULT_MEDIA_LEASE_MS: u64 = 2_000;
pub(crate) const DEFAULT_FAULT_GRACE_MS: u64 = 1_500;
pub(crate) const DEFAULT_HUMAN_EXCEPTION_TIMEOUT_MS: u64 = 30_000;
pub(crate) const DEFAULT_CALL_CAP: u64 = 200;

// 注意：预检键名使用 `authorized` 而非 `authorization`：storage 的
// `validate_no_plaintext_secrets` 会把任何非空的 `authorization` 键当成明文密钥拒绝写入
// （`SAFETY_IO`），导致真实宿主上带预检报告的持久化全部失败。阻断码仍为
// `SAFETY_AUTHORIZATION_REQUIRED`。
pub(crate) const PREFLIGHT_ITEMS: [&str; 5] =
    ["clock", "route", "authorized", "content", "call-cap"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum FaultKind {
    ClockStopped,
    ModelHung,
    DatabaseLocked,
    MediaLost,
    NoResponse,
}

impl FaultKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ClockStopped => "clock-stopped",
            Self::ModelHung => "model-hung",
            Self::DatabaseLocked => "database-locked",
            Self::MediaLost => "media-lost",
            Self::NoResponse => "no-response",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum FallbackAction {
    Skip,
    Fallback,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum OutputState {
    #[default]
    Muted,
    Armed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum RecoveryState {
    #[default]
    Clear,
    Required,
    Verified,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum LifecycleState {
    Running,
    Ended,
    HardDeadline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum CallKind {
    Single,
    Batch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum CallStatus {
    Pending,
    Completed,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SafetyPolicy {
    pub(crate) media_lease_ms: u64,
    pub(crate) fault_grace_ms: u64,
    pub(crate) human_exception_timeout_ms: u64,
    pub(crate) call_cap: u64,
    pub(crate) on_timeout: FallbackAction,
    pub(crate) on_budget_exhausted: FallbackAction,
    pub(crate) batch_authorized: bool,
}

impl Default for SafetyPolicy {
    fn default() -> Self {
        Self {
            media_lease_ms: DEFAULT_MEDIA_LEASE_MS,
            fault_grace_ms: DEFAULT_FAULT_GRACE_MS,
            human_exception_timeout_ms: DEFAULT_HUMAN_EXCEPTION_TIMEOUT_MS,
            call_cap: DEFAULT_CALL_CAP,
            on_timeout: FallbackAction::Skip,
            on_budget_exhausted: FallbackAction::Fallback,
            batch_authorized: false,
        }
    }
}

impl SafetyPolicy {
    fn validate(&self) -> Result<()> {
        if self.media_lease_ms == 0
            || self.fault_grace_ms == 0
            || self.human_exception_timeout_ms == 0
            || self.call_cap == 0
        {
            return Err("SAFETY_POLICY_INVALID");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PreflightInput {
    pub(crate) clock_valid: bool,
    pub(crate) route_ready: bool,
    pub(crate) authorized: bool,
    pub(crate) content_available: bool,
    pub(crate) call_cap_remaining: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PreflightReport {
    pub(crate) checked_at_ms: u64,
    pub(crate) passed: BTreeMap<String, bool>,
    pub(crate) blocked: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct SessionRecord {
    session_id: String,
    policy: SafetyPolicy,
    started_at_ms: u64,
    hard_deadline_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct ActiveFault {
    kind: FaultKind,
    due_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SilenceRecord {
    pub(crate) cause: String,
    pub(crate) due_at_ms: u64,
    pub(crate) applied_at_ms: u64,
    pub(crate) latency_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PendingException {
    pub(crate) opened_at_ms: u64,
    pub(crate) deadline_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OutcomeRecord {
    pub(crate) trigger: String,
    pub(crate) action: FallbackAction,
    pub(crate) at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CallRecord {
    pub(crate) call_id: u64,
    pub(crate) purpose: String,
    pub(crate) kind: CallKind,
    pub(crate) status: CallStatus,
    pub(crate) known_cost_micros: Option<u64>,
    pub(crate) opened_at_ms: u64,
    pub(crate) finished_at_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Persisted {
    schema_version: u32,
    session: Option<SessionRecord>,
    lifecycle: Option<LifecycleState>,
    preflight: Option<PreflightReport>,
    lease_expires_at_ms: Option<u64>,
    lease_epoch: u64,
    output: OutputState,
    recovery: RecoveryState,
    active_fault: Option<ActiveFault>,
    silences: Vec<SilenceRecord>,
    pending_exception: Option<PendingException>,
    outcomes: Vec<OutcomeRecord>,
    calls: Vec<CallRecord>,
    calls_used: u64,
    calls_failed: u64,
    calls_unknown_cost: u64,
    next_call_id: u64,
    last_tick_ms: u64,
}

impl Default for Persisted {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            session: None,
            lifecycle: None,
            preflight: None,
            lease_expires_at_ms: None,
            lease_epoch: 0,
            output: OutputState::Muted,
            recovery: RecoveryState::Clear,
            active_fault: None,
            silences: Vec::new(),
            pending_exception: None,
            outcomes: Vec::new(),
            calls: Vec::new(),
            calls_used: 0,
            calls_failed: 0,
            calls_unknown_cost: 0,
            next_call_id: 0,
            last_tick_ms: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct View {
    pub(crate) schema_version: u32,
    pub(crate) lifecycle: Option<LifecycleState>,
    pub(crate) session_id: Option<String>,
    pub(crate) policy: Option<SafetyPolicy>,
    pub(crate) started_at_ms: Option<u64>,
    pub(crate) hard_deadline_at_ms: Option<u64>,
    pub(crate) preflight: Option<PreflightReport>,
    pub(crate) output: OutputState,
    pub(crate) lease_expires_at_ms: Option<u64>,
    pub(crate) lease_epoch: u64,
    pub(crate) recovery: RecoveryState,
    pub(crate) active_fault: Option<FaultKind>,
    pub(crate) silences: Vec<SilenceRecord>,
    pub(crate) max_silence_latency_ms: u64,
    pub(crate) pending_exception: Option<PendingException>,
    pub(crate) outcomes: Vec<OutcomeRecord>,
    pub(crate) last_outcome: Option<OutcomeRecord>,
    pub(crate) calls_used: u64,
    pub(crate) calls_failed: u64,
    pub(crate) calls_unknown_cost: u64,
    pub(crate) calls: Vec<CallRecord>,
    pub(crate) batch_authorized: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct UnattendedSafety {
    state: Persisted,
}

fn blocker_codes(input: &PreflightInput) -> Vec<&'static str> {
    PREFLIGHT_ITEMS
        .iter()
        .filter(|item| !item_passed(input, item))
        .map(|item| blocker_code(item))
        .collect()
}

fn item_passed(input: &PreflightInput, item: &str) -> bool {
    match item {
        "clock" => input.clock_valid,
        "route" => input.route_ready,
        "authorized" => input.authorized,
        "content" => input.content_available,
        "call-cap" => input.call_cap_remaining > 0,
        _ => false,
    }
}

fn blocker_code(item: &str) -> &'static str {
    match item {
        "clock" => "SAFETY_CLOCK_INVALID",
        "route" => "SAFETY_ROUTE_UNAVAILABLE",
        "authorized" => "SAFETY_AUTHORIZATION_REQUIRED",
        "content" => "SAFETY_CONTENT_UNAVAILABLE",
        "call-cap" => "SAFETY_CALL_CAP_EXHAUSTED",
        _ => "SAFETY_PREFLIGHT_INVALID",
    }
}

fn evaluate_preflight(input: &PreflightInput, now_ms: u64) -> PreflightReport {
    let mut passed = BTreeMap::new();
    let mut blocked = Vec::new();
    for item in PREFLIGHT_ITEMS {
        let ok = item_passed(input, item);
        passed.insert(item.to_owned(), ok);
        if !ok {
            blocked.push(blocker_code(item).to_owned());
        }
    }
    PreflightReport {
        checked_at_ms: now_ms,
        passed,
        blocked,
    }
}

impl UnattendedSafety {
    pub(crate) fn open(value: Option<serde_json::Value>) -> Result<Self> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        let state: Persisted =
            serde_json::from_value(value).map_err(|_| "SAFETY_STATE_INCOMPATIBLE")?;
        if state.schema_version != SCHEMA_VERSION {
            return Err("SAFETY_STATE_INCOMPATIBLE");
        }
        Ok(Self { state })
    }

    pub(crate) fn persist(&self) -> Result<serde_json::Value> {
        serde_json::to_value(&self.state).map_err(|_| "SAFETY_IO")
    }

    pub(crate) fn view(&self) -> View {
        let session = self.state.session.as_ref();
        let last_outcome = self.state.outcomes.last().cloned();
        let max_silence_latency_ms = self
            .state
            .silences
            .iter()
            .map(|record| record.latency_ms)
            .max()
            .unwrap_or(0);
        View {
            schema_version: self.state.schema_version,
            lifecycle: self.state.lifecycle,
            session_id: session.map(|s| s.session_id.clone()),
            policy: session.map(|s| s.policy.clone()),
            started_at_ms: session.map(|s| s.started_at_ms),
            hard_deadline_at_ms: session.map(|s| s.hard_deadline_at_ms),
            preflight: self.state.preflight.clone(),
            output: self.state.output,
            lease_expires_at_ms: self.state.lease_expires_at_ms,
            lease_epoch: self.state.lease_epoch,
            recovery: self.state.recovery,
            active_fault: self.state.active_fault.as_ref().map(|fault| fault.kind),
            silences: self.state.silences.clone(),
            max_silence_latency_ms,
            pending_exception: self.state.pending_exception.clone(),
            outcomes: self.state.outcomes.clone(),
            last_outcome,
            calls_used: self.state.calls_used,
            calls_failed: self.state.calls_failed,
            calls_unknown_cost: self.state.calls_unknown_cost,
            calls: self.state.calls.clone(),
            batch_authorized: session.is_some_and(|s| s.policy.batch_authorized),
        }
    }

    fn require_running(&self) -> Result<()> {
        match self.state.lifecycle {
            Some(LifecycleState::Running) => Ok(()),
            Some(LifecycleState::HardDeadline) => Err("SAFETY_HARD_DEADLINE_REACHED"),
            Some(LifecycleState::Ended) => Err("SAFETY_SESSION_ENDED"),
            None => Err("SAFETY_SESSION_NOT_RUNNING"),
        }
    }

    fn require_clock(&self, now_ms: u64) -> Result<()> {
        if now_ms < self.state.last_tick_ms {
            return Err("SAFETY_CLOCK_REGRESSION");
        }
        Ok(())
    }

    fn session(&self) -> Result<SessionRecord> {
        self.state
            .session
            .clone()
            .ok_or("SAFETY_SESSION_NOT_RUNNING")
    }

    fn push_silence(&mut self, cause: &str, due_at_ms: u64, applied_at_ms: u64) {
        let applied_at_ms = applied_at_ms.max(due_at_ms);
        let latency_ms = applied_at_ms.saturating_sub(due_at_ms);
        self.state.silences.push(SilenceRecord {
            cause: cause.to_owned(),
            due_at_ms,
            applied_at_ms,
            latency_ms,
        });
        if self.state.silences.len() > MAX_HISTORY {
            let overflow = self.state.silences.len() - MAX_HISTORY;
            self.state.silences.drain(..overflow);
        }
        self.state.output = OutputState::Muted;
        self.state.recovery = RecoveryState::Required;
        self.state.lease_expires_at_ms = None;
    }

    fn record_outcome(&mut self, trigger: &str, action: FallbackAction, now_ms: u64) {
        if trigger == "budget-exhausted"
            && self
                .state
                .outcomes
                .last()
                .is_some_and(|outcome| outcome.trigger == "budget-exhausted")
        {
            return;
        }
        self.state.outcomes.push(OutcomeRecord {
            trigger: trigger.to_owned(),
            action,
            at_ms: now_ms,
        });
        if self.state.outcomes.len() > MAX_HISTORY {
            let overflow = self.state.outcomes.len() - MAX_HISTORY;
            self.state.outcomes.drain(..overflow);
        }
    }

    fn apply_hard_deadline(&mut self, now_ms: u64) {
        if self.state.lifecycle == Some(LifecycleState::HardDeadline) {
            return;
        }
        let Some(due_at_ms) = self.state.session.as_ref().map(|s| s.hard_deadline_at_ms) else {
            return;
        };
        self.state.active_fault = None;
        self.state.pending_exception = None;
        if self.state.output == OutputState::Armed || self.state.recovery != RecoveryState::Required
        {
            self.push_silence("hard-deadline", due_at_ms, now_ms);
        }
        self.record_outcome("hard-deadline", FallbackAction::End, now_ms);
        self.state.lifecycle = Some(LifecycleState::HardDeadline);
        self.state.lease_expires_at_ms = None;
    }

    /// 启动会话：五项预检任一不通过即拒绝且不进入运行态。
    pub(crate) fn begin_session(
        &mut self,
        session_id: &str,
        policy: SafetyPolicy,
        hard_deadline_ms: u64,
        preflight: PreflightInput,
        now_ms: u64,
    ) -> Result<View> {
        if session_id.trim().is_empty() || session_id.chars().count() > 160 {
            return Err("SAFETY_SESSION_ID_INVALID");
        }
        policy.validate()?;
        if self.state.lifecycle == Some(LifecycleState::Running) {
            return Err("SAFETY_SESSION_ACTIVE");
        }
        if now_ms == 0 {
            return Err("SAFETY_CLOCK_INVALID");
        }
        if hard_deadline_ms <= now_ms {
            return Err("SAFETY_DEADLINE_INVALID");
        }
        let report = evaluate_preflight(&preflight, now_ms);
        let blockers = blocker_codes(&preflight);
        self.state.preflight = Some(report);
        if let Some(code) = blockers.first() {
            return Err(code);
        }
        let lease_expires_at_ms = now_ms.saturating_add(policy.media_lease_ms);
        self.state.session = Some(SessionRecord {
            session_id: session_id.trim().to_owned(),
            policy,
            started_at_ms: now_ms,
            hard_deadline_at_ms: hard_deadline_ms,
        });
        self.state.lifecycle = Some(LifecycleState::Running);
        self.state.lease_expires_at_ms = Some(lease_expires_at_ms);
        self.state.lease_epoch = self.state.lease_epoch.saturating_add(1);
        self.state.output = OutputState::Muted;
        self.state.recovery = RecoveryState::Clear;
        self.state.active_fault = None;
        self.state.pending_exception = None;
        self.state.silences.clear();
        self.state.outcomes.clear();
        self.state.calls.clear();
        self.state.calls_used = 0;
        self.state.calls_failed = 0;
        self.state.calls_unknown_cost = 0;
        self.state.next_call_id = 0;
        self.state.last_tick_ms = now_ms;
        Ok(self.view())
    }

    /// 显式武装公开输出；静音后必须先通过 `recover`，且每次武装递增 epoch。
    pub(crate) fn arm_public_output(
        &mut self,
        verification: PreflightInput,
        now_ms: u64,
    ) -> Result<View> {
        self.require_running()?;
        self.require_clock(now_ms)?;
        let session = self.session()?;
        if now_ms >= session.hard_deadline_at_ms {
            self.apply_hard_deadline(now_ms);
            return Err("SAFETY_HARD_DEADLINE_REACHED");
        }
        if self.state.recovery == RecoveryState::Required {
            return Err("SAFETY_RECOVERY_REQUIRED");
        }
        let report = evaluate_preflight(&verification, now_ms);
        let blockers = blocker_codes(&verification);
        self.state.preflight = Some(report);
        if let Some(code) = blockers.first() {
            return Err(code);
        }
        self.state.output = OutputState::Armed;
        self.state.recovery = RecoveryState::Clear;
        self.state.lease_expires_at_ms = Some(now_ms.saturating_add(session.policy.media_lease_ms));
        self.state.lease_epoch = self.state.lease_epoch.saturating_add(1);
        self.state.last_tick_ms = now_ms;
        Ok(self.view())
    }

    /// 心跳仅在租约尚未到期时续期；到期后不静默续命，交由静音路径处理。
    pub(crate) fn heartbeat(&mut self, now_ms: u64) -> Result<View> {
        self.require_running()?;
        self.require_clock(now_ms)?;
        let session = self.session()?;
        if now_ms >= session.hard_deadline_at_ms {
            self.apply_hard_deadline(now_ms);
            return Err("SAFETY_HARD_DEADLINE_REACHED");
        }
        if self.state.output == OutputState::Armed {
            let due = self
                .state
                .lease_expires_at_ms
                .ok_or("SAFETY_LEASE_INVALID")?;
            if now_ms >= due {
                self.push_silence("media-lease-expired", due, now_ms);
                self.state.last_tick_ms = now_ms;
                return Err("SAFETY_LEASE_EXPIRED");
            }
            self.state.lease_expires_at_ms =
                Some(now_ms.saturating_add(session.policy.media_lease_ms));
        }
        self.state.last_tick_ms = now_ms;
        Ok(self.view())
    }

    /// 注入故障；同一时刻已有更早到期故障时保留最早到期时刻。
    pub(crate) fn report_fault(&mut self, kind: FaultKind, now_ms: u64) -> Result<View> {
        self.require_running()?;
        self.require_clock(now_ms)?;
        let session = self.session()?;
        if now_ms >= session.hard_deadline_at_ms {
            self.apply_hard_deadline(now_ms);
            return Err("SAFETY_HARD_DEADLINE_REACHED");
        }
        let due_at_ms = now_ms.saturating_add(session.policy.fault_grace_ms);
        self.state.active_fault = Some(match self.state.active_fault.take() {
            Some(existing) => ActiveFault {
                kind: existing.kind,
                due_at_ms: existing.due_at_ms.min(due_at_ms),
            },
            None => ActiveFault { kind, due_at_ms },
        });
        self.state.last_tick_ms = now_ms;
        Ok(self.view())
    }

    /// 发起人工例外等待；同一时刻只允许一笔待决例外。
    pub(crate) fn open_human_exception(&mut self, now_ms: u64) -> Result<View> {
        self.require_running()?;
        self.require_clock(now_ms)?;
        let session = self.session()?;
        if now_ms >= session.hard_deadline_at_ms {
            self.apply_hard_deadline(now_ms);
            return Err("SAFETY_HARD_DEADLINE_REACHED");
        }
        if self.state.pending_exception.is_some() {
            return Err("SAFETY_EXCEPTION_PENDING");
        }
        self.state.pending_exception = Some(PendingException {
            opened_at_ms: now_ms,
            deadline_at_ms: now_ms.saturating_add(session.policy.human_exception_timeout_ms),
        });
        self.state.last_tick_ms = now_ms;
        Ok(self.view())
    }

    /// 推进时钟：按硬截止、租约到期、故障到期、人工例外到期的固定顺序处理。
    pub(crate) fn tick(&mut self, now_ms: u64) -> Result<View> {
        self.require_running()?;
        self.require_clock(now_ms)?;
        let session = self.session()?;
        self.state.last_tick_ms = now_ms;
        if now_ms >= session.hard_deadline_at_ms {
            self.apply_hard_deadline(now_ms);
            return Ok(self.view());
        }
        if self.state.output == OutputState::Armed
            && let Some(due) = self.state.lease_expires_at_ms
            && now_ms >= due
        {
            self.push_silence("media-lease-expired", due, now_ms);
        }
        let due_fault = self
            .state
            .active_fault
            .as_ref()
            .filter(|fault| now_ms >= fault.due_at_ms)
            .map(|fault| (fault.kind, fault.due_at_ms));
        if let Some((kind, due_at_ms)) = due_fault {
            self.state.active_fault = None;
            self.push_silence(kind.as_str(), due_at_ms, now_ms);
        }
        if let Some(pending) = self.state.pending_exception.clone()
            && now_ms >= pending.deadline_at_ms
        {
            self.state.pending_exception = None;
            let action = session.policy.on_timeout;
            self.record_outcome("human-exception-timeout", action, now_ms);
            if action == FallbackAction::End {
                self.push_silence("no-response-end", pending.deadline_at_ms, now_ms);
                self.state.lifecycle = Some(LifecycleState::Ended);
            }
        }
        Ok(self.view())
    }

    /// 静音后重新核验全部前提与 epoch；通过后仍保持静音，仅置为可显式武装。
    pub(crate) fn recover(
        &mut self,
        verification: PreflightInput,
        epoch: u64,
        now_ms: u64,
    ) -> Result<View> {
        self.require_running()?;
        self.require_clock(now_ms)?;
        let session = self.session()?;
        if now_ms >= session.hard_deadline_at_ms {
            self.apply_hard_deadline(now_ms);
            return Err("SAFETY_HARD_DEADLINE_REACHED");
        }
        if epoch != self.state.lease_epoch {
            return Err("SAFETY_EPOCH_MISMATCH");
        }
        if self.state.recovery != RecoveryState::Required {
            return Err("SAFETY_RECOVERY_NOT_REQUIRED");
        }
        let report = evaluate_preflight(&verification, now_ms);
        let blockers = blocker_codes(&verification);
        self.state.preflight = Some(report);
        if let Some(code) = blockers.first() {
            return Err(code);
        }
        self.state.recovery = RecoveryState::Verified;
        self.state.active_fault = None;
        self.state.lease_expires_at_ms = Some(now_ms.saturating_add(session.policy.media_lease_ms));
        self.state.lease_epoch = self.state.lease_epoch.saturating_add(1);
        self.state.last_tick_ms = now_ms;
        Ok(self.view())
    }

    /// 申请一次调用预算；批量须本场授权，付费重试一律拒绝，耗尽按预设出口处理。
    pub(crate) fn spend_call(
        &mut self,
        purpose: &str,
        kind: CallKind,
        retry_of: Option<u64>,
        now_ms: u64,
    ) -> Result<u64> {
        self.require_running()?;
        self.require_clock(now_ms)?;
        let session = self.session()?;
        if now_ms >= session.hard_deadline_at_ms {
            self.apply_hard_deadline(now_ms);
            return Err("SAFETY_HARD_DEADLINE_REACHED");
        }
        if purpose.trim().is_empty() || purpose.chars().count() > 120 {
            return Err("SAFETY_CALL_INVALID");
        }
        if retry_of.is_some() {
            return Err("SAFETY_PAID_RETRY_FORBIDDEN");
        }
        if kind == CallKind::Batch && !session.policy.batch_authorized {
            return Err("SAFETY_BATCH_NOT_AUTHORIZED");
        }
        if self.state.calls_used >= session.policy.call_cap {
            let action = session.policy.on_budget_exhausted;
            self.record_outcome("budget-exhausted", action, now_ms);
            if action == FallbackAction::End {
                self.push_silence("budget-exhausted-end", now_ms, now_ms);
                self.state.lifecycle = Some(LifecycleState::Ended);
            }
            self.state.last_tick_ms = now_ms;
            return Err("SAFETY_BUDGET_EXHAUSTED");
        }
        let call_id = self.state.next_call_id.saturating_add(1);
        self.state.next_call_id = call_id;
        self.state.calls_used = self.state.calls_used.saturating_add(1);
        self.state.calls.push(CallRecord {
            call_id,
            purpose: purpose.trim().to_owned(),
            kind,
            status: CallStatus::Pending,
            known_cost_micros: None,
            opened_at_ms: now_ms,
            finished_at_ms: None,
        });
        if self.state.calls.len() > MAX_HISTORY {
            let overflow = self.state.calls.len() - MAX_HISTORY;
            self.state.calls.drain(..overflow);
        }
        self.state.last_tick_ms = now_ms;
        Ok(call_id)
    }

    /// 归集调用结果：分别累计失败次数与未知费用调用次数。
    pub(crate) fn finish_call(
        &mut self,
        call_id: u64,
        status: CallStatus,
        known_cost_micros: Option<u64>,
        now_ms: u64,
    ) -> Result<View> {
        self.require_running()?;
        self.require_clock(now_ms)?;
        if status == CallStatus::Pending {
            return Err("SAFETY_CALL_STATUS_INVALID");
        }
        let Some(record) = self
            .state
            .calls
            .iter_mut()
            .find(|record| record.call_id == call_id)
        else {
            return Err("SAFETY_CALL_UNKNOWN");
        };
        if record.status != CallStatus::Pending {
            return Err("SAFETY_CALL_ALREADY_FINISHED");
        }
        record.status = status;
        record.known_cost_micros = known_cost_micros;
        record.finished_at_ms = Some(now_ms);
        if status == CallStatus::Failed {
            self.state.calls_failed = self.state.calls_failed.saturating_add(1);
        }
        if known_cost_micros.is_none() {
            self.state.calls_unknown_cost = self.state.calls_unknown_cost.saturating_add(1);
        }
        self.state.last_tick_ms = now_ms;
        Ok(self.view())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> PreflightInput {
        PreflightInput {
            clock_valid: true,
            route_ready: true,
            authorized: true,
            content_available: true,
            call_cap_remaining: 10,
        }
    }

    fn policy() -> SafetyPolicy {
        SafetyPolicy {
            media_lease_ms: 1_000,
            fault_grace_ms: 500,
            human_exception_timeout_ms: 2_000,
            call_cap: 2,
            on_timeout: FallbackAction::Skip,
            on_budget_exhausted: FallbackAction::Fallback,
            batch_authorized: false,
        }
    }

    fn running() -> UnattendedSafety {
        let mut safety = UnattendedSafety::default();
        safety
            .begin_session("session-1", policy(), 10_000, ready(), 100)
            .unwrap();
        safety.arm_public_output(ready(), 100).unwrap();
        safety
    }

    #[test]
    fn preflight_rejects_each_missing_prerequisite_and_never_partially_starts() {
        let cases: [(&str, PreflightInput); 5] = [
            (
                "SAFETY_CLOCK_INVALID",
                PreflightInput {
                    clock_valid: false,
                    ..ready()
                },
            ),
            (
                "SAFETY_ROUTE_UNAVAILABLE",
                PreflightInput {
                    route_ready: false,
                    ..ready()
                },
            ),
            (
                "SAFETY_AUTHORIZATION_REQUIRED",
                PreflightInput {
                    authorized: false,
                    ..ready()
                },
            ),
            (
                "SAFETY_CONTENT_UNAVAILABLE",
                PreflightInput {
                    content_available: false,
                    ..ready()
                },
            ),
            (
                "SAFETY_CALL_CAP_EXHAUSTED",
                PreflightInput {
                    call_cap_remaining: 0,
                    ..ready()
                },
            ),
        ];
        for (code, input) in cases {
            let mut safety = UnattendedSafety::default();
            assert_eq!(
                safety.begin_session("session-1", policy(), 10_000, input, 100),
                Err(code)
            );
            let view = safety.view();
            assert_eq!(view.lifecycle, None);
            assert_eq!(view.output, OutputState::Muted);
            assert_eq!(view.preflight.unwrap().blocked, vec![code.to_owned()]);
            assert_eq!(
                safety.arm_public_output(ready(), 100),
                Err("SAFETY_SESSION_NOT_RUNNING")
            );
        }
        let mut safety = UnattendedSafety::default();
        assert_eq!(
            safety.begin_session("session-1", policy(), 100, ready(), 100),
            Err("SAFETY_DEADLINE_INVALID")
        );
        assert_eq!(
            safety.begin_session(
                "session-1",
                SafetyPolicy {
                    media_lease_ms: 0,
                    ..policy()
                },
                10_000,
                ready(),
                100
            ),
            Err("SAFETY_POLICY_INVALID")
        );
        let view = safety
            .begin_session("session-1", policy(), 10_000, ready(), 100)
            .unwrap();
        assert_eq!(view.lifecycle, Some(LifecycleState::Running));
        assert_eq!(view.output, OutputState::Muted);
        assert_eq!(view.preflight.as_ref().unwrap().blocked.len(), 0);
        assert_eq!(
            view.preflight.as_ref().unwrap().passed.len(),
            PREFLIGHT_ITEMS.len()
        );
    }

    #[test]
    fn hard_deadline_silences_and_is_terminal_without_any_external_port() {
        let mut safety = running();
        let view = safety.tick(10_500).unwrap();
        assert_eq!(view.lifecycle, Some(LifecycleState::HardDeadline));
        assert_eq!(view.output, OutputState::Muted);
        assert_eq!(view.silences.len(), 1);
        let record = view.silences[0].clone();
        assert_eq!(record.cause, "hard-deadline");
        assert_eq!(record.due_at_ms, 10_000);
        assert_eq!(record.applied_at_ms, 10_500);
        assert_eq!(record.latency_ms, 500);
        assert_eq!(view.max_silence_latency_ms, 500);
        assert_eq!(view.last_outcome.unwrap().action, FallbackAction::End);
        assert_eq!(
            safety.recover(ready(), view.lease_epoch, 10_600),
            Err("SAFETY_HARD_DEADLINE_REACHED")
        );
        assert_eq!(
            safety.arm_public_output(ready(), 10_700),
            Err("SAFETY_HARD_DEADLINE_REACHED")
        );
        assert_eq!(
            safety.heartbeat(10_800),
            Err("SAFETY_HARD_DEADLINE_REACHED")
        );
        assert_eq!(safety.view().silences.len(), 1);
        // 终态后可以显式开启新会话。
        let next = safety
            .begin_session("session-2", policy(), 30_000, ready(), 20_000)
            .unwrap();
        assert_eq!(next.lifecycle, Some(LifecycleState::Running));
        assert_eq!(next.output, OutputState::Muted);
        assert_eq!(next.silences.len(), 0);
    }

    #[test]
    fn media_lease_expiry_silences_and_recovery_never_auto_resumes_public_output() {
        let mut safety = running();
        // 心跳在租约内可续期。
        safety.heartbeat(900).unwrap();
        assert_eq!(safety.view().output, OutputState::Armed);
        assert_eq!(safety.view().lease_expires_at_ms, Some(1_900));
        let view = safety.tick(2_000).unwrap();
        assert_eq!(view.output, OutputState::Muted);
        assert_eq!(view.recovery, RecoveryState::Required);
        assert_eq!(view.silences.len(), 1);
        assert_eq!(view.silences[0].cause, "media-lease-expired");
        assert_eq!(view.silences[0].due_at_ms, 1_900);
        assert_eq!(view.silences[0].latency_ms, 100);
        assert_eq!(
            safety.arm_public_output(ready(), 2_100),
            Err("SAFETY_RECOVERY_REQUIRED")
        );
        // 旧 epoch 与缺项恢复均被拒绝。
        let stale_epoch = view.lease_epoch.saturating_sub(1);
        assert_eq!(
            safety.recover(ready(), stale_epoch, 2_200),
            Err("SAFETY_EPOCH_MISMATCH")
        );
        assert_eq!(
            safety.recover(
                PreflightInput {
                    route_ready: false,
                    ..ready()
                },
                view.lease_epoch,
                2_300
            ),
            Err("SAFETY_ROUTE_UNAVAILABLE")
        );
        assert_eq!(safety.view().recovery, RecoveryState::Required);
        let recovered = safety.recover(ready(), view.lease_epoch, 2_400).unwrap();
        assert_eq!(recovered.recovery, RecoveryState::Verified);
        assert_eq!(recovered.output, OutputState::Muted);
        assert!(recovered.lease_epoch > view.lease_epoch);
        // 核验后时钟推进不会自动出声。
        let ticked = safety.tick(2_500).unwrap();
        assert_eq!(ticked.output, OutputState::Muted);
        assert_eq!(ticked.recovery, RecoveryState::Verified);
        let rearmed = safety.arm_public_output(ready(), 2_600).unwrap();
        assert_eq!(rearmed.output, OutputState::Armed);
        assert_eq!(rearmed.recovery, RecoveryState::Clear);
        assert_eq!(rearmed.lease_expires_at_ms, Some(3_600));
    }

    #[test]
    fn injected_faults_silence_at_grace_deadline_and_record_latency() {
        let cases = [
            (FaultKind::ClockStopped, "clock-stopped"),
            (FaultKind::ModelHung, "model-hung"),
            (FaultKind::DatabaseLocked, "database-locked"),
            (FaultKind::MediaLost, "media-lost"),
            (FaultKind::NoResponse, "no-response"),
        ];
        for (kind, cause) in cases {
            let mut safety = running();
            safety.heartbeat(600).unwrap();
            safety.report_fault(kind, 1_000).unwrap();
            let before = safety.tick(1_499).unwrap();
            assert_eq!(before.output, OutputState::Armed);
            assert!(before.silences.is_empty());
            let after = safety.tick(1_500).unwrap();
            assert_eq!(after.output, OutputState::Muted);
            assert_eq!(after.recovery, RecoveryState::Required);
            assert_eq!(after.silences.len(), 1);
            assert_eq!(after.silences[0].cause, cause);
            assert_eq!(after.silences[0].due_at_ms, 1_500);
            assert_eq!(after.silences[0].applied_at_ms, 1_500);
            assert_eq!(after.silences[0].latency_ms, 0);
            let late = safety.tick(1_750).unwrap();
            assert_eq!(late.silences.len(), 1);
        }
        // 更早到期的故障优先，重复报告不重复静音。
        let mut safety = running();
        safety.heartbeat(1_000).unwrap();
        safety.report_fault(FaultKind::ModelHung, 1_000).unwrap();
        safety
            .report_fault(FaultKind::DatabaseLocked, 1_100)
            .unwrap();
        let view = safety.tick(1_600).unwrap();
        assert_eq!(view.silences.len(), 1);
        assert_eq!(view.silences[0].cause, "model-hung");
    }

    #[test]
    fn fault_while_muted_still_blocks_arming_until_recovered() {
        let mut safety = UnattendedSafety::default();
        safety
            .begin_session("session-1", policy(), 10_000, ready(), 100)
            .unwrap();
        safety.report_fault(FaultKind::ModelHung, 200).unwrap();
        let view = safety.tick(700).unwrap();
        assert_eq!(view.output, OutputState::Muted);
        assert_eq!(view.recovery, RecoveryState::Required);
        assert_eq!(
            safety.arm_public_output(ready(), 750),
            Err("SAFETY_RECOVERY_REQUIRED")
        );
    }

    #[test]
    fn human_exception_timeout_applies_preset_and_never_waits_forever() {
        let mut safety = UnattendedSafety::default();
        safety
            .begin_session(
                "session-1",
                SafetyPolicy {
                    media_lease_ms: 10_000,
                    ..policy()
                },
                30_000,
                ready(),
                100,
            )
            .unwrap();
        safety.arm_public_output(ready(), 100).unwrap();
        safety.open_human_exception(1_000).unwrap();
        assert_eq!(
            safety.open_human_exception(1_100),
            Err("SAFETY_EXCEPTION_PENDING")
        );
        let pending = safety.tick(2_999).unwrap();
        assert!(pending.pending_exception.is_some());
        assert!(pending.outcomes.is_empty());
        let resolved = safety.tick(3_000).unwrap();
        assert!(resolved.pending_exception.is_none());
        let outcome = resolved.last_outcome.unwrap();
        assert_eq!(outcome.trigger, "human-exception-timeout");
        assert_eq!(outcome.action, FallbackAction::Skip);
        assert_eq!(resolved.lifecycle, Some(LifecycleState::Running));
        assert_eq!(resolved.output, OutputState::Armed);

        // 结束出口终止会话并静音。
        let mut ending = UnattendedSafety::default();
        ending
            .begin_session(
                "session-end",
                SafetyPolicy {
                    on_timeout: FallbackAction::End,
                    ..policy()
                },
                10_000,
                ready(),
                100,
            )
            .unwrap();
        ending.arm_public_output(ready(), 100).unwrap();
        ending.open_human_exception(1_000).unwrap();
        let ended = ending.tick(3_000).unwrap();
        assert_eq!(ended.lifecycle, Some(LifecycleState::Ended));
        assert_eq!(ended.output, OutputState::Muted);
        assert_eq!(ended.silences.last().unwrap().cause, "no-response-end");
        assert_eq!(
            ending.tick(3_100),
            Err("SAFETY_SESSION_ENDED"),
            "ended session must not auto-resume"
        );
    }

    #[test]
    fn budget_exhaustion_batch_authorization_and_paid_retry_rules() {
        let mut safety = running();
        assert_eq!(
            safety.spend_call("batch", CallKind::Batch, None, 200),
            Err("SAFETY_BATCH_NOT_AUTHORIZED")
        );
        assert_eq!(safety.view().calls_used, 0);
        assert_eq!(
            safety.spend_call("retry", CallKind::Single, Some(7), 200),
            Err("SAFETY_PAID_RETRY_FORBIDDEN")
        );
        assert_eq!(safety.view().calls_used, 0);
        let first = safety
            .spend_call("reply", CallKind::Single, None, 300)
            .unwrap();
        let second = safety
            .spend_call("faq", CallKind::Single, None, 400)
            .unwrap();
        assert_eq!(first, 1);
        assert_eq!(second, 2);
        assert_eq!(
            safety.spend_call("overflow", CallKind::Single, None, 500),
            Err("SAFETY_BUDGET_EXHAUSTED")
        );
        let view = safety.view();
        assert_eq!(view.calls_used, 2);
        assert_eq!(
            view.last_outcome.as_ref().unwrap().trigger,
            "budget-exhausted"
        );
        assert_eq!(
            view.last_outcome.as_ref().unwrap().action,
            FallbackAction::Fallback
        );
        assert_eq!(view.lifecycle, Some(LifecycleState::Running));
        // 预算耗尽后的重复调用不追加第二条出口记录。
        assert_eq!(
            safety.spend_call("again", CallKind::Single, None, 600),
            Err("SAFETY_BUDGET_EXHAUSTED")
        );
        assert_eq!(safety.view().outcomes.len(), 1);
        safety
            .finish_call(first, CallStatus::Completed, Some(120), 700)
            .unwrap();
        safety
            .finish_call(second, CallStatus::Failed, None, 800)
            .unwrap();
        let finished = safety.view();
        assert_eq!(finished.calls_failed, 1);
        assert_eq!(finished.calls_unknown_cost, 1);
        assert_eq!(
            safety.finish_call(first, CallStatus::Completed, Some(120), 900),
            Err("SAFETY_CALL_ALREADY_FINISHED")
        );
        assert_eq!(
            safety.finish_call(99, CallStatus::Completed, Some(1), 900),
            Err("SAFETY_CALL_UNKNOWN")
        );
        assert_eq!(
            safety.finish_call(second, CallStatus::Pending, None, 900),
            Err("SAFETY_CALL_STATUS_INVALID")
        );
    }

    #[test]
    fn authorized_batch_and_budget_end_preset_behave_as_declared() {
        let mut safety = UnattendedSafety::default();
        safety
            .begin_session(
                "session-batch",
                SafetyPolicy {
                    call_cap: 1,
                    batch_authorized: true,
                    on_budget_exhausted: FallbackAction::End,
                    ..policy()
                },
                10_000,
                ready(),
                100,
            )
            .unwrap();
        safety.arm_public_output(ready(), 100).unwrap();
        let call = safety
            .spend_call("batch", CallKind::Batch, None, 200)
            .unwrap();
        assert_eq!(call, 1);
        assert_eq!(
            safety.spend_call("overflow", CallKind::Batch, None, 300),
            Err("SAFETY_BUDGET_EXHAUSTED")
        );
        let view = safety.view();
        assert_eq!(view.lifecycle, Some(LifecycleState::Ended));
        assert_eq!(view.output, OutputState::Muted);
        assert!(view.batch_authorized);
        assert_eq!(view.last_outcome.unwrap().action, FallbackAction::End);
    }

    #[test]
    fn state_roundtrip_rejects_unknown_version_and_clock_regression() {
        let mut safety = running();
        safety.tick(500).unwrap();
        let persisted = safety.persist().unwrap();
        let reopened = UnattendedSafety::open(Some(persisted)).unwrap();
        assert_eq!(reopened.view(), safety.view());
        let mut bad = safety.persist().unwrap();
        bad["schema_version"] = serde_json::json!(99);
        assert_eq!(
            UnattendedSafety::open(Some(bad)),
            Err("SAFETY_STATE_INCOMPATIBLE")
        );
        assert_eq!(safety.tick(499), Err("SAFETY_CLOCK_REGRESSION"));
        assert_eq!(safety.view().schema_version, SCHEMA_VERSION);
        assert!(
            UnattendedSafety::open(None)
                .unwrap()
                .view()
                .policy
                .is_none()
        );
    }
}
