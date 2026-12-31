//! 收件箱的纯策略：审核候选的类型、生命周期、可见绑定与队列升降级。
//!
//! 宿主连接、评论桥接、数据库与窗口都不在这里；桌面壳与宿主只负责把结果
//! 应用到具体连接上（例如发布 disposition）。

use nai_contracts::studio_live::Event;
use nai_studio::danmaku_bridge::Comment;
use std::collections::VecDeque;
use std::time::Instant;

use crate::reply::ReplyOrigin;

/// 音画设备视图是否正在播放一条已准备好的回复。
pub fn faq_playing(view: &Event) -> bool {
    view.busy
        && matches!(
            view.code.as_str(),
            "PLAYING_PREPARED" | "REPLY_ANSWER_PLAYED"
        )
}

/// 审核候选所绑定的音画播放坐标。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AvatarBinding {
    pub round: u64,
    pub epoch: u64,
    pub sequence: u64,
}

impl AvatarBinding {
    pub fn capture(round: u64, view: &Event) -> Option<Self> {
        (round != 0 && view.content_prepared && faq_playing(view)).then_some(Self {
            round,
            epoch: view.epoch,
            sequence: view.request_sequence,
        })
    }
}

/// 已提交到音画设备、等待播完回执的回复。
pub struct AvatarReply {
    pub id: u32,
    pub origin: ReplyOrigin,
    pub answer: Option<String>,
    pub expires: Instant,
}

/// 等待人工或自动确认的一条回复候选。
#[derive(Clone, serde::Serialize)]
pub struct LiveReview {
    #[serde(skip)]
    pub review_window: Option<(Instant, Instant)>,
    #[serde(skip)]
    pub origin: ReplyOrigin,
    pub id: u32,
    pub comment_id: u32,
    pub revision: u32,
    pub answer: String,
    #[serde(skip)]
    pub event: Comment,
    #[serde(skip)]
    pub round: u64,
    #[serde(skip)]
    pub epoch: u64,
    #[serde(skip)]
    pub request_sequence: u64,
    #[serde(skip)]
    pub voice_only: bool,
    pub semantic_question: Option<String>,
    pub conversation: bool,
    pub gift: bool,
    pub welcome: bool,
    pub follow: bool,
    pub like: bool,
    #[serde(skip)]
    pub smart_managed: bool,
    #[serde(skip)]
    pub social_members: Vec<u32>,
}

impl LiveReview {
    pub fn matches(&self, id: u32, epoch: u64, sequence: u64, round: u64, now: Instant) -> bool {
        self.id == id
            && self.event.expires > now
            && self.epoch == epoch
            && self.request_sequence == sequence
            && self.round == round
    }

    pub fn is_expired(&self, now: Instant) -> bool {
        self.event.expires <= now
    }

    pub fn is_social(&self) -> bool {
        self.gift || self.welcome || self.follow || self.like
    }
}

/// 入队时把音画绑定与智能等待窗口落到候选上。
pub fn stamp_review(
    review: &mut LiveReview,
    binding: Option<AvatarBinding>,
    inflight_comment: Option<u32>,
    smart_started: Option<Instant>,
    now: Instant,
) {
    if let Some(binding) = binding {
        review.voice_only = false;
        review.epoch = binding.epoch;
        review.round = binding.round;
        review.request_sequence = binding.sequence;
    }
    if inflight_comment == Some(review.comment_id) {
        review.review_window = smart_started.map(|start| (start, now));
    }
}

