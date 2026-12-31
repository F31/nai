//! 安全闭锁策略：静音与接管各自只置对应闭锁并立即撤权；恢复只解除闭锁。
//!
//! 这里只产出动作计划（改哪些锁存、是否取消在途语义任务与停止出声），
//! 实际触碰导演、设备与桥接由宿主完成。

/// 场控安全动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveSafetyAction {
    Mute,
    Takeover,
    Resume,
}

/// 安全闭锁的当前回执。
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct LiveSafetyReceipt {
    pub muted: bool,
    pub takeover: bool,
    pub epoch: u64,
}

/// 一个安全动作请求的精确变更集。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SafetyPlan {
    pub muted: Option<bool>,
    pub takeover: Option<bool>,
    pub auto_speak: Option<bool>,
    pub automatic_voice: Option<bool>,
    pub cancel_semantic: bool,
    pub stop_voice: bool,
}

impl LiveSafetyAction {
    pub fn plan(self) -> SafetyPlan {
        match self {
            Self::Mute => SafetyPlan {
                muted: Some(true),
                takeover: None,
                auto_speak: None,
                automatic_voice: Some(false),
                cancel_semantic: true,
                stop_voice: true,
            },
            Self::Takeover => SafetyPlan {
                muted: None,
                takeover: Some(true),
                auto_speak: Some(false),
                automatic_voice: Some(false),
                cancel_semantic: true,
                stop_voice: true,
            },
            Self::Resume => SafetyPlan {
                muted: Some(false),
                takeover: Some(false),
                auto_speak: None,
                automatic_voice: None,
                cancel_semantic: false,
                stop_voice: false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mute_and_takeover_revoke_and_stop_but_resume_only_clears_latches() {
        let mute = LiveSafetyAction::Mute.plan();
        assert_eq!(
            (
                mute.muted,
                mute.takeover,
                mute.auto_speak,
                mute.automatic_voice,
                mute.cancel_semantic,
                mute.stop_voice
            ),
            (Some(true), None, None, Some(false), true, true)
        );
        let takeover = LiveSafetyAction::Takeover.plan();
        assert_eq!(
            (
                takeover.muted,
                takeover.takeover,
                takeover.auto_speak,
                takeover.automatic_voice,
                takeover.cancel_semantic,
                takeover.stop_voice
            ),
            (None, Some(true), Some(false), Some(false), true, true)
        );
        let resume = LiveSafetyAction::Resume.plan();
        assert_eq!(
            (
                resume.muted,
                resume.takeover,
                resume.auto_speak,
                resume.automatic_voice,
                resume.cancel_semantic,
                resume.stop_voice
            ),
            (Some(false), Some(false), None, None, false, false)
        );
    }

    #[test]
    fn actions_deserialize_from_the_command_names_and_receipt_serializes_flags() {
        for (text, action) in [
            ("\"mute\"", LiveSafetyAction::Mute),
            ("\"takeover\"", LiveSafetyAction::Takeover),
            ("\"resume\"", LiveSafetyAction::Resume),
        ] {
            assert_eq!(
                serde_json::from_str::<LiveSafetyAction>(text).unwrap(),
                action
            );
        }
        assert!(serde_json::from_str::<LiveSafetyAction>("\"pause\"").is_err());
        let receipt = LiveSafetyReceipt {
            muted: true,
            takeover: false,
            epoch: 7,
        };
        assert_eq!(
            serde_json::to_value(receipt).unwrap(),
            serde_json::json!({"muted": true, "takeover": false, "epoch": 7})
        );
    }
}
