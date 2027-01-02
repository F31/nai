//! 收件箱的纯策略：审核候选的类型、生命周期、可见绑定与队列升降级。
//!
//! 宿主连接、评论桥接、数据库与窗口都不在这里；桌面壳与宿主只负责把结果
//! 应用到具体连接上（例如发布 disposition）。

use nai_contracts::studio_live::Event;
use nai_studio::danmaku_bridge::Comment;
use std::collections::VecDeque;
use std::time::Instant;

use crate::conversation::ConversationPreferences;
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

    /// 候选当前所属的社交类别；四类互斥，`None` 表示普通回复候选。
    pub fn social_kind(&self) -> Option<SocialKind> {
        if self.gift {
            Some(SocialKind::Gift)
        } else if self.welcome {
            Some(SocialKind::Welcome)
        } else if self.follow {
            Some(SocialKind::Follow)
        } else if self.like {
            Some(SocialKind::Like)
        } else {
            None
        }
    }

    /// 预览/确认时同时核对候选坐标、语音模式与（非混合）会话模式。
    pub fn matches_preview(
        &self,
        id: u32,
        slot: ReviewSlot,
        voice_mode: bool,
        conversation: bool,
        mixed: bool,
        now: Instant,
    ) -> bool {
        self.matches(id, slot.epoch, slot.request_sequence, slot.round, now)
            && self.voice_only == voice_mode
            && (mixed || self.conversation == conversation)
    }
}

/// 社交候选类别；决定候选 flag、来源与答复语义。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SocialKind {
    Gift,
    Welcome,
    Follow,
    Like,
}

impl SocialKind {
    /// 社交候选的回复来源：仅欢迎归为 `Welcome`，其余（礼物/关注/点赞）归为 `Thanks`。
    pub fn origin(self) -> ReplyOrigin {
        match self {
            Self::Welcome => ReplyOrigin::Welcome,
            _ => ReplyOrigin::Thanks,
        }
    }
}

/// 候选绑定的播放槽位坐标；语音模式为全零且 `voice_only=true`。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReviewSlot {
    pub round: u64,
    pub epoch: u64,
    pub request_sequence: u64,
    pub voice_only: bool,
}

impl ReviewSlot {
    pub fn voice() -> Self {
        Self {
            voice_only: true,
            ..Self::default()
        }
    }
}

/// 非语音模式下的已备播放视图快照（由调用方在控制器锁内读取）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlaybackView {
    pub round: u64,
    pub epoch: u64,
    pub request_sequence: u64,
    pub prepared_playing: bool,
}

/// 解析预览/确认候选的槽位：语音模式返回原点槽位，非语音模式必须绑定
/// 正在播放（`round != 0`）的已备回复，否则明确拒绝。
pub fn preview_slot(
    voice_mode: bool,
    queue_candidate: bool,
    voice_busy: bool,
    controller_busy: bool,
    playback: Option<PlaybackView>,
) -> Result<ReviewSlot, &'static str> {
    if voice_mode {
        if (!queue_candidate && voice_busy) || controller_busy {
            return Err("BUSY");
        }
        return Ok(ReviewSlot::voice());
    }
    let Some(playback) = playback else {
        return Err("REPLY_NOT_AVAILABLE");
    };
    if playback.round == 0 || !playback.prepared_playing {
        return Err("REPLY_NOT_AVAILABLE");
    }
    Ok(ReviewSlot {
        round: playback.round,
        epoch: playback.epoch,
        request_sequence: playback.request_sequence,
        voice_only: false,
    })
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

/// 审核槽位：同一时刻至多一个当前候选，其余按 FIFO 排队；候选编号单调递增。
///
/// 桌面壳只通过这里读写槽位，不能绕过过期清理、智能托管撤销与提升规则。
#[derive(Default)]
pub struct ReviewQueue {
    current: Option<LiveReview>,
    queued: VecDeque<LiveReview>,
    sequence: u32,
}

impl ReviewQueue {
    pub fn current(&self) -> Option<&LiveReview> {
        self.current.as_ref()
    }

    pub fn current_mut(&mut self) -> Option<&mut LiveReview> {
        self.current.as_mut()
    }

    pub fn is_occupied(&self) -> bool {
        self.current.is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.current.is_none() && self.queued.is_empty()
    }

    pub fn queued_len(&self) -> usize {
        self.queued.len()
    }

    /// 为下一条候选分配单调递增编号；耗尽时返回 `None`，不改变序号。
    pub fn next_id(&mut self) -> Option<u32> {
        let next = self.sequence.checked_add(1)?;
        self.sequence = next;
        Some(next)
    }

