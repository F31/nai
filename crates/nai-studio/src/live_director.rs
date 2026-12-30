//! Pure live director: a single playback permit, bounded interaction and normalized
//! playback receipts. No Tauri, WebView, audio device or model client dependency;
//! the host supplies a monotonic clock and applies the effects after commit_grant.

use crate::avatar_stage::{AvatarStage, StageError, VisualClock};
use std::collections::VecDeque;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Monotonic clock shared by host call sites; tests use explicit virtual durations.
pub fn director_now() -> Duration {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed()
}

/// Single source of P1 runtime policy defaults (V6.1 §6.2 / §6.4).
/// Parameters belonging to later stages are introduced with their own packages.
#[derive(Clone, Copy, Debug)]
pub struct DirectorPolicy {
    pub spoken_queue_limit: usize,
    pub reply_spacing: Duration,
    pub burst_limit: u32,
    pub burst_window: Duration,
    pub main_protection: Duration,
    pub candidate_deadline: Duration,
}

impl DirectorPolicy {
    pub const DEFAULT: Self = Self {
        spoken_queue_limit: 4,
        reply_spacing: Duration::from_secs(10),
        burst_limit: 3,
        burst_window: Duration::from_secs(60),
        main_protection: Duration::from_secs(30),
        candidate_deadline: Duration::from_secs(60),
    };
}

