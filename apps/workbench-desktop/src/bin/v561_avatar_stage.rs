//! P7 场控肖像裁剪、资源阻断与音画共任务绑定（纯逻辑）。
//!
//! 不依赖 Tauri、worker、文件系统或 sqlite：宿主负责收集五项资源事实并注入，
//! 单测用内存事实与显式时钟验证判据。

use serde::{Deserialize, Serialize};

pub(crate) const DEFAULT_FACE_RATIO: f64 = 2.0;
pub(crate) const MIN_FACE_RATIO: f64 = 1.5;
pub(crate) const MAX_FACE_RATIO: f64 = 4.0;
pub(crate) const CROP_INVALID: &str = "PORTRAIT_CROP_INVALID";

/// 肖像裁剪比例（面部区域放大倍率）。与 `v561_avatar_worker::Config` 的
/// `face_ratio` 校验保持同一闭区间 `[1.5, 4.0]`，只接受有限数值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CropSetting {
    pub face_ratio: f64,
}

impl Default for CropSetting {
    fn default() -> Self {
        Self {
            face_ratio: DEFAULT_FACE_RATIO,
        }
    }
}

impl CropSetting {
    pub(crate) fn new(face_ratio: f64) -> Result<Self, &'static str> {
        if !face_ratio.is_finite() || !(MIN_FACE_RATIO..=MAX_FACE_RATIO).contains(&face_ratio) {
            return Err(CROP_INVALID);
        }
        Ok(Self { face_ratio })
    }
}

/// 五项资源事实的闭世界：模型权重、Wav2Vec2 权重、运行环境、视频工作进程、肖像。
/// `blocker` 按固定顺序返回首个缺失项的稳定阻断码。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StageResources {
    pub model_ready: bool,
    pub wav2vec_ready: bool,
    pub runtime_error: Option<&'static str>,
    pub worker_ready: bool,
    pub portrait_error: Option<&'static str>,
}

impl StageResources {
    pub(crate) fn blocker(&self) -> Option<&'static str> {
        if !self.model_ready {
            return Some("MODEL_MISSING");
        }
        if !self.wav2vec_ready {
            return Some("WAV2VEC_MISSING");
        }
        if let Some(code) = self.runtime_error {
            return Some(code);
        }
        if !self.worker_ready {
            return Some("WORKER_DEPS_MISSING");
        }
        self.portrait_error
    }
}