    pub fn set(&mut self, review: LiveReview) {
        self.current = Some(review);
    }

    pub fn clear(&mut self) {
        self.current = None;
    }

    pub fn take(&mut self) -> Option<LiveReview> {
        self.current.take()
    }

    pub fn take_if(&mut self, predicate: impl FnOnce(&LiveReview) -> bool) -> Option<LiveReview> {
        if self.current.as_ref().is_some_and(predicate) {
            self.current.take()
        } else {
            None
        }
    }

    pub fn push(&mut self, review: LiveReview) {
        self.queued.push_back(review);
    }

    /// 清理过期候选并提升队首；返回新当前候选的评论 id，供调用方发布 disposition。
    pub fn promote(&mut self, now: Instant) -> Option<u32> {
        promote_review(&mut self.current, &mut self.queued, now)
    }

    /// 关闭智能托管时撤销排队候选与仍受托管的当前候选，返回需要清理 disposition 的项。
    pub fn retire_smart_managed(&mut self) -> Vec<LiveReview> {
        let front = if self
            .current
            .as_ref()
            .is_some_and(|review| review.smart_managed)
        {
            self.current.take()
        } else {
            None
        };
        let mut retired: Vec<LiveReview> = self.queued.drain(..).collect();
        retired.extend(front);
        retired
    }
}

/// 模型不可用或失败时的兜底候选：沿用配置的拒绝话术，可自动播报。
pub fn fallback_review(
    preferences: &ConversationPreferences,
    id: u32,
    event: Comment,
) -> Option<LiveReview> {
    preferences.speak_refusal.then(|| LiveReview {
        review_window: None,
        origin: ReplyOrigin::ModelFallback,
        id,
        comment_id: event.id,
        revision: 0,
        answer: preferences.refusal_text(),
        event,
        round: 0,
        epoch: 0,
        request_sequence: 0,
        voice_only: true,
        semantic_question: None,
        conversation: true,
        gift: false,
        welcome: false,
        follow: false,
        like: false,
        smart_managed: true,
        social_members: Vec::new(),
    })
}

/// 社交预览候选：仅语音模式使用，绑定原点槽位。
pub fn social_preview(
    id: u32,
    comment_id: u32,
    answer: String,
    event: Comment,
    slot: ReviewSlot,
    conversation: bool,
    kind: SocialKind,
) -> LiveReview {
    LiveReview {
        review_window: None,
        id,
        comment_id,
        revision: 0,
        answer,
        event,
        round: slot.round,
        epoch: slot.epoch,
        request_sequence: slot.request_sequence,
        voice_only: true,
        semantic_question: None,
        origin: kind.origin(),
        conversation,
        gift: matches!(kind, SocialKind::Gift),
        welcome: matches!(kind, SocialKind::Welcome),
        follow: matches!(kind, SocialKind::Follow),
        like: matches!(kind, SocialKind::Like),
        smart_managed: false,
        social_members: Vec::new(),
    }
}

/// FAQ 预览/智能托管候选：不走会话模型，来源固定为 `Faq`。
pub fn faq_candidate(
    id: u32,
    comment_id: u32,
    revision: u32,
    answer: String,
    event: Comment,
    slot: ReviewSlot,
    smart_managed: bool,
) -> LiveReview {
    LiveReview {
        review_window: None,
        id,
        comment_id,
        revision,
        answer,
        event,
        round: slot.round,
        epoch: slot.epoch,
        request_sequence: slot.request_sequence,
        voice_only: slot.voice_only,
        semantic_question: None,
        origin: ReplyOrigin::Faq,
        conversation: false,
        gift: false,
        welcome: false,
        follow: false,
        like: false,
        smart_managed,
        social_members: Vec::new(),
    }
}

/// 语义匹配 FAQ 候选：语音模式原点槽位，携带命中的问题原文。
pub fn semantic_faq(
    id: u32,
    comment_id: u32,
    revision: u32,
    answer: String,
    semantic_question: String,
    event: Comment,
    smart_managed: bool,
) -> LiveReview {
    LiveReview {
        review_window: None,
        id,
        comment_id,
        revision,
        answer,
        event,
        round: 0,
        epoch: 0,
        request_sequence: 0,
        voice_only: true,
        semantic_question: Some(semantic_question),
        origin: ReplyOrigin::Faq,
        conversation: false,
        gift: false,
        welcome: false,
        follow: false,
        like: false,
        smart_managed,
        social_members: Vec::new(),
    }
}

