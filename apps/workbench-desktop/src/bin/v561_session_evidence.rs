//! V6.1 S02 证据与复盘：场次/策略版本/请求/阶段关联、五层证据闭世界、单条插播追踪、
//! 调用与失败分别计数、未知费用形态与加盐脱敏导出。
//!
//! 纯 Rust 台账；不持有数据库、平台或设备端口。

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub(crate) type Result<T> = std::result::Result<T, &'static str>;

pub(crate) const SCHEMA_VERSION: u32 = 1;
pub(crate) const MAX_EVENTS: usize = 1024;
pub(crate) const MAX_CALLS: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum EvidenceLayer {
    Simulated,
    Local,
    Obs,
    Platform,
    Audience,
}

pub(crate) const EVIDENCE_LAYERS: [EvidenceLayer; 5] = [
    EvidenceLayer::Simulated,
    EvidenceLayer::Local,
    EvidenceLayer::Obs,
    EvidenceLayer::Platform,
    EvidenceLayer::Audience,
];

impl EvidenceLayer {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Simulated => "simulated",
            Self::Local => "local",
            Self::Obs => "obs",
            Self::Platform => "platform",
            Self::Audience => "audience",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum TraceStage {
    Received,
    Decided,
    Permitted,
    Sampled,
    Returned,
    Failed,
}

impl TraceStage {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Received => "received",
            Self::Decided => "decided",
            Self::Permitted => "permitted",
            Self::Sampled => "sampled",
            Self::Returned => "returned",
            Self::Failed => "failed",
        }
    }

    fn rank(self) -> u8 {
        match self {
            Self::Received => 0,
            Self::Decided => 1,
            Self::Permitted => 2,
            Self::Sampled => 3,
            Self::Returned => 4,
            Self::Failed => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum CallStatus {
    Completed,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EvidenceEvent {
    pub(crate) request_id: String,
    pub(crate) session_id: String,
    pub(crate) stage: TraceStage,
    pub(crate) layer: EvidenceLayer,
    pub(crate) at_ms: u64,
    pub(crate) policy_version: u32,
    pub(crate) decision: Option<String>,
    pub(crate) detail: String,
    pub(crate) device_samples: Option<u64>,
    pub(crate) failed_at: Option<TraceStage>,
    pub(crate) actor_uid: Option<String>,
    pub(crate) actor_nickname: Option<String>,
    pub(crate) comment_text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EvidenceCall {
    pub(crate) call_id: u64,
    pub(crate) request_id: String,
    pub(crate) layer: EvidenceLayer,
    pub(crate) status: CallStatus,
    pub(crate) known_cost_micros: Option<u64>,
    pub(crate) at_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct CallSummary {
    pub(crate) total: u64,
    pub(crate) completed: u64,
    pub(crate) failed: u64,
    pub(crate) known_cost_count: u64,
    pub(crate) known_cost_micros: u64,
    pub(crate) unknown_cost_count: u64,
}

impl CallSummary {
    /// 存在未知费用时绝不折叠成零金额。
    pub(crate) fn cost_figure(&self) -> CostFigure {
        if self.total == 0 {
            return CostFigure::None;
        }
        if self.unknown_cost_count == 0 {
            return CostFigure::Known {
                micros: self.known_cost_micros,
            };
        }
        if self.known_cost_count == 0 {
            return CostFigure::UnknownOnly {
                unknown_count: self.unknown_cost_count,
            };
        }
        CostFigure::Mixed {
            known_micros: self.known_cost_micros,
            unknown_count: self.unknown_cost_count,
        }
    }

    pub(crate) fn cost_display(&self) -> String {
        self.cost_figure().display()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum CostFigure {
    None,
    Known {
        micros: u64,
    },
    UnknownOnly {
        unknown_count: u64,
    },
    Mixed {
        known_micros: u64,
        unknown_count: u64,
    },
}

fn format_yuan(micros: u64) -> String {
    format!("{}.{:06}", micros / 1_000_000, micros % 1_000_000)
}

impl CostFigure {
    pub(crate) fn display(&self) -> String {
        match self {
            Self::None => "未调用".to_owned(),
            Self::Known { micros } => format!("¥{}", format_yuan(*micros)),
            Self::UnknownOnly { unknown_count } => {
                format!("费用未知（{unknown_count} 笔未知）")
            }
            Self::Mixed {
                known_micros,
                unknown_count,
            } => format!(
                "已知 ¥{} + {unknown_count} 笔未知",
                format_yuan(*known_micros)
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LayerStatus {
    pub(crate) layer: EvidenceLayer,
    pub(crate) received: usize,
    pub(crate) returned: usize,
    pub(crate) failed: usize,
    pub(crate) certified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum TraceTerminal {
    Returned {
        layer: EvidenceLayer,
    },
    Failed {
        at: TraceStage,
        layer: EvidenceLayer,
    },
    Pending {
        last_stage: TraceStage,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct TraceReport {
    pub(crate) request_id: String,
    pub(crate) session_id: String,
    pub(crate) policy_version: u32,
    pub(crate) stages: Vec<TraceStage>,
    pub(crate) terminal: TraceTerminal,
    pub(crate) device_samples: Option<u64>,
    pub(crate) calls: CallSummary,
    pub(crate) cost: CostFigure,
    pub(crate) cost_display: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct SessionView {
    pub(crate) session_id: String,
    pub(crate) policy_version: u32,
    pub(crate) started_at_ms: u64,
    pub(crate) terminated_reason: Option<String>,
    pub(crate) terminated_at_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct View {
    pub(crate) schema_version: u32,
    pub(crate) session: Option<SessionView>,
    pub(crate) layers: Vec<LayerStatus>,
    pub(crate) confirmed_layers: Vec<EvidenceLayer>,
    pub(crate) call_summary: CallSummary,
    pub(crate) cost: CostFigure,
    pub(crate) cost_display: String,
    pub(crate) event_count: usize,
    pub(crate) request_ids: Vec<String>,
    pub(crate) termination_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct SessionRecord {
    session_id: String,
    policy_version: u32,
    started_at_ms: u64,
    terminated_reason: Option<String>,
    terminated_at_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Persisted {
    schema_version: u32,
    session: Option<SessionRecord>,
    events: Vec<EvidenceEvent>,
    calls: Vec<EvidenceCall>,
    next_call_id: u64,
}

impl Default for Persisted {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            session: None,
            events: Vec::new(),
            calls: Vec::new(),
            next_call_id: 0,
        }
    }
}

pub(crate) struct EventInput {
    pub(crate) request_id: String,
    pub(crate) stage: TraceStage,
    pub(crate) layer: EvidenceLayer,
    pub(crate) decision: Option<String>,
    pub(crate) detail: String,
    pub(crate) device_samples: Option<u64>,
    pub(crate) failed_at: Option<TraceStage>,
    pub(crate) actor_uid: Option<String>,
    pub(crate) actor_nickname: Option<String>,
    pub(crate) comment_text: Option<String>,
    pub(crate) now_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SessionEvidence {
    state: Persisted,
}

fn summarize_calls(calls: &[EvidenceCall]) -> CallSummary {
    let mut summary = CallSummary::default();
    for call in calls {
        summary.total = summary.total.saturating_add(1);
        match call.status {
            CallStatus::Completed => {
                summary.completed = summary.completed.saturating_add(1);
            }
            CallStatus::Failed => {
                summary.failed = summary.failed.saturating_add(1);
            }
        }
        match call.known_cost_micros {
            Some(cost) => {
                summary.known_cost_count = summary.known_cost_count.saturating_add(1);
                summary.known_cost_micros = summary.known_cost_micros.saturating_add(cost);
            }
            None => {
                summary.unknown_cost_count = summary.unknown_cost_count.saturating_add(1);
            }
        }
    }
    summary
}

fn validate_request_id(request_id: &str) -> Result<()> {
    if request_id.trim().is_empty() || request_id.chars().count() > 120 {
        return Err("EVIDENCE_REQUEST_INVALID");
    }
    Ok(())
}

fn pseudonym(salt: &str, namespace: &str, value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(b"|");
    hasher.update(namespace.as_bytes());
    hasher.update(b"|");
    hasher.update(value.as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("{namespace}:{hex}")
}

impl SessionEvidence {
    pub(crate) fn open(value: Option<serde_json::Value>) -> Result<Self> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        let state: Persisted =
            serde_json::from_value(value).map_err(|_| "EVIDENCE_STATE_INCOMPATIBLE")?;
        if state.schema_version != SCHEMA_VERSION {
            return Err("EVIDENCE_STATE_INCOMPATIBLE");
        }
        Ok(Self { state })
    }

    pub(crate) fn persist(&self) -> Result<serde_json::Value> {
        serde_json::to_value(&self.state).map_err(|_| "EVIDENCE_IO")
    }

    pub(crate) fn view(&self) -> View {
        let call_summary = summarize_calls(&self.state.calls);
        let cost = call_summary.cost_figure();
        let cost_display = call_summary.cost_display();
        let layers: Vec<LayerStatus> = EVIDENCE_LAYERS
            .into_iter()
            .map(|layer| {
                let received = self
                    .state
                    .events
                    .iter()
                    .filter(|event| event.layer == layer && event.stage == TraceStage::Received)
                    .count();
                let returned = self
                    .state
                    .events
                    .iter()
                    .filter(|event| event.layer == layer && event.stage == TraceStage::Returned)
                    .count();
                let failed = self
                    .state
                    .events
                    .iter()
                    .filter(|event| event.layer == layer && event.stage == TraceStage::Failed)
                    .count();
                LayerStatus {
                    layer,
                    received,
                    returned,
                    failed,
                    certified: returned > 0,
                }
            })
            .collect();
        let confirmed_layers = layers
            .iter()
            .filter(|status| status.certified)
            .map(|status| status.layer)
            .collect();
        let mut request_ids: Vec<String> = Vec::new();
        for event in &self.state.events {
            if !request_ids.contains(&event.request_id) {
                request_ids.push(event.request_id.clone());
            }
        }
        let session = self.state.session.as_ref().map(|session| SessionView {
            session_id: session.session_id.clone(),
            policy_version: session.policy_version,
            started_at_ms: session.started_at_ms,
            terminated_reason: session.terminated_reason.clone(),
            terminated_at_ms: session.terminated_at_ms,
        });
        let termination_reason = session
            .as_ref()
            .and_then(|session| session.terminated_reason.clone());
        View {
            schema_version: self.state.schema_version,
            session,
            layers,
            confirmed_layers,
            call_summary,
            cost,
            cost_display,
            event_count: self.state.events.len(),
            request_ids,
            termination_reason,
        }
    }

    fn active_session(&self) -> Result<&SessionRecord> {
        let session = self.state.session.as_ref().ok_or("EVIDENCE_NO_SESSION")?;
        if session.terminated_reason.is_some() {
            return Err("EVIDENCE_SESSION_ENDED");
        }
        Ok(session)
    }

    pub(crate) fn start_session(
        &mut self,
        session_id: &str,
        policy_version: u32,
        now_ms: u64,
    ) -> Result<View> {
        if session_id.trim().is_empty() || session_id.chars().count() > 160 {
            return Err("EVIDENCE_SESSION_ID_INVALID");
        }
        if self
            .state
            .session
            .as_ref()
            .is_some_and(|session| session.terminated_reason.is_none())
        {
            return Err("EVIDENCE_SESSION_ACTIVE");
        }
        self.state.session = Some(SessionRecord {
            session_id: session_id.trim().to_owned(),
            policy_version,
            started_at_ms: now_ms,
            terminated_reason: None,
            terminated_at_ms: None,
        });
        self.state.events.clear();
        self.state.calls.clear();
        self.state.next_call_id = 0;
        Ok(self.view())
    }

    pub(crate) fn terminate_session(&mut self, reason: &str, now_ms: u64) -> Result<View> {
        self.active_session()?;
        let reason = reason.trim();
        if reason.is_empty() || reason.chars().count() > 120 {
            return Err("EVIDENCE_REASON_INVALID");
        }
        if let Some(session) = self.state.session.as_mut() {
            session.terminated_reason = Some(reason.to_owned());
            session.terminated_at_ms = Some(now_ms);
        }
        Ok(self.view())
    }

    pub(crate) fn record_event(&mut self, input: EventInput) -> Result<View> {
        validate_request_id(&input.request_id)?;
        if input.detail.chars().count() > 500 {
            return Err("EVIDENCE_DETAIL_INVALID");
        }
        if input
            .decision
            .as_ref()
            .is_some_and(|d| d.chars().count() > 120)
        {
            return Err("EVIDENCE_DECISION_INVALID");
        }
        match input.stage {
            TraceStage::Failed => {
                let Some(at) = input.failed_at else {
                    return Err("EVIDENCE_FAILED_STAGE_INVALID");
                };
                if !matches!(
                    at,
                    TraceStage::Received
                        | TraceStage::Decided
                        | TraceStage::Permitted
                        | TraceStage::Sampled
                ) {
                    return Err("EVIDENCE_FAILED_STAGE_INVALID");
                }
            }
            _ => {
                if input.failed_at.is_some() {
                    return Err("EVIDENCE_FAILED_STAGE_INVALID");
                }
            }
        }
        let session = self.active_session()?.clone();
        self.state.events.push(EvidenceEvent {
            request_id: input.request_id.trim().to_owned(),
            session_id: session.session_id,
            stage: input.stage,
            layer: input.layer,
            at_ms: input.now_ms,
            policy_version: session.policy_version,
            decision: input.decision,
            detail: input.detail,
            device_samples: input.device_samples,
            failed_at: input.failed_at,
            actor_uid: input.actor_uid,
            actor_nickname: input.actor_nickname,
            comment_text: input.comment_text,
        });
        if self.state.events.len() > MAX_EVENTS {
            let overflow = self.state.events.len() - MAX_EVENTS;
            self.state.events.drain(..overflow);
        }
        Ok(self.view())
    }

    pub(crate) fn record_call(
        &mut self,
        request_id: &str,
        layer: EvidenceLayer,
        status: CallStatus,
        known_cost_micros: Option<u64>,
        now_ms: u64,
    ) -> Result<u64> {
        validate_request_id(request_id)?;
        self.active_session()?;
        let call_id = self.state.next_call_id.saturating_add(1);
        self.state.next_call_id = call_id;
        self.state.calls.push(EvidenceCall {
            call_id,
            request_id: request_id.trim().to_owned(),
            layer,
            status,
            known_cost_micros,
            at_ms: now_ms,
        });
        if self.state.calls.len() > MAX_CALLS {
            let overflow = self.state.calls.len() - MAX_CALLS;
            self.state.calls.drain(..overflow);
        }
        Ok(call_id)
    }

    pub(crate) fn trace(&self, request_id: &str) -> Result<TraceReport> {
        validate_request_id(request_id)?;
        let request_id = request_id.trim();
        let mut events: Vec<&EvidenceEvent> = self
            .state
            .events
            .iter()
            .filter(|event| event.request_id == request_id)
            .collect();
        if events.is_empty() {
            return Err("EVIDENCE_UNKNOWN_REQUEST");
        }
        events.sort_by_key(|event| (event.at_ms, event.stage.rank()));
        let mut stages: Vec<TraceStage> = Vec::new();
        for event in &events {
            if !stages.contains(&event.stage) {
                stages.push(event.stage);
            }
        }
        let last = *events.last().expect("non-empty checked above");
        let failed = events
            .iter()
            .rev()
            .find(|event| event.stage == TraceStage::Failed);
        let terminal = if let Some(event) = failed {
            TraceTerminal::Failed {
                at: event.failed_at.unwrap_or(TraceStage::Sampled),
                layer: event.layer,
            }
        } else if let Some(event) = events
            .iter()
            .rev()
            .find(|event| event.stage == TraceStage::Returned)
        {
            TraceTerminal::Returned { layer: event.layer }
        } else {
            TraceTerminal::Pending {
                last_stage: last.stage,
            }
        };
        let device_samples = events
            .iter()
            .rev()
            .find(|event| event.stage == TraceStage::Returned)
            .and_then(|event| event.device_samples);
        let calls: Vec<EvidenceCall> = self
            .state
            .calls
            .iter()
            .filter(|call| call.request_id == request_id)
            .cloned()
            .collect();
        let calls_summary = summarize_calls(&calls);
        let cost = calls_summary.cost_figure();
        let cost_display = calls_summary.cost_display();
        Ok(TraceReport {
            request_id: request_id.to_owned(),
            session_id: last.session_id.clone(),
            policy_version: last.policy_version,
            stages,
            terminal,
            device_samples,
            calls: calls_summary,
            cost,
            cost_display,
        })
    }

    /// 加盐脱敏导出；观众身份以伪名替换，评论文本以长度占位替换。
    pub(crate) fn export_redacted(
        &self,
        salt: &str,
        request_id: Option<&str>,
    ) -> Result<serde_json::Value> {
        if salt.trim().is_empty() {
            return Err("EVIDENCE_SALT_REQUIRED");
        }
        let session = self.state.session.as_ref().ok_or("EVIDENCE_NO_SESSION")?;
        let events: Vec<serde_json::Value> = self
            .state
            .events
            .iter()
            .map(|event| {
                serde_json::json!({
                    "request_id": event.request_id,
                    "stage": event.stage.as_str(),
                    "layer": event.layer.as_str(),
                    "at_ms": event.at_ms,
                    "policy_version": event.policy_version,
                    "decision": event.decision,
                    "detail": event.detail,
                    "device_samples": event.device_samples,
                    "failed_at": event.failed_at.map(TraceStage::as_str),
                    "actor_uid": event.actor_uid.as_deref().map(|value| pseudonym(salt, "uid", value)),
                    "actor_nickname": event.actor_nickname.as_deref().map(|value| pseudonym(salt, "nick", value)),
                    "comment": event.comment_text.as_ref().map(|text| format!("[redacted:{}chars]", text.chars().count())),
                })
            })
            .collect();
        let view = self.view();
        let trace = match request_id {
            Some(request_id) => {
                let report = self.trace(request_id)?;
                Some(serde_json::to_value(report).map_err(|_| "EVIDENCE_IO")?)
            }
            None => None,
        };
        Ok(serde_json::json!({
            "redacted": true,
            "redaction": {
                "identity": "salted-sha256-truncated",
                "comment": "length-placeholder",
            },
            "session": {
                "session_id": session.session_id,
                "policy_version": session.policy_version,
                "started_at_ms": session.started_at_ms,
                "terminated_reason": session.terminated_reason,
                "terminated_at_ms": session.terminated_at_ms,
            },
            "layers": view.layers,
            "confirmed_layers": view.confirmed_layers,
            "events": events,
            "calls": self.state.calls,
            "call_summary": view.call_summary,
            "cost": view.cost,
            "cost_display": view.cost_display,
            "trace": trace,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(request_id: &str, stage: TraceStage, layer: EvidenceLayer, now_ms: u64) -> EventInput {
        EventInput {
            request_id: request_id.to_owned(),
            stage,
            layer,
            decision: None,
            detail: "danmaku:v1:1".to_owned(),
            device_samples: None,
            failed_at: None,
            actor_uid: None,
            actor_nickname: None,
            comment_text: None,
            now_ms,
        }
    }

    fn started() -> SessionEvidence {
        let mut ledger = SessionEvidence::default();
        ledger.start_session("session-1", 3, 100).unwrap();
        ledger
    }

    fn local_chain(ledger: &mut SessionEvidence, request_id: &str) {
        let steps = [
            (TraceStage::Received, 100),
            (TraceStage::Decided, 110),
            (TraceStage::Permitted, 120),
            (TraceStage::Sampled, 130),
            (TraceStage::Returned, 140),
        ];
        for (stage, at) in steps {
            let mut input = event(request_id, stage, EvidenceLayer::Local, at);
            if stage == TraceStage::Decided {
                input.decision = Some("reply".to_owned());
            }
            if stage == TraceStage::Returned {
                input.device_samples = Some(9_600);
            }
            ledger.record_event(input).unwrap();
        }
    }

    #[test]
    fn local_completion_never_certifies_obs_platform_or_audience() {
        let mut ledger = started();
        local_chain(&mut ledger, "req-1");
        let report = ledger.trace("req-1").unwrap();
        assert_eq!(
            report.stages,
            vec![
                TraceStage::Received,
                TraceStage::Decided,
                TraceStage::Permitted,
                TraceStage::Sampled,
                TraceStage::Returned,
            ]
        );
        assert_eq!(
            report.terminal,
            TraceTerminal::Returned {
                layer: EvidenceLayer::Local
            }
        );
        assert_eq!(report.device_samples, Some(9_600));
        assert_eq!(report.policy_version, 3);
        let view = ledger.view();
        assert_eq!(view.layers.len(), EVIDENCE_LAYERS.len());
        assert_eq!(view.confirmed_layers, vec![EvidenceLayer::Local]);
        for status in &view.layers {
            if status.layer == EvidenceLayer::Local {
                assert!(status.certified);
                assert_eq!(status.received, 1);
                assert_eq!(status.returned, 1);
            } else {
                assert!(!status.certified);
                assert_eq!(status.received, 0);
                assert_eq!(status.returned, 0);
            }
        }
    }

    #[test]
    fn trace_pinpoints_failed_stage_and_rejects_unknown_request() {
        let mut ledger = started();
        for (stage, at) in [
            (TraceStage::Received, 100),
            (TraceStage::Decided, 110),
            (TraceStage::Permitted, 120),
        ] {
            ledger
                .record_event(event("req-2", stage, EvidenceLayer::Local, at))
                .unwrap();
        }
        let mut failed = event("req-2", TraceStage::Failed, EvidenceLayer::Local, 130);
        failed.failed_at = Some(TraceStage::Permitted);
        ledger.record_event(failed).unwrap();
        let report = ledger.trace("req-2").unwrap();
        assert_eq!(
            report.terminal,
            TraceTerminal::Failed {
                at: TraceStage::Permitted,
                layer: EvidenceLayer::Local
            }
        );
        assert_eq!(report.stages.last(), Some(&TraceStage::Failed));
        assert_eq!(
            ledger.trace("missing-request"),
            Err("EVIDENCE_UNKNOWN_REQUEST")
        );
        let mut invalid = event("req-3", TraceStage::Failed, EvidenceLayer::Local, 140);
        invalid.failed_at = None;
        assert_eq!(
            ledger.record_event(invalid),
            Err("EVIDENCE_FAILED_STAGE_INVALID")
        );
        let mut invalid_stage = event("req-3", TraceStage::Failed, EvidenceLayer::Local, 140);
        invalid_stage.failed_at = Some(TraceStage::Returned);
        assert_eq!(
            ledger.record_event(invalid_stage),
            Err("EVIDENCE_FAILED_STAGE_INVALID")
        );
        let mut unexpected = event("req-3", TraceStage::Received, EvidenceLayer::Local, 140);
        unexpected.failed_at = Some(TraceStage::Received);
        assert_eq!(
            ledger.record_event(unexpected),
            Err("EVIDENCE_FAILED_STAGE_INVALID")
        );
    }

    #[test]
    fn pending_trace_orders_events_and_reports_last_stage() {
        let mut ledger = started();
        ledger
            .record_event(event(
                "req-p",
                TraceStage::Sampled,
                EvidenceLayer::Local,
                130,
            ))
            .unwrap();
        ledger
            .record_event(event(
                "req-p",
                TraceStage::Received,
                EvidenceLayer::Local,
                100,
            ))
            .unwrap();
        ledger
            .record_event(event(
                "req-p",
                TraceStage::Decided,
                EvidenceLayer::Local,
                110,
            ))
            .unwrap();
        let report = ledger.trace("req-p").unwrap();
        assert_eq!(
            report.stages,
            vec![
                TraceStage::Received,
                TraceStage::Decided,
                TraceStage::Sampled
            ]
        );
        assert_eq!(
            report.terminal,
            TraceTerminal::Pending {
                last_stage: TraceStage::Sampled
            }
        );
        assert_eq!(report.device_samples, None);
        assert_eq!(report.calls.total, 0);
        assert_eq!(report.cost, CostFigure::None);
        assert_eq!(report.cost_display, "未调用");
    }

    #[test]
    fn calls_and_failures_counted_separately_and_unknown_cost_never_displays_zero() {
        let mut ledger = started();
        ledger
            .record_event(event(
                "req-1",
                TraceStage::Received,
                EvidenceLayer::Local,
                100,
            ))
            .unwrap();
        ledger
            .record_call(
                "req-1",
                EvidenceLayer::Local,
                CallStatus::Completed,
                Some(150_000),
                100,
            )
            .unwrap();
        ledger
            .record_call("req-1", EvidenceLayer::Local, CallStatus::Failed, None, 110)
            .unwrap();
        let view = ledger.view();
        assert_eq!(view.call_summary.total, 2);
        assert_eq!(view.call_summary.completed, 1);
        assert_eq!(view.call_summary.failed, 1);
        assert_eq!(view.call_summary.known_cost_count, 1);
        assert_eq!(view.call_summary.unknown_cost_count, 1);
        assert_eq!(
            view.cost,
            CostFigure::Mixed {
                known_micros: 150_000,
                unknown_count: 1
            }
        );
        assert!(view.cost_display.contains("未知"));
        assert!(!view.cost_display.contains("0.000000"));
        let report = ledger.trace("req-1").unwrap();
        assert_eq!(report.calls.failed, 1);
        assert_eq!(report.cost_display, view.cost_display);

        let mut unknown = SessionEvidence::default();
        unknown.start_session("session-2", 1, 100).unwrap();
        unknown
            .record_call("req-u", EvidenceLayer::Local, CallStatus::Failed, None, 120)
            .unwrap();
        let view = unknown.view();
        assert_eq!(view.cost, CostFigure::UnknownOnly { unknown_count: 1 });
        assert!(!view.cost_display.contains("¥"));
        assert!(!view.cost_display.contains("0.00"));
        assert!(view.cost_display.contains("费用未知"));

        let mut known = SessionEvidence::default();
        known.start_session("session-3", 1, 100).unwrap();
        known
            .record_call(
                "req-k",
                EvidenceLayer::Local,
                CallStatus::Completed,
                Some(80_000),
                120,
            )
            .unwrap();
        assert_eq!(known.view().cost_display, "¥0.080000");
    }

    #[test]
    fn redacted_export_masks_identity_and_comment_text() {
        let mut ledger = started();
        local_chain(&mut ledger, "req-1");
        let mut identified = event("req-1", TraceStage::Decided, EvidenceLayer::Local, 150);
        identified.decision = Some("reply".to_owned());
        identified.actor_uid = Some("user-123".to_owned());
        identified.actor_nickname = Some("小星".to_owned());
        identified.comment_text = Some("我的秘密评论".to_owned());
        ledger.record_event(identified).unwrap();
        assert_eq!(
            ledger.export_redacted("", None),
            Err("EVIDENCE_SALT_REQUIRED")
        );
        let exported = ledger.export_redacted("salt-1", Some("req-1")).unwrap();
        let text = serde_json::to_string(&exported).unwrap();
        for raw in ["user-123", "小星", "我的秘密评论"] {
            assert!(!text.contains(raw), "export must not contain raw {raw}");
        }
        assert!(text.contains("uid:"));
        assert!(text.contains("nick:"));
        assert!(text.contains("[redacted:6chars]"));
        assert_eq!(exported["redacted"], true);
        assert_eq!(exported["session"]["policy_version"], 3);
        assert_eq!(exported["trace"]["request_id"], "req-1");
        // 同一输入加盐伪名稳定且换盐不同。
        let again = ledger.export_redacted("salt-1", None).unwrap();
        assert_eq!(
            exported["events"][5]["actor_uid"],
            again["events"][5]["actor_uid"]
        );
        let other_salt = ledger.export_redacted("salt-2", None).unwrap();
        assert_ne!(
            exported["events"][5]["actor_uid"],
            other_salt["events"][5]["actor_uid"]
        );
    }

    #[test]
    fn termination_reason_and_policy_version_are_linked_to_session_and_events() {
        let mut ledger = started();
        local_chain(&mut ledger, "req-1");
        assert_eq!(
            ledger.terminate_session("", 200),
            Err("EVIDENCE_REASON_INVALID")
        );
        let view = ledger.terminate_session("operator-stop", 200).unwrap();
        assert_eq!(view.termination_reason.as_deref(), Some("operator-stop"));
        let session = view.session.as_ref().unwrap();
        assert_eq!(session.policy_version, 3);
        assert_eq!(session.terminated_reason.as_deref(), Some("operator-stop"));
        assert_eq!(session.terminated_at_ms, Some(200));
        assert_eq!(
            ledger.record_event(event(
                "req-9",
                TraceStage::Received,
                EvidenceLayer::Local,
                210
            )),
            Err("EVIDENCE_SESSION_ENDED")
        );
        assert_eq!(
            ledger.record_call(
                "req-9",
                EvidenceLayer::Local,
                CallStatus::Completed,
                Some(1),
                210
            ),
            Err("EVIDENCE_SESSION_ENDED")
        );
        let exported = ledger.export_redacted("salt-1", None).unwrap();
        assert_eq!(exported["session"]["terminated_reason"], "operator-stop");
        assert_eq!(exported["events"][0]["policy_version"], 3);
        let next = ledger.start_session("session-2", 4, 300).unwrap();
        assert_eq!(next.event_count, 0);
        assert_eq!(next.termination_reason, None);
        assert_eq!(next.session.unwrap().policy_version, 4);
    }

    #[test]
    fn state_roundtrip_rejects_unknown_version_and_requires_session() {
        let mut fresh = SessionEvidence::default();
        assert_eq!(
            fresh.terminate_session("stop", 100),
            Err("EVIDENCE_NO_SESSION")
        );
        assert_eq!(
            fresh.export_redacted("salt", None),
            Err("EVIDENCE_NO_SESSION")
        );
        assert_eq!(
            fresh.record_event(event(
                "req-1",
                TraceStage::Received,
                EvidenceLayer::Local,
                100
            )),
            Err("EVIDENCE_NO_SESSION")
        );
        let mut ledger = started();
        local_chain(&mut ledger, "req-1");
        ledger
            .record_call(
                "req-1",
                EvidenceLayer::Local,
                CallStatus::Completed,
                Some(20),
                150,
            )
            .unwrap();
        let persisted = ledger.persist().unwrap();
        let reopened = SessionEvidence::open(Some(persisted)).unwrap();
        assert_eq!(reopened.view(), ledger.view());
        assert_eq!(reopened.trace("req-1"), ledger.trace("req-1"));
        let mut bad = ledger.persist().unwrap();
        bad["schema_version"] = serde_json::json!(99);
        assert_eq!(
            SessionEvidence::open(Some(bad)),
            Err("EVIDENCE_STATE_INCOMPATIBLE")
        );
        let active = ledger.start_session("session-2", 5, 400);
        assert_eq!(active, Err("EVIDENCE_SESSION_ACTIVE"));
    }
}