/// 音画任务关联的帧与设备时钟：已备内容轮次、会话代次与请求序号。
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct VisualClock {
    pub round: u64,
    pub epoch: u64,
    pub request_sequence: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StageError {
    NoPermit,
    StalePermit,
    InvalidVisual,
    AlreadyBound,
    ClockMismatch,
}

impl StageError {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::NoPermit => "VISUAL_NO_PERMIT",
            Self::StalePermit => "VISUAL_STALE_PERMIT",
            Self::InvalidVisual => "VISUAL_ROUND_INVALID",
            Self::AlreadyBound => "VISUAL_ALREADY_BOUND",
            Self::ClockMismatch => "VISUAL_CLOCK_MISMATCH",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BoundVisual {
    permit_id: u64,
    clock: VisualClock,
}

/// 单一播放许可与音画任务的一对一绑定：同任务只能有一个帧/设备时钟，
/// 释放或代次变更后旧时钟一律不再被接受。
#[derive(Debug, Default)]
pub(crate) struct AvatarStage {
    bound: Option<BoundVisual>,
}

impl AvatarStage {
    pub(crate) fn bind(&mut self, permit_id: u64, clock: VisualClock) -> Result<(), StageError> {
        if clock.round == 0 {
            return Err(StageError::InvalidVisual);
        }
        if let Some(bound) = self.bound {
            if bound.permit_id != permit_id {
                return Err(StageError::AlreadyBound);
            }
            return if bound.clock == clock {
                Ok(())
            } else {
                Err(StageError::ClockMismatch)
            };
        }
        self.bound = Some(BoundVisual { permit_id, clock });
        Ok(())
    }

    pub(crate) fn release(&mut self, permit_id: u64) {
        if self
            .bound
            .is_some_and(|bound| bound.permit_id == permit_id)
        {
            self.bound = None;
        }
    }

    /// 只有绑定任务的时钟与当前代次完全一致才接受该帧/音频。
    pub(crate) fn accepts(&self, epoch: u64, clock: VisualClock) -> bool {
        self.bound
            .is_some_and(|bound| bound.clock == clock && bound.clock.epoch == epoch)
    }

    pub(crate) fn bound(&self) -> Option<(u64, VisualClock)> {
        self.bound.map(|bound| (bound.permit_id, bound.clock))
    }

    pub(crate) fn is_bound(&self) -> bool {
        self.bound.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(round: u64, epoch: u64, request_sequence: u64) -> VisualClock {
        VisualClock {
            round,
            epoch,
            request_sequence,
        }
    }

    #[test]
    fn crop_accepts_edges_and_defaults_and_rejects_invalid() {
        assert_eq!(CropSetting::default().face_ratio, 2.0);
        assert_eq!(CropSetting::new(1.5).unwrap().face_ratio, 1.5);
        assert_eq!(CropSetting::new(4.0).unwrap().face_ratio, 4.0);
        assert_eq!(
            CropSetting::new(1.49).unwrap_err(),
            "PORTRAIT_CROP_INVALID"
        );
        assert_eq!(
            CropSetting::new(4.01).unwrap_err(),
            "PORTRAIT_CROP_INVALID"
        );
        assert_eq!(
            CropSetting::new(f64::NAN).unwrap_err(),
            "PORTRAIT_CROP_INVALID"
        );
        assert_eq!(
            CropSetting::new(f64::INFINITY).unwrap_err(),
            "PORTRAIT_CROP_INVALID"
        );
    }

    fn ready_resources() -> StageResources {
        StageResources {
            model_ready: true,
            wav2vec_ready: true,
            runtime_error: None,
            worker_ready: true,
            portrait_error: None,
        }
    }

    #[test]
    fn resources_blocker_reports_first_missing_in_fixed_order() {
        let ready = ready_resources();
        assert_eq!(ready.blocker(), None);

        let mut missing = StageResources {
            model_ready: false,
            wav2vec_ready: false,
            runtime_error: Some("PYTHON_MISSING"),
            worker_ready: false,
            portrait_error: Some("PORTRAIT_MISSING"),
        };
        assert_eq!(missing.blocker(), Some("MODEL_MISSING"));

        missing.model_ready = true;
        assert_eq!(missing.blocker(), Some("WAV2VEC_MISSING"));

        missing.wav2vec_ready = true;
        assert_eq!(missing.blocker(), Some("PYTHON_MISSING"));

        missing.runtime_error = None;
        assert_eq!(missing.blocker(), Some("WORKER_DEPS_MISSING"));

        missing.worker_ready = true;
        assert_eq!(missing.blocker(), Some("PORTRAIT_MISSING"));

        missing.portrait_error = None;
        assert_eq!(missing.blocker(), None);
    }

    #[test]
    fn bind_requires_positive_round_and_is_one_to_one() {
        let mut stage = AvatarStage::default();
        assert_eq!(
            stage.bind(1, clock(0, 1, 1)).unwrap_err(),
            StageError::InvalidVisual
        );
        assert!(!stage.is_bound());
        stage.bind(7, clock(3, 1, 2)).unwrap();
        assert_eq!(stage.bound(), Some((7, clock(3, 1, 2))));
        // 同许可同时钟幂等。
        stage.bind(7, clock(3, 1, 2)).unwrap();
        // 同许可不同时钟拒绝。
        assert_eq!(
            stage.bind(7, clock(4, 1, 2)).unwrap_err(),
            StageError::ClockMismatch
        );
        // 不同许可拒绝。
        assert_eq!(
            stage.bind(8, clock(3, 1, 2)).unwrap_err(),
            StageError::AlreadyBound
        );
    }

    #[test]
    fn accepts_only_bound_clock_and_current_epoch() {
        let mut stage = AvatarStage::default();
        assert!(!stage.accepts(1, clock(3, 1, 2)));
        stage.bind(7, clock(3, 1, 2)).unwrap();
        assert!(stage.accepts(1, clock(3, 1, 2)));
        assert!(!stage.accepts(2, clock(3, 1, 2)));
        assert!(!stage.accepts(1, clock(4, 1, 2)));
        assert!(!stage.accepts(1, clock(3, 1, 3)));
        assert!(!stage.accepts(1, clock(3, 2, 2)));
    }

    #[test]
    fn release_clears_only_matching_permit_and_allows_rebind() {
        let mut stage = AvatarStage::default();
        stage.bind(7, clock(3, 1, 2)).unwrap();
        stage.release(8);
        assert!(stage.is_bound());
        stage.release(7);
        assert!(!stage.is_bound());
        assert!(!stage.accepts(1, clock(3, 1, 2)));
        stage.bind(9, clock(5, 1, 4)).unwrap();
        assert!(stage.accepts(1, clock(5, 1, 4)));
    }
}