/// 自由/业务聊天模型候选：语音模式原点槽位，非 FAQ 来源视为会话候选。
pub fn chat_review(
    id: u32,
    comment_id: u32,
    revision: u32,
    answer: String,
    semantic_question: Option<String>,
    event: Comment,
    origin: ReplyOrigin,
) -> LiveReview {
    LiveReview {
        review_window: None,
        id,
        comment_id,
        revision,
        answer,
        event,
        round: 0,
        epoch: 0,
        request_sequence: 0,
        voice_only: true,
        semantic_question,
        origin,
        conversation: origin != ReplyOrigin::Faq,
        gift: false,
        welcome: false,
        follow: false,
        like: false,
        smart_managed: true,
        social_members: Vec::new(),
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

    #[test]
    fn queue_owns_slot_identity_retirement_and_overflow() {
        let now = Instant::now();
        let mut queue = ReviewQueue::default();
        assert!(queue.is_empty() && !queue.is_occupied() && queue.queued_len() == 0);
        assert_eq!(queue.next_id(), Some(1));
        assert_eq!(queue.next_id(), Some(2));

        queue.set(review(2, 22));
        queue.push(review(3, 23));
        assert!(queue.is_occupied());
        assert!(!queue.is_empty());
        assert_eq!(queue.queued_len(), 1);
        assert_eq!(queue.current().map(|r| r.id), Some(2));
        assert_eq!(queue.promote(now), None);

        queue.clear();
        assert_eq!(queue.promote(now), Some(23));
        assert_eq!(queue.current().map(|r| r.id), Some(3));
        assert!(queue.queued_len() == 0);

        let mut manual = review(4, 24);
        manual.smart_managed = false;
        queue.set(manual);
        queue.push(review(5, 25));
        let retired = queue.retire_smart_managed();
        assert_eq!(retired.len(), 1);
        assert_eq!(retired[0].id, 5);
        assert!(queue.current().is_some() && queue.queued_len() == 0);
        assert!(queue.take_if(|review| review.smart_managed).is_none());
        assert_eq!(
            queue.take_if(|review| review.id == 4).map(|r| r.comment_id),
            Some(24)
        );
        assert!(!queue.is_occupied());

        queue.set(review(6, 26));
        assert_eq!(queue.retire_smart_managed().len(), 1);
        assert!(queue.is_empty());

        queue.sequence = u32::MAX;
        assert_eq!(queue.next_id(), None);
        assert_eq!(queue.sequence, u32::MAX);
    }

    #[test]
    fn fallback_candidate_speaks_configured_refusal_with_model_origin() {
        let defaults = ConversationPreferences::default();
        let candidate = fallback_review(&defaults, 5, Comment::pending(9))
            .expect("default preferences speak the fallback");
        assert_eq!(candidate.id, 5);
        assert_eq!(candidate.comment_id, 9);
        assert_eq!(candidate.revision, 0);
        assert_eq!(candidate.answer, crate::conversation::DEFAULT_REFUSAL);
        assert_eq!(candidate.origin, ReplyOrigin::ModelFallback);
        assert!(candidate.conversation && candidate.smart_managed && candidate.voice_only);
        assert_eq!(
            (candidate.round, candidate.epoch, candidate.request_sequence),
            (0, 0, 0)
        );
        assert!(!candidate.is_social());

        let custom = ConversationPreferences {
            refusal: "稍后请主播解答。".into(),
            ..Default::default()
        };
        assert_eq!(
            fallback_review(&custom, 1, Comment::pending(2))
                .map(|review| review.answer)
                .as_deref(),
            Some("稍后请主播解答。")
        );

        let silent = ConversationPreferences {
            speak_refusal: false,
            ..Default::default()
        };
        assert!(fallback_review(&silent, 1, Comment::pending(2)).is_none());
    }

    #[test]
    fn preview_slot_resolves_voice_and_prepared_playback_modes() {
        assert_eq!(
            preview_slot(true, false, false, false, None),
            Ok(ReviewSlot::voice())
        );
        assert_eq!(preview_slot(true, false, true, false, None), Err("BUSY"));
        assert_eq!(
            preview_slot(true, true, true, false, None),
            Ok(ReviewSlot::voice())
        );
        assert_eq!(preview_slot(true, true, false, true, None), Err("BUSY"));
        assert_eq!(
            preview_slot(false, false, false, false, None),
            Err("REPLY_NOT_AVAILABLE")
        );
        for (round, playing) in [(0, true), (3, false)] {
            let playback = PlaybackView {
                round,
                epoch: 4,
                request_sequence: 9,
                prepared_playing: playing,
            };
            assert_eq!(
                preview_slot(false, false, false, false, Some(playback)),
                Err("REPLY_NOT_AVAILABLE")
            );
        }
        let playback = PlaybackView {
            round: 3,
            epoch: 4,
            request_sequence: 9,
            prepared_playing: true,
        };
        assert_eq!(
            preview_slot(false, false, false, false, Some(playback)),
            Ok(ReviewSlot {
                round: 3,
                epoch: 4,
                request_sequence: 9,
                voice_only: false,
            })
        );
    }

    #[test]
    fn preview_constructors_preserve_candidate_shapes() {
        let event = Comment::pending(70);
        let social = social_preview(
            7,
            70,
            "谢谢支持".into(),
            event.clone(),
            ReviewSlot::voice(),
            true,
            SocialKind::Gift,
        );
        assert_eq!(social.social_kind(), Some(SocialKind::Gift));
        assert_eq!(social.origin, ReplyOrigin::Thanks);
        assert!(social.gift && !social.welcome && social.conversation && social.voice_only);
        assert!(!social.smart_managed && social.revision == 0);
        assert_eq!(
            social.social_kind().map(SocialKind::origin),
            Some(ReplyOrigin::Thanks)
        );
        assert_eq!(SocialKind::Welcome.origin(), ReplyOrigin::Welcome);

        let slot = ReviewSlot {
            round: 3,
            epoch: 4,
            request_sequence: 9,
            voice_only: false,
        };
        let faq = faq_candidate(8, 70, 2, "答复".into(), event, slot, true);
        assert_eq!(faq.origin, ReplyOrigin::Faq);
        assert!(faq.smart_managed && !faq.conversation && !faq.voice_only);
        assert_eq!((faq.round, faq.epoch, faq.request_sequence), (3, 4, 9));
        assert_eq!(faq.semantic_question, None);
        assert_eq!(faq.social_kind(), None);

        let semantic = semantic_faq(
            9,
            70,
            2,
            "答复".into(),
            "有什么节目".into(),
            Comment::pending(70),
            true,
        );
        assert!(semantic.voice_only && semantic.smart_managed && !semantic.conversation);
        assert_eq!(semantic.semantic_question.as_deref(), Some("有什么节目"));
        assert_eq!(
            (semantic.round, semantic.epoch, semantic.request_sequence),
            (0, 0, 0)
        );

        let chat = chat_review(
            10,
            70,
            0,
            "晚上好".into(),
            None,
            Comment::pending(70),
            ReplyOrigin::Model,
        );
        assert!(chat.voice_only && chat.smart_managed && chat.conversation);
        let faq_chat = chat_review(
            11,
            70,
            2,
            "答复".into(),
            Some("A款规格".into()),
            Comment::pending(70),
            ReplyOrigin::Faq,
        );
        assert!(!faq_chat.conversation);
        assert_eq!(faq_chat.semantic_question.as_deref(), Some("A款规格"));
    }

    #[test]
    fn preview_validation_checks_slot_mode_and_conversation() {
        let now = Instant::now();
        let mut candidate = faq_candidate(
            7,
            70,
            1,
            "答复".into(),
            Comment::pending(70),
            ReviewSlot {
                round: 3,
                epoch: 4,
                request_sequence: 9,
                voice_only: false,
            },
            false,
        );
        assert!(candidate.matches_preview(
            7,
            ReviewSlot {
                round: 3,
                epoch: 4,
                request_sequence: 9,
                voice_only: false,
            },
            false,
            false,
            false,
            now
        ));
        // 语音模式标记不一致或会话模式不匹配（非混合）时拒绝。
        assert!(!candidate.matches_preview(
            7,
            ReviewSlot {
                round: 3,
                epoch: 4,
                request_sequence: 9,
                voice_only: false,
            },
            true,
            false,
            false,
            now
        ));
        assert!(!candidate.matches_preview(
            7,
            ReviewSlot {
                round: 3,
                epoch: 4,
                request_sequence: 9,
                voice_only: false,
            },
            false,
            true,
            false,
            now
        ));
        assert!(candidate.matches_preview(
            7,
            ReviewSlot {
                round: 3,
                epoch: 4,
                request_sequence: 9,
                voice_only: false,
            },
            false,
            true,
            true,
            now
        ));
        candidate.event.expires = now;
        assert!(!candidate.matches_preview(
            7,
            ReviewSlot {
                round: 3,
                epoch: 4,
                request_sequence: 9,
                voice_only: false,
            },
            false,
            false,
            false,
            now
        ));
    }
}