/// 清理已过期候选，并在当前槽位空闲时把队首提升为当前候选。
/// 返回新提升候选的评论 id，供调用方发布 `candidate` disposition。
pub fn promote_review(
    current: &mut Option<LiveReview>,
    queued: &mut VecDeque<LiveReview>,
    now: Instant,
) -> Option<u32> {
    queued.retain(|review| !review.is_expired(now));
    if current
        .as_ref()
        .is_some_and(|review| review.is_expired(now))
    {
        *current = None;
    }
    if current.is_none() {
        let review = queued.pop_front()?;
        let comment_id = review.comment_id;
        *current = Some(review);
        return Some(comment_id);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn review(id: u32, comment_id: u32) -> LiveReview {
        LiveReview {
            review_window: None,
            origin: ReplyOrigin::Faq,
            id,
            comment_id,
            revision: 1,
            answer: format!("答复{id}"),
            event: Comment::pending(comment_id),
            round: 0,
            epoch: 0,
            request_sequence: 0,
            voice_only: true,
            semantic_question: None,
            conversation: false,
            gift: false,
            welcome: false,
            follow: false,
            like: false,
            smart_managed: true,
            social_members: Vec::new(),
        }
    }

    fn view(code: &str, busy: bool, prepared: bool) -> Event {
        Event {
            busy,
            content_prepared: prepared,
            code: code.into(),
            epoch: 4,
            request_sequence: 9,
            ..Default::default()
        }
    }

    #[test]
    fn prepared_playback_requires_busy_and_a_prepared_code() {
        for code in ["PLAYING_PREPARED", "REPLY_ANSWER_PLAYED"] {
            assert!(faq_playing(&view(code, true, true)));
            assert!(!faq_playing(&view(code, false, true)));
        }
        for code in ["PLAYING", "IDLE", "REPLY_ANSWER_QUEUED"] {
            assert!(!faq_playing(&view(code, true, true)));
        }
    }

    #[test]
    fn avatar_binding_captures_only_prepared_rounds() {
        let idle = view("PLAYING_PREPARED", true, false);
        assert!(AvatarBinding::capture(3, &idle).is_none());
        let playing = view("PLAYING_PREPARED", true, true);
        assert!(AvatarBinding::capture(0, &playing).is_none());
        assert_eq!(
            AvatarBinding::capture(3, &playing),
            Some(AvatarBinding {
                round: 3,
                epoch: 4,
                sequence: 9
            })
        );
        assert!(AvatarBinding::capture(3, &view("IDLE", false, true)).is_none());
    }

    #[test]
    fn review_matches_require_slot_epoch_sequence_round_and_live_deadline() {
        let now = Instant::now();
        let candidate = review(7, 70);
        assert!(candidate.matches(7, 0, 0, 0, now));
        assert!(!candidate.matches(8, 0, 0, 0, now));
        assert!(!candidate.matches(7, 1, 0, 0, now));
        assert!(!candidate.matches(7, 0, 1, 0, now));
        assert!(!candidate.matches(7, 0, 0, 1, now));
        let mut expired = candidate.clone();
        expired.event.expires = now;
        assert!(expired.is_expired(now));
        assert!(!expired.matches(7, 0, 0, 0, now));
        assert!(!candidate.is_social());
        let mut gift = candidate.clone();
        gift.gift = true;
        assert!(gift.is_social());
    }

    #[test]
    fn stamping_binds_avatar_coordinates_and_the_smart_wait_window() {
        let now = Instant::now();
        let started = now - Duration::from_millis(50);
        let binding = AvatarBinding {
            round: 3,
            epoch: 4,
            sequence: 9,
        };
        let mut bound = review(1, 20);
        stamp_review(&mut bound, Some(binding), Some(20), Some(started), now);
        assert!(!bound.voice_only);
        assert_eq!(
            (bound.round, bound.epoch, bound.request_sequence),
            (3, 4, 9)
        );
        assert_eq!(bound.review_window, Some((started, now)));

        let mut plain = review(2, 21);
        stamp_review(&mut plain, None, Some(20), Some(started), now);
        assert!(plain.voice_only);
        assert_eq!(
            (plain.round, plain.epoch, plain.request_sequence),
            (0, 0, 0)
        );
        assert!(plain.review_window.is_none());
    }

    #[test]
    fn promotion_retires_expired_reviews_and_promotes_the_oldest_live_one() {
        let now = Instant::now();
        let mut current = None;
        let mut queued = VecDeque::new();
        let mut expired = review(1, 11);
        expired.event.expires = now;
        queued.push_back(expired);
        queued.push_back(review(2, 12));
        queued.push_back(review(3, 13));

        assert_eq!(promote_review(&mut current, &mut queued, now), Some(12));
        assert_eq!(current.as_ref().map(|r| r.id), Some(2));
        assert_eq!(queued.len(), 1);

        // 当前候选仍有效时只清理过期队列项，不提升新候选。
        let mut late = review(4, 14);
        late.event.expires = now;
        queued.push_back(late);
        assert_eq!(promote_review(&mut current, &mut queued, now), None);
        assert_eq!(current.as_ref().map(|r| r.id), Some(2));
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].id, 3);

        // 当前候选过期后由队首接替；槽位与队列都空时清空槽位并返回 None。
        current.as_mut().unwrap().event.expires = now;
        assert_eq!(promote_review(&mut current, &mut queued, now), Some(13));
        assert_eq!(current.as_ref().map(|r| r.id), Some(3));
        assert!(queued.is_empty());
        current.as_mut().unwrap().event.expires = now;
        assert_eq!(promote_review(&mut current, &mut queued, now), None);
        assert!(current.is_none());
        queued.push_back(review(5, 15));
        assert_eq!(promote_review(&mut current, &mut queued, now), Some(15));
        assert_eq!(current.as_ref().map(|r| r.comment_id), Some(15));
    }
}
