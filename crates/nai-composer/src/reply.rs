//! 回复结算、设备回执标签与审核节奏：只依赖领域状态机与契约，不触达宿主、存储或窗口。

use nai_studio::live_director::{DirectorTask, PlaybackState};

/// 一条语音回复的来源；`result` 与 `completed_label` 共同决定审核回执上的结果标签。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyOrigin {
    Faq,
    Model,
    HumanFallback,
    ModelFallback,
    Thanks,
    Welcome,
}

impl ReplyOrigin {
    pub fn result(self, receipt: &LiveVoiceView) -> &'static str {
        if !receipt.completed {
            return match receipt.code.as_str() {
                "SOFTWARE_STOPPED" | "CANCELLED" => "playback_stopped",
                _ => "playback_failed",
            };
        }
        self.completed_label()
    }

    pub fn completed_label(self) -> &'static str {
        match self {
            Self::Faq => "answered",
            Self::Model => "model_answered",
            Self::HumanFallback => "human_fallback",
            Self::ModelFallback => "model_fallback",
            Self::Thanks => "thanked",
            Self::Welcome => "welcomed",
        }
    }
}

/// 单条回复的分段时延；子偏移来自不同时间原点，永不求和。
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct ReplyTiming {
    pub event_id: u32,
    pub pending_ms: Option<u64>,
    pub review_ms: u64,
    pub queue_ms: u64,
    // Child offsets have different time origins. Never sum them.
    pub tts_pcm_ms: Option<u64>,
    pub device_ms: Option<u64>,
    pub terminal_ms: Option<u64>,
}

impl ReplyTiming {
    pub fn new(
        event_id: u32,
        received: Option<std::time::Instant>,
        (start, ready): (std::time::Instant, std::time::Instant),
        dispatch: std::time::Instant,
    ) -> Self {
        Self {
            event_id,
            pending_ms: received
                .and_then(|at| start.checked_duration_since(at))
                .map(|d| d.as_millis() as u64),
            review_ms: ready.saturating_duration_since(start).as_millis() as u64,
            queue_ms: dispatch.saturating_duration_since(ready).as_millis() as u64,
            tts_pcm_ms: None,
            device_ms: None,
            terminal_ms: None,
        }
    }
}

/// 试听通道的语音状态视图；`completed` 要求设备确认播完全部正样本。
#[derive(Clone, Debug, serde::Serialize)]
pub struct LiveVoiceView {
    pub busy: bool,
    pub completed: bool,
    pub code: String,
}

impl From<nai_contracts::studio_audition::Event> for LiveVoiceView {
    fn from(event: nai_contracts::studio_audition::Event) -> Self {
        let completed = !event.busy
            && event.kind == nai_contracts::studio_audition::Kind::Completed as i32
            && event.code == "COMPLETED"
            && event
                .samples
                .is_some_and(|samples| samples > 0 && event.played_samples == Some(samples));
        Self {
            busy: event.busy,
            completed,
            code: event.code,
        }
    }
}

/// Normalizes a terminal voice status into a director receipt state. A reply or
/// social task that ended before producing any audio (synthesis failure, stop
/// before playback) is `Aborted`, not an unknown-position lock: narration keeps
/// the strict `Unknown` mapping because its sentence cursor must stay protected.
pub fn settled_playback_state(
    task: DirectorTask,
    view: &LiveVoiceView,
    samples: Option<u64>,
    played: u64,
) -> PlaybackState {
    if view.completed {
        PlaybackState::Complete
    } else if played > 0 {
        PlaybackState::Partial
    } else if task != DirectorTask::Narration && samples.is_none() {
        PlaybackState::Aborted
    } else {
        PlaybackState::Unknown
    }
}

/// 设备回执与导演结算共同决定审核 disposition：只有设备确认播完且导演回执
/// 为 `Complete` 才记完成标签；被停止记 `playback_stopped`，其余记失败。
pub fn playback_disposition(
    origin: ReplyOrigin,
    receipt: &LiveVoiceView,
    director: Option<PlaybackState>,
) -> &'static str {
    if receipt.completed && director == Some(PlaybackState::Complete) {
        origin.completed_label()
    } else if matches!(receipt.code.as_str(), "SOFTWARE_STOPPED" | "CANCELLED") {
        "playback_stopped"
    } else {
        "playback_failed"
    }
}

/// 设备仍报告播放中时，导演许可要么在播（已有正样本）要么只是已提交。
pub fn active_playback_state(played: u64) -> PlaybackState {
    if played > 0 {
        PlaybackState::Playing
    } else {
        PlaybackState::Submitted
    }
}