impl Default for DirectorPolicy {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectorTask {
    AutoSocial,
    Narration,
    Reply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackState {
    Submitted,
    Playing,
    Partial,
    Complete,
    Unknown,
    /// Ended before any audio was produced (for example a synthesis failure or
    /// a stop before playback). The permit is released without latching the
    /// mainline unknown-position lock, because no playback position advanced.
    Aborted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectorRequest {
    pub request_id: u64,
    pub epoch: u64,
    pub task: DirectorTask,
    /// Whether a mainline narration item is available and playable.
    pub has_mainline: bool,
    /// Absolute monotonic deadline of the candidate; expired candidates never speak.
    pub deadline: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permit {
    pub id: u64,
    pub request_id: u64,
    pub task: DirectorTask,
    pub epoch: u64,
    pub issued_at: Duration,
    pub expires_at: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackReceipt {
    pub permit_id: u64,
    pub epoch: u64,
    pub state: PlaybackState,
    pub played_samples: u64,
    pub expected_samples: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectorError {
    Muted,
    Takeover,
    Terminated,
    StaleEpoch,
    Expired,
    SlotBusy,
    MainProtected,
    ReplySpacing,
    BurstLimit,
    StaleReceipt,
    IncompleteSamples,
}

#[derive(Debug)]
pub struct LiveDirector {
    policy: DirectorPolicy,
    epoch: u64,
    next_permit: u64,
    active: Option<Permit>,
    muted: bool,
    takeover: bool,
    terminated: bool,
    interaction_at: VecDeque<Duration>,
    protection_until: Duration,
    last_reply_at: Option<Duration>,
    last_played_sample: Option<u64>,
    unknown_position: bool,
    /// 音画任务与帧/设备时钟的一对一绑定；随撤权与终态一起释放。
    stage: AvatarStage,
}

impl Default for LiveDirector {
    fn default() -> Self {
        Self::new(DirectorPolicy::default())
    }
}

impl LiveDirector {
    pub fn new(policy: DirectorPolicy) -> Self {
        Self {
            policy,
            epoch: 1,
            next_permit: 1,
            active: None,
            muted: false,
            takeover: false,
            terminated: false,
            interaction_at: VecDeque::new(),
            protection_until: Duration::ZERO,
            last_reply_at: None,
            last_played_sample: None,
            unknown_position: false,
            stage: AvatarStage::default(),
        }
    }

    pub fn policy(&self) -> DirectorPolicy {
        self.policy
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn active_permit(&self) -> Option<Permit> {
        self.active
    }

    pub fn last_played_sample(&self) -> Option<u64> {
        self.last_played_sample
    }

    pub fn unknown_position(&self) -> bool {
        self.unknown_position
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    pub fn takeover(&self) -> bool {
        self.takeover
    }

    pub fn main_protection_active(&self, now: Duration) -> bool {
        now < self.protection_until
    }

    fn revoke_active(&mut self) -> Option<Permit> {
        let permit = self.active.take();
        if let Some(permit) = permit {
            self.stage.release(permit.id);
        }
        permit
    }

    fn clear_active(&mut self, permit_id: u64) {
        if self.active.is_some_and(|active| active.id == permit_id) {
            self.active = None;
        }
        self.stage.release(permit_id);
    }

    /// Safety controls always outrank ordinary arbitration and revoke the permit first.
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        if muted {
            self.revoke_active();
        }
    }

    pub fn set_takeover(&mut self, takeover: bool) {
        self.takeover = takeover;
        if takeover {
            self.revoke_active();
        }
    }

    pub fn terminate(&mut self) {
        self.terminated = true;
        self.revoke_active();
        self.interaction_at.clear();
        self.protection_until = Duration::ZERO;
    }

    /// A generation change invalidates every outstanding request and permit.
    pub fn bump_epoch(&mut self) -> u64 {
        self.revoke_active();
        self.epoch += 1;
        self.interaction_at.clear();
        self.protection_until = Duration::ZERO;
        self.last_reply_at = None;
        self.epoch
    }

    /// Pure arbitration query: no side effects, safe to call from readiness checks.
    pub fn can_grant(
        &self,
        now: Duration,
        req: DirectorRequest,
    ) -> Result<(), DirectorError> {
        if self.terminated {
            return Err(DirectorError::Terminated);
        }
        if self.muted {
            return Err(DirectorError::Muted);
        }
        if self.takeover {
            return Err(DirectorError::Takeover);
        }
        if req.epoch != self.epoch {
            return Err(DirectorError::StaleEpoch);
        }
        if now >= req.deadline {
            return Err(DirectorError::Expired);
        }
        // Idempotency: replay of the active request returns its original permit.
        if let Some(active) = self.active
            && active.request_id == req.request_id
            && active.epoch == req.epoch
        {
            return Ok(());
        }
        if self.active.is_some() || self.stage.is_bound() {
            return Err(DirectorError::SlotBusy);
        }
        if self.unknown_position {
            return Err(DirectorError::MainProtected);
        }
        if self.main_protection_active(now) && req.task != DirectorTask::Narration {
            return Err(DirectorError::MainProtected);
        }
        if req.task == DirectorTask::AutoSocial && req.has_mainline {
            return Err(DirectorError::MainProtected);
        }
        if req.task == DirectorTask::Reply {
            if self
                .last_reply_at
                .is_some_and(|at| now.saturating_sub(at) < self.policy.reply_spacing)
            {
                return Err(DirectorError::ReplySpacing);
            }
            let active_window = self
                .interaction_at
                .iter()
                .copied()
                .filter(|at| now.saturating_sub(*at) <= self.policy.burst_window)
                .count();
            if active_window >= self.policy.burst_limit as usize {
                return Err(DirectorError::BurstLimit);
            }
        }
        Ok(())
    }

    /// Records the single active permit. The host calls this only after a successful
    /// device start, so a failed synthesis never leaves a phantom permit.
    pub fn commit_grant(
        &mut self,
        now: Duration,
        req: DirectorRequest,
    ) -> Result<Permit, DirectorError> {
        self.can_grant(now, req)?;
        if let Some(active) = self.active
            && active.request_id == req.request_id
            && active.epoch == req.epoch
        {
            return Ok(active);
        }
        let permit = Permit {
            id: self.next_permit,
            request_id: req.request_id,
            task: req.task,
            epoch: req.epoch,
            issued_at: now,
            expires_at: req.deadline,
        };
        self.next_permit += 1;
        self.active = Some(permit);
        if req.task == DirectorTask::Reply {
            while self
                .interaction_at
                .front()
                .is_some_and(|at| now.saturating_sub(*at) > self.policy.burst_window)
            {
                self.interaction_at.pop_front();
            }
            self.interaction_at.push_back(now);
            self.last_reply_at = Some(now);
            if self.interaction_at.len() >= self.policy.burst_limit as usize {
                self.protection_until = now + self.policy.main_protection;
            }
        }
        Ok(permit)
    }

    /// Normalizes device receipts. Only a complete receipt with exact positive samples
    /// finishes a task; partial and unknown positions block automatic resumption.
    pub fn settle(&mut self, receipt: PlaybackReceipt) -> Result<(), DirectorError> {
        let Some(active) = self.active else {
            return Err(DirectorError::StaleReceipt);
        };
        if active.id != receipt.permit_id || active.epoch != receipt.epoch {
            return Err(DirectorError::StaleReceipt);
        }
        match receipt.state {
            PlaybackState::Submitted | PlaybackState::Playing => Ok(()),
            PlaybackState::Partial => {
                self.last_played_sample = Some(receipt.played_samples);
                self.clear_active(active.id);
                Ok(())
            }
            // No audio was produced and no position advanced: release the slot
            // without turning the next automatic task into a mainline stop.
            PlaybackState::Aborted => {
                self.clear_active(active.id);
                Ok(())
            }
            PlaybackState::Unknown => {
                self.unknown_position = true;
                self.clear_active(active.id);
                Ok(())
            }
            PlaybackState::Complete => {
                if receipt.expected_samples == 0
                    || receipt.played_samples != receipt.expected_samples
                {
                    self.last_played_sample = Some(receipt.played_samples);
                    self.clear_active(active.id);
                    return Err(DirectorError::IncompleteSamples);
                }
                self.last_played_sample = Some(receipt.played_samples);
                self.clear_active(active.id);
                Ok(())
            }
        }
    }

    /// Binds the committed permit to the frame/device clock of one AV task.
    /// The binding only succeeds for the active permit's epoch; any revocation or
    /// terminal receipt releases it so stale frames can never be accepted again.
    pub fn bind_visual(
        &mut self,
        permit_id: u64,
        clock: VisualClock,
    ) -> Result<(), StageError> {
        if self.muted || self.takeover || self.terminated {
            return Err(StageError::StalePermit);
        }
        let Some(active) = self.active else {
            return Err(StageError::NoPermit);
        };
        if active.id != permit_id || active.epoch != clock.epoch {
            return Err(StageError::StalePermit);
        }
        self.stage.bind(permit_id, clock)
    }

    /// Whether a frame/audio sample from `clock` still belongs to the one active AV task.
    pub fn accepts_visual(&self, clock: VisualClock) -> bool {
        !self.muted && !self.takeover && !self.terminated && self.stage.accepts(self.epoch, clock)
    }

    pub fn bound_visual(&self) -> Option<VisualClock> {
        self.stage.bound().map(|(_, clock)| clock)
    }

    /// Bounded spoken-review admission, shared by the inbox clock and director.
    pub fn spoken_admission_open(&self, pending: usize) -> bool {
        pending < self.policy.spoken_queue_limit
    }
}

#[cfg(test)]
mod director_tests {
    use super::*;

    fn req(id: u64, task: DirectorTask, now: Duration) -> DirectorRequest {
        DirectorRequest {
            request_id: id,
            epoch: 1,
            task,
            has_mainline: true,
            deadline: now + Duration::from_secs(60),
        }
    }

    fn complete(permit: Permit, samples: u64) -> PlaybackReceipt {
        PlaybackReceipt {
            permit_id: permit.id,
            epoch: permit.epoch,
            state: PlaybackState::Complete,
            played_samples: samples,
            expected_samples: samples,
        }
    }

    #[test]
    fn single_permit_and_idempotent_repeat() {
        let mut d = LiveDirector::default();
        let t = Duration::from_secs(1);
        let first = d
            .commit_grant(t, req(1, DirectorTask::Narration, t))
            .unwrap();
        assert_eq!(
            d.commit_grant(t, req(1, DirectorTask::Narration, t))
                .unwrap(),
            first
        );
        assert_eq!(
            d.commit_grant(t, req(2, DirectorTask::Reply, t)),
            Err(DirectorError::SlotBusy)
        );
        assert!(d.settle(complete(first, 100)).is_ok());
        assert!(d.active_permit().is_none());
    }

    #[test]
    fn bounded_queues_under_257_burst() {
        let mut d = LiveDirector::default();
        assert!(d.spoken_admission_open(3));
        assert!(!d.spoken_admission_open(4));
        let now = Duration::from_secs(1);
        // 257 concurrent commit requests still produce exactly one active permit.
        let mut first = None;
        for id in 1..=257 {
            let mut r = req(id, DirectorTask::Reply, now);
            r.deadline = now + Duration::from_secs(1);
            if let Ok(permit) = d.commit_grant(now, r) {
                assert!(first.replace(permit).is_none());
            }
        }
        assert!(first.is_some());
    }

    #[test]
    fn third_interaction_protects_mainline_for_thirty_seconds() {
        let mut d = LiveDirector::default();
        let mut now = Duration::from_secs(1);
        for id in 1..=3 {
            let permit = d
                .commit_grant(now, req(id, DirectorTask::Reply, now))
                .unwrap();
            assert!(d.settle(complete(permit, 100)).is_ok());
            now += d.policy().reply_spacing;
        }
        assert!(d.main_protection_active(now));
        assert_eq!(
            d.can_grant(now, req(4, DirectorTask::Reply, now)),
            Err(DirectorError::MainProtected)
        );
        assert_eq!(
            d.can_grant(now, req(5, DirectorTask::AutoSocial, now)),
            Err(DirectorError::MainProtected)
        );
        assert!(
            d.can_grant(now, req(6, DirectorTask::Narration, now))
                .is_ok()
        );
        now += d.policy().main_protection;
        assert!(!d.main_protection_active(now));
        // The 60-second interaction window still bounds replies independently.
        assert_eq!(
            d.can_grant(now, req(7, DirectorTask::Reply, now)),
            Err(DirectorError::BurstLimit)
        );
        now += d.policy().burst_window;
        assert!(d.can_grant(now, req(8, DirectorTask::Reply, now)).is_ok());
    }

    #[test]
    fn sixty_second_window_and_spacing_bound_interaction() {
        let mut d = LiveDirector::default();
        let now = Duration::from_secs(1);
        let first = d
            .commit_grant(now, req(1, DirectorTask::Reply, now))
            .unwrap();
        assert!(d.settle(complete(first, 10)).is_ok());
        assert_eq!(
            d.can_grant(
                now + Duration::from_secs(9),
                req(2, DirectorTask::Reply, now + Duration::from_secs(60))
            ),
            Err(DirectorError::ReplySpacing)
        );
        let later = now + d.policy().burst_window + Duration::from_secs(1);
        assert!(
            d.can_grant(later, req(3, DirectorTask::Reply, later))
                .is_ok()
        );
    }

    #[test]
    fn safety_controls_revoke_and_epoch_blocks_late_results() {
        let mut d = LiveDirector::default();
        let now = Duration::from_secs(1);
        let permit = d
            .commit_grant(now, req(1, DirectorTask::Narration, now))
            .unwrap();
        d.set_muted(true);
        assert!(d.active_permit().is_none());
        assert_eq!(
            d.settle(complete(permit, 10)),
            Err(DirectorError::StaleReceipt)
        );
        assert_eq!(
            d.can_grant(now, req(2, DirectorTask::Narration, now)),
            Err(DirectorError::Muted)
        );
        d.set_muted(false);
        d.set_takeover(true);
        assert_eq!(
            d.can_grant(now, req(3, DirectorTask::Reply, now)),
            Err(DirectorError::Takeover)
        );
        d.set_takeover(false);
        d.bump_epoch();
        let mut stale = req(4, DirectorTask::Narration, now);
        stale.epoch = 1;
        assert_eq!(d.can_grant(now, stale), Err(DirectorError::StaleEpoch));
        d.terminate();
        assert_eq!(
            d.can_grant(now, req(5, DirectorTask::Narration, now)),
            Err(DirectorError::Terminated)
        );
    }

    #[test]
    fn expired_and_partial_or_unknown_receipts_never_advance() {
        let mut d = LiveDirector::default();
        let now = Duration::from_secs(10);
        let mut expired = req(1, DirectorTask::Reply, now);
        expired.deadline = now;
        assert_eq!(d.can_grant(now, expired), Err(DirectorError::Expired));

        let permit = d
            .commit_grant(now, req(2, DirectorTask::Narration, now))
            .unwrap();
        let partial = PlaybackReceipt {
            permit_id: permit.id,
            epoch: permit.epoch,
            state: PlaybackState::Partial,
            played_samples: 7,
            expected_samples: 100,
        };
        assert!(d.settle(partial).is_ok());
        assert_eq!(d.last_played_sample(), Some(7));
        assert!(!d.unknown_position());

        let permit = d
            .commit_grant(
                now + Duration::from_secs(1),
                req(3, DirectorTask::Narration, now + Duration::from_secs(1)),
            )
            .unwrap();
        let unknown = PlaybackReceipt {
            permit_id: permit.id,
            epoch: permit.epoch,
            state: PlaybackState::Unknown,
            played_samples: 0,
            expected_samples: 0,
        };
        assert!(d.settle(unknown).is_ok());
        assert!(d.unknown_position());
        assert_eq!(
            d.can_grant(
                now + Duration::from_secs(2),
                req(4, DirectorTask::Narration, now + Duration::from_secs(2))
            ),
            Err(DirectorError::MainProtected)
        );
    }

    #[test]
    fn aborted_receipt_releases_permit_without_unknown_position() {
        let mut d = LiveDirector::default();
        let now = Duration::from_secs(10);
        let permit = d
            .commit_grant(now, req(1, DirectorTask::Reply, now))
            .unwrap();
        assert!(
            d.settle(PlaybackReceipt {
                permit_id: permit.id,
                epoch: permit.epoch,
                state: PlaybackState::Aborted,
                played_samples: 0,
                expected_samples: 0,
            })
            .is_ok()
        );
        assert!(d.active_permit().is_none());
        assert!(!d.unknown_position());
        assert_eq!(d.last_played_sample(), None);
        assert!(
            d.can_grant(
                now + Duration::from_secs(11),
                req(2, DirectorTask::Reply, now + Duration::from_secs(11))
            )
            .is_ok(),
            "an aborted reply without audio must not lock later automatic speech"
        );
    }

    #[test]
    fn complete_requires_exact_positive_samples() {
        let mut d = LiveDirector::default();
        let now = Duration::from_secs(1);
        let permit = d
            .commit_grant(now, req(1, DirectorTask::Narration, now))
            .unwrap();
        let short = PlaybackReceipt {
            permit_id: permit.id,
            epoch: permit.epoch,
            state: PlaybackState::Complete,
            played_samples: 90,
            expected_samples: 100,
        };
        assert_eq!(d.settle(short), Err(DirectorError::IncompleteSamples));
        assert_eq!(d.last_played_sample(), Some(90));
        assert!(d.active_permit().is_none());
    }

    fn visual(round: u64, epoch: u64, sequence: u64) -> VisualClock {
        VisualClock {
            round,
            epoch,
            request_sequence: sequence,
        }
    }

    #[test]
    fn visual_binding_requires_active_permit_and_matching_epoch() {
        let mut d = LiveDirector::default();
        let now = Duration::from_secs(1);
        assert_eq!(d.bind_visual(1, visual(3, 1, 1)), Err(StageError::NoPermit));
        let permit = d
            .commit_grant(now, req(1, DirectorTask::Reply, now))
            .unwrap();
        assert_eq!(
            d.bind_visual(permit.id + 1, visual(3, 1, 1)),
            Err(StageError::StalePermit)
        );
        assert_eq!(
            d.bind_visual(permit.id, visual(3, 2, 1)),
            Err(StageError::StalePermit)
        );
        assert_eq!(
            d.bind_visual(permit.id, visual(0, 1, 1)),
            Err(StageError::InvalidVisual)
        );
        assert!(d.bind_visual(permit.id, visual(3, 1, 1)).is_ok());
        // 同一许可同一时钟重复绑定幂等。
        assert!(d.bind_visual(permit.id, visual(3, 1, 1)).is_ok());
        assert_eq!(d.bound_visual(), Some(visual(3, 1, 1)));
    }

    #[test]
    fn bound_visual_accepts_only_same_task_clock_and_blocks_second_permit() {
        let mut d = LiveDirector::default();
        let now = Duration::from_secs(1);
        let permit = d
            .commit_grant(now, req(1, DirectorTask::Reply, now))
            .unwrap();
        d.bind_visual(permit.id, visual(3, 1, 1)).unwrap();
        assert!(d.accepts_visual(visual(3, 1, 1)));
        assert!(!d.accepts_visual(visual(4, 1, 1)));
        assert!(!d.accepts_visual(visual(3, 1, 2)));
        assert!(!d.accepts_visual(visual(3, 2, 1)));
        assert_eq!(
            d.can_grant(now, req(2, DirectorTask::Reply, now)),
            Err(DirectorError::SlotBusy)
        );
    }

    #[test]
    fn mute_takeover_terminate_and_epoch_release_visual_binding() {
        let now = Duration::from_secs(1);
        for control in 0..4 {
            let mut d = LiveDirector::default();
            let permit = d
                .commit_grant(now, req(1, DirectorTask::Reply, now))
                .unwrap();
            d.bind_visual(permit.id, visual(3, 1, 1)).unwrap();
            assert!(d.accepts_visual(visual(3, 1, 1)));
            match control {
                0 => d.set_muted(true),
                1 => d.set_takeover(true),
                2 => d.terminate(),
                _ => {
                    d.bump_epoch();
                }
            }
            assert!(d.bound_visual().is_none(), "control {control}");
            assert!(!d.accepts_visual(visual(3, 1, 1)), "control {control}");
            assert!(!d.accepts_visual(visual(3, 2, 1)), "control {control}");
        }
    }

    #[test]
    fn terminal_receipts_release_binding_and_next_task_rebinds() {
        let now = Duration::from_secs(1);
        for state in [
            PlaybackState::Partial,
            PlaybackState::Unknown,
            PlaybackState::Complete,
        ] {
            let mut d = LiveDirector::default();
            let permit = d
                .commit_grant(now, req(1, DirectorTask::Narration, now))
                .unwrap();
            d.bind_visual(permit.id, visual(3, 1, 1)).unwrap();
            let receipt = PlaybackReceipt {
                permit_id: permit.id,
                epoch: permit.epoch,
                state,
                played_samples: if state == PlaybackState::Complete {
                    100
                } else {
                    30
                },
                expected_samples: 100,
            };
            let _ = d.settle(receipt);
            assert!(d.bound_visual().is_none(), "{state:?}");
            assert!(!d.accepts_visual(visual(3, 1, 1)), "{state:?}");
            let later = now + Duration::from_secs(1);
            let next = d.commit_grant(later, req(2, DirectorTask::Narration, later));
            match state {
                PlaybackState::Unknown => {
                    // 未知位置阻断自动续播，旧时钟与新时钟都不得出声。
                    assert_eq!(next, Err(DirectorError::MainProtected));
                    assert!(!d.accepts_visual(visual(4, 1, 2)));
                }
                _ => {
                    let next = next.unwrap();
                    d.bind_visual(next.id, visual(4, 1, 2)).unwrap();
                    assert!(d.accepts_visual(visual(4, 1, 2)));
                    assert!(!d.accepts_visual(visual(3, 1, 1)));
                }
            }
        }
    }
}