/// 审核轮询间隔：仅空闲突发时加速，播放中与排队时保持退避。
pub fn review_spacing(pending: usize, waiting: usize, speaking: bool) -> std::time::Duration {
    std::time::Duration::from_secs(match waiting {
        0 if pending >= 2 && !speaking => 2,
        0 | 1 => 5,
        _ => 8,
    })
}

pub fn review_failure_state(reason: &str) -> Option<&'static str> {
    Some(match reason {
        "FAQ_NO_MATCH" | "FAQ_CLARIFY" => "needs_clarification",
        "CHAT_SKIP" => "skipped",
        "CHAT_NO_MATERIAL" => "no_material",
        "CHAT_INVALID_JSON" => "invalid_json",
        "CHAT_INVALID_FIELDS" => "invalid_fields",
        "CHAT_INVALID_TEXT" => "invalid_text",
        "CHAT_BUSINESS_DISABLED" | "CHAT_INVALID_REFERENCE" => "invalid_reference",
        "CHAT_INVALID_RESPONSE" | "CHAT_EMPTY_CONTENT" | "LLM_ANSWER_TRUNCATED" => {
            "invalid_response"
        }
        "REPLY_RULE_BLOCKED" => "reply_blocked",
        "BRIDGE_COMMENT_STALE" | "LIVE_REVIEW_STALE" | "BUSY" => return None,
        _ => "needs_human",
    })
}

/// 模型不可用或失败时是否改播配置的拒绝/兜底话术，而不是把评论交回人工。
pub fn llm_fallback_eligible(reason: &str) -> bool {
    matches!(
        reason,
        "LLM_NOT_CONFIGURED" | "LLM_REQUEST_FAILED" | "LLM_TIMEOUT" | "LLM_INPUT_TOO_LARGE"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn voice_results_require_completion_and_preserve_source() {
        for (origin, expected) in [
            (ReplyOrigin::Faq, "answered"),
            (ReplyOrigin::Model, "model_answered"),
            (ReplyOrigin::HumanFallback, "human_fallback"),
            (ReplyOrigin::ModelFallback, "model_fallback"),
            (ReplyOrigin::Thanks, "thanked"),
            (ReplyOrigin::Welcome, "welcomed"),
        ] {
            let mut receipt = LiveVoiceView {
                busy: false,
                completed: true,
                code: "COMPLETED".into(),
            };
            assert_eq!(origin.result(&receipt), expected);
            receipt.completed = false;
            assert_eq!(origin.result(&receipt), "playback_failed");
            for code in ["SOFTWARE_STOPPED", "CANCELLED"] {
                receipt.code = code.into();
                assert_eq!(origin.result(&receipt), "playback_stopped");
            }
        }
    }

    #[test]
    fn playback_disposition_requires_both_receipts_and_keeps_stop_codes_distinct() {
        let completed = LiveVoiceView {
            busy: false,
            completed: true,
            code: "COMPLETED".into(),
        };
        assert_eq!(
            playback_disposition(
                ReplyOrigin::Model,
                &completed,
                Some(PlaybackState::Complete)
            ),
            "model_answered"
        );
        // 设备说播完但导演没有拿到 Complete 回执：不得记成完成。
        for director in [
            None,
            Some(PlaybackState::Partial),
            Some(PlaybackState::Unknown),
        ] {
            assert_eq!(
                playback_disposition(ReplyOrigin::Model, &completed, director),
                "playback_failed"
            );
        }
        for code in ["SOFTWARE_STOPPED", "CANCELLED"] {
            let stopped = LiveVoiceView {
                busy: false,
                completed: false,
                code: code.into(),
            };
            assert_eq!(
                playback_disposition(ReplyOrigin::Faq, &stopped, Some(PlaybackState::Complete)),
                "playback_stopped"
            );
            assert_eq!(
                playback_disposition(ReplyOrigin::Faq, &stopped, None),
                "playback_stopped"
            );
        }
        let failed = LiveVoiceView {
            busy: false,
            completed: false,
            code: "TTS_FAILED".into(),
        };
        assert_eq!(
            playback_disposition(ReplyOrigin::Faq, &failed, Some(PlaybackState::Complete)),
            "playback_failed"
        );
        assert_eq!(
            playback_disposition(ReplyOrigin::Thanks, &failed, None),
            "playback_failed"
        );
        assert_eq!(active_playback_state(0), PlaybackState::Submitted);
        assert_eq!(active_playback_state(1), PlaybackState::Playing);
    }

    #[test]
    fn timing_keeps_child_offsets_unknown_and_queue_separate() {
        let at = Instant::now();
        let ms = Duration::from_millis;
        let t = ReplyTiming::new(7, Some(at), (at + ms(10), at + ms(110)), at + ms(135));
        assert_eq!((t.pending_ms, t.review_ms, t.queue_ms), (Some(10), 100, 25));
        assert!(t.tts_pcm_ms.is_none() && t.device_ms.is_none() && t.terminal_ms.is_none());
        let no_receipt = ReplyTiming::new(8, None, (at, at), at);
        assert_eq!(no_receipt.pending_ms, None);
    }

    #[test]
    fn review_spacing_only_accelerates_an_idle_burst() {
        assert_eq!(review_spacing(1, 0, false).as_secs(), 5);
        assert_eq!(review_spacing(2, 0, false).as_secs(), 2);
        assert_eq!(review_spacing(2, 0, true).as_secs(), 5);
        assert_eq!(review_spacing(3, 1, false).as_secs(), 5);
        assert_eq!(review_spacing(3, 2, false).as_secs(), 8);
        assert_eq!(review_spacing(3, 4, true).as_secs(), 8);
    }

    #[test]
    fn malformed_decisions_never_look_like_human_referrals() {
        for (code, label) in [
            ("CHAT_INVALID_FIELDS", "invalid_fields"),
            ("CHAT_INVALID_JSON", "invalid_json"),
            ("CHAT_INVALID_TEXT", "invalid_text"),
            ("CHAT_INVALID_REFERENCE", "invalid_reference"),
            ("CHAT_EMPTY_CONTENT", "invalid_response"),
            ("REPLY_RULE_BLOCKED", "reply_blocked"),
            ("CHAT_NEEDS_HUMAN", "needs_human"),
            ("FAQ_CLARIFY", "needs_clarification"),
            ("LLM_ANSWER_TRUNCATED", "invalid_response"),
        ] {
            assert_eq!(review_failure_state(code), Some(label));
        }
        for silent in ["LIVE_REVIEW_STALE", "BRIDGE_COMMENT_STALE", "BUSY"] {
            assert_eq!(review_failure_state(silent), None);
        }
    }

    #[test]
    fn only_unavailable_or_failed_model_errors_speak_the_fallback_line() {
        for code in [
            "LLM_NOT_CONFIGURED",
            "LLM_REQUEST_FAILED",
            "LLM_TIMEOUT",
            "LLM_INPUT_TOO_LARGE",
        ] {
            assert!(llm_fallback_eligible(code), "{code}");
        }
        for code in [
            "CHAT_NEEDS_HUMAN",
            "FAQ_NO_MATCH",
            "BUSY",
            "REPLY_RULE_BLOCKED",
        ] {
            assert!(!llm_fallback_eligible(code), "{code}");
        }
    }

    #[test]
    fn voice_receipt_requires_complete_positive_device_samples() {
        use nai_contracts::studio_audition::{Event, Kind};
        let mut event = Event {
            kind: Kind::Completed as i32,
            code: "COMPLETED".into(),
            samples: Some(480),
            played_samples: Some(479),
            ..Default::default()
        };
        assert!(!LiveVoiceView::from(event.clone()).completed);
        event.played_samples = Some(480);
        assert!(LiveVoiceView::from(event.clone()).completed);
        event.busy = true;
        assert!(!LiveVoiceView::from(event).completed);
    }

    #[test]
    fn aborted_replies_unlock_the_director_but_narration_stays_strict() {
        let failed = LiveVoiceView {
            busy: false,
            completed: false,
            code: "TTS_FAILED".into(),
        };
        assert_eq!(
            settled_playback_state(DirectorTask::Reply, &failed, None, 0),
            PlaybackState::Aborted
        );
        assert_eq!(
            settled_playback_state(DirectorTask::AutoSocial, &failed, None, 0),
            PlaybackState::Aborted
        );
        assert_eq!(
            settled_playback_state(DirectorTask::Narration, &failed, None, 0),
            PlaybackState::Unknown
        );
        assert_eq!(
            settled_playback_state(DirectorTask::Reply, &failed, Some(48000), 0),
            PlaybackState::Unknown
        );
        assert_eq!(
            settled_playback_state(DirectorTask::Reply, &failed, None, 12),
            PlaybackState::Partial
        );
        let done = LiveVoiceView {
            busy: false,
            completed: true,
            code: "COMPLETED".into(),
        };
        assert_eq!(
            settled_playback_state(DirectorTask::Narration, &done, Some(1), 1),
            PlaybackState::Complete
        );
    }
}
