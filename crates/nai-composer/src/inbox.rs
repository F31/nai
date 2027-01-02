//! 收件箱的纯策略：审核候选的类型、生命周期、可见绑定与队列升降级。
//!
//! 宿主连接、评论桥接、数据库与窗口都不在这里；桌面壳与宿主只负责把结果
//! 应用到具体连接上（例如发布 disposition）。

use nai_contracts::studio_live::Event;
use nai_studio::danmaku_bridge::Comment;
use nai_studio::gift_thanks;
use std::collections::VecDeque;
use std::time::Instant;

use crate::conversation::{ConversationMode, ConversationPreferences};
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

    /// 当前候选是否占用普通预览入口：社交候选或智能托管候选且尚未过期。
    pub fn blocks_preview(&self, now: Instant) -> bool {
        (self.is_social() || self.smart_managed) && self.event.expires > now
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

/// 场控收件箱动作；桌面壳按 IPC 形状原样反序列化，这里只承载判定，不含宿主副作用。
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveInboxAction {
    Start,
    StartVoice,
    StartChat,
    StartMixed,
    ConfigureAddress,
    ConfigureGifts,
    ConfigureConversation,
    Stop,
    Status,
    Tick,
    Preview,
    PreviewGift,
    PreviewWelcome,
    PreviewFollow,
    PreviewLike,
    Confirm,
    EnableAvatar,
    EnableSmart,
    DisableSmart,
    EnableAutoSpeak,
    DisableAutoSpeak,
    EnableAutoGifts,
    DisableAutoGifts,
    EnableAutoWelcome,
    DisableAutoWelcome,
    EnableAutoFollow,
    DisableAutoFollow,
    EnableAutoLikes,
    DisableAutoLikes,
}

/// 开播动作对应的会话状态组合。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InboxMode {
    pub voice_mode: bool,
    pub conversation: bool,
    pub mixed: bool,
}

impl LiveInboxAction {
    /// 会话模式对应的开播动作：业务走语音，闲聊走语音会话，混合走语音会话加混合路由。
    pub fn start_for(mode: ConversationMode) -> Self {
        match mode {
            ConversationMode::Business => Self::StartVoice,
            ConversationMode::Chat => Self::StartChat,
            ConversationMode::Mixed => Self::StartMixed,
        }
    }

    /// 开播动作的会话状态；非开播动作返回 `None`。
    pub fn mode(self) -> Option<InboxMode> {
        Some(match self {
            Self::Start => InboxMode {
                voice_mode: false,
                conversation: false,
                mixed: false,
            },
            Self::StartVoice => InboxMode {
                voice_mode: true,
                conversation: false,
                mixed: false,
            },
            Self::StartChat => InboxMode {
                voice_mode: true,
                conversation: true,
                mixed: false,
            },
            Self::StartMixed => InboxMode {
                voice_mode: true,
                conversation: true,
                mixed: true,
            },
            _ => return None,
        })
    }

    /// 需要与私密排练切换互斥的动作；状态查询、Tick、停止与关闭类动作不取排练锁。
    pub fn takes_trial(self) -> bool {
        matches!(
            self,
            Self::Start
                | Self::StartVoice
                | Self::StartChat
                | Self::StartMixed
                | Self::ConfigureAddress
                | Self::Preview
                | Self::PreviewGift
                | Self::PreviewWelcome
                | Self::PreviewFollow
                | Self::PreviewLike
                | Self::Confirm
                | Self::EnableAvatar
                | Self::EnableSmart
                | Self::EnableAutoSpeak
                | Self::EnableAutoGifts
                | Self::EnableAutoWelcome
                | Self::EnableAutoFollow
                | Self::EnableAutoLikes
        )
    }

    /// 社交预览动作（礼物/欢迎/关注/点赞）。
    pub fn is_social_preview(self) -> bool {
        matches!(
            self,
            Self::PreviewGift | Self::PreviewWelcome | Self::PreviewFollow | Self::PreviewLike
        )
    }

    /// 预览类动作（普通 FAQ 预览与四类社交预览）。
    pub fn is_preview(self) -> bool {
        self == Self::Preview || self.is_social_preview()
    }

    /// 社交预览动作对应的社交类别；非社交动作返回 `None`。
    pub fn social_kind(self) -> Option<SocialKind> {
        match self {
            Self::PreviewGift => Some(SocialKind::Gift),
            Self::PreviewWelcome => Some(SocialKind::Welcome),
            Self::PreviewFollow => Some(SocialKind::Follow),
            Self::PreviewLike => Some(SocialKind::Like),
            _ => None,
        }
    }
}

/// 自动社交候选预览/确认失败后的处置分类。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AutoSocialFailure {
    /// 争用或过期：保留评论处置，仅当当前候选正是该社交事件时撤销候选。
    Contended,
    /// 其他失败：清理候选槽位，并把参与事件交回人工。
    NeedsHuman,
}

/// 自动社交链路错误码分类：`BUSY` 与两类过期视为争用，其余交回人工。
pub fn auto_social_failure(reason: &str) -> AutoSocialFailure {
    if matches!(
        reason,
        "BUSY" | "LIVE_REVIEW_STALE" | "BRIDGE_COMMENT_STALE"
    ) {
        AutoSocialFailure::Contended
    } else {
        AutoSocialFailure::NeedsHuman
    }
}

/// 开播前的占用判定：排练占用优先于语音设备占用，语音模式下再查排练音频。
/// 控制器选择与忙检查由宿主在锁内继续完成。
pub fn start_admission(
    trial_opened: bool,
    voice_busy: bool,
    voice_mode: bool,
    trial_audio_busy: bool,
) -> Result<(), &'static str> {
    if trial_opened {
        return Err("TRIAL_ACTIVE");
    }
    if voice_busy {
        return Err("LIVE_VOICE_ACTIVE");
    }
    if voice_mode && trial_audio_busy {
        return Err("TRIAL_ACTIVE");
    }
    Ok(())
}

/// 开启智能场控或自动播报的共同前置：排练占用优先于语音模式与桥接缺失。
pub fn smart_enable_admission(
    trial_opened: bool,
    voice_mode: bool,
    bridge_running: bool,
) -> Result<(), &'static str> {
    if trial_opened {
        return Err("TRIAL_ACTIVE");
    }
    if !voice_mode || !bridge_running {
        return Err("BRIDGE_DISABLED");
    }
    Ok(())
}

/// 开启自动礼物/欢迎/关注/点赞的前置：仅语音模式且桥接运行中，礼物还要求桥接未否认礼物能力。
pub fn auto_social_enable_admission(
    trial_opened: bool,
    voice_mode: bool,
    bridge_running: bool,
    gifts: bool,
    gift_unsupported: bool,
) -> Result<(), &'static str> {
    if trial_opened || !voice_mode || !bridge_running || (gifts && gift_unsupported) {
        return Err("GIFT_AUTO_UNAVAILABLE");
    }
    Ok(())
}

/// 开启音画自动回复的前置：排练、语音/讲稿、候选槽位、语义任务与智能场控任一占用即拒绝。
#[allow(clippy::too_many_arguments)]
pub fn avatar_enable_admission(
    trial_opened: bool,
    voice_mode: bool,
    voice_busy: bool,
    narrating: bool,
    reviews_occupied: bool,
    semantic_pending: bool,
    smart_review: bool,
) -> Result<(), &'static str> {
    if trial_opened
        || voice_mode
        || voice_busy
        || narrating
        || reviews_occupied
        || semantic_pending
        || smart_review
    {
        return Err("BUSY");
    }
    Ok(())
}

/// 预览/确认入口：排练占用为 `TRIAL_ACTIVE`；非确认动作遇到在途语义或智能任务为 `BUSY`。
pub fn review_action_admission(
    action: LiveInboxAction,
    trial_opened: bool,
    semantic_pending: bool,
    smart_inflight: bool,
) -> Result<(), &'static str> {
    if trial_opened {
        return Err("TRIAL_ACTIVE");
    }
    if action != LiveInboxAction::Confirm && (semantic_pending || smart_inflight) {
        return Err("BUSY");
    }
    Ok(())
}

/// 社交预览前置：仅语音模式且当前槽位没有未过期候选。
pub fn social_preview_admission(
    voice_mode: bool,
    current_active: bool,
) -> Result<(), &'static str> {
    if !voice_mode || current_active {
        return Err("BUSY");
    }
    Ok(())
}

/// FAQ 预览前置：手动预览不得覆盖阻塞中的预览；纯会话且非混合模式不提供 FAQ 预览。
pub fn faq_preview_admission(
    queue_candidate: bool,
    blocked_by_preview: bool,
    conversation: bool,
    mixed: bool,
) -> Result<(), &'static str> {
    if !queue_candidate && blocked_by_preview {
        return Err("BUSY");
    }
    if conversation && !mixed {
        return Err("REPLY_NOT_AVAILABLE");
    }
    Ok(())
}

/// 智能审核拉取队首的前置：音画候选待消化、队列满、语义在途或已有审核在途时不拉取。
pub fn smart_review_admission(
    voice_mode: bool,
    reviews_occupied: bool,
    avatar_reply_pending: bool,
    queue_limit_open: bool,
    semantic_pending: bool,
    smart_inflight: bool,
) -> bool {
    !((!voice_mode && (reviews_occupied || avatar_reply_pending))
        || !queue_limit_open
        || semantic_pending
        || smart_inflight)
}

/// 自动播报派发前置：已开启、无待结算的播放回报且设备不忙。
pub fn auto_speak_ready(auto_speak: bool, spoken_pending: bool, voice_busy: bool) -> bool {
    auto_speak && !spoken_pending && !voice_busy
}

/// 自动播报确认失败后的处置分类。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AutoSpeakFailure {
    /// 忙：保留候选，等待下一拍重试。
    Busy,
    /// 其他失败：清理候选并交回人工。
    NeedsHuman,
}

pub fn auto_speak_failure(reason: &str) -> AutoSpeakFailure {
    if reason == "BUSY" {
        AutoSpeakFailure::Busy
    } else {
        AutoSpeakFailure::NeedsHuman
    }
}

/// 社交候选确认前置：仍须语音模式且答复与当前群组合并结果一致。
pub fn social_confirm_admission(
    voice_mode: bool,
    answer_matches: bool,
) -> Result<(), &'static str> {
    if !voice_mode || !answer_matches {
        return Err("LIVE_REVIEW_STALE");
    }
    Ok(())
}

/// FAQ 候选确认前置：版本与答复文本都必须仍与候选一致。
pub fn faq_confirm_admission(
    revision_matches: bool,
    answer_matches: bool,
) -> Result<(), &'static str> {
    if !revision_matches || !answer_matches {
        return Err("LIVE_REVIEW_STALE");
    }
    Ok(())
}

/// 自动播报音画候选确认前置：托管候选必须仍绑定同一轮、开启自动播报、
/// 未占用音画回复且智能审核仍开启。
pub fn avatar_confirm_admission(
    smart_managed: bool,
    round_matches: bool,
    auto_speak: bool,
    avatar_reply_pending: bool,
    smart_review: bool,
) -> Result<(), &'static str> {
    if smart_managed && (!round_matches || !auto_speak || avatar_reply_pending || !smart_review) {
        return Err("LIVE_REVIEW_STALE");
    }
    Ok(())
}

/// 非语音确认前的视觉时钟前置：已绑定任务时只接受同一时钟，且轮次不得为 0。
pub fn visual_confirm_admission(
    visual_bound: bool,
    visual_accepted: bool,
    round: u64,
) -> Result<(), &'static str> {
    if visual_bound && !visual_accepted {
        return Err("LIVE_REVIEW_STALE");
    }
    if round == 0 {
        return Err("VISUAL_ROUND_INVALID");
    }
    Ok(())
}

/// 确认入口的来源前置：预览坐标仍匹配，直连桥接时事件仍未消失。
pub fn confirm_source_admission(
    preview_matches: bool,
    direct: bool,
    direct_event_present: bool,
) -> Result<(), &'static str> {
    if !preview_matches || (direct && !direct_event_present) {
        return Err("LIVE_REVIEW_STALE");
    }
    Ok(())
}

/// 按社交类别合并事件话术；点赞总数为 0 视为过期候选。
pub fn social_answer(
    kind: SocialKind,
    events: &[&Comment],
    policy: &gift_thanks::Policy,
) -> Result<String, &'static str> {
    match kind {
        SocialKind::Welcome => policy.welcome_answer(events),
        SocialKind::Follow => policy.follow_answer(events),
        SocialKind::Like => {
            let total = events
                .iter()
                .filter_map(|event| event.like())
                .fold(0u32, u32::saturating_add);
            if total == 0 {
                return Err("LIVE_REVIEW_STALE");
            }
            policy.like_answer(total)
        }
        SocialKind::Gift => policy.group_answer(events),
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

/// 从当前本地轮次与设备视图构造播放快照。
pub fn playback_view(round: u64, view: &Event) -> PlaybackView {
    PlaybackView {
        round,
        epoch: view.epoch,
        request_sequence: view.request_sequence,
        prepared_playing: faq_playing(view),
    }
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

    /// 自动播报确认前的候选选择：仅智能托管候选且自动播报就绪时返回编号与评论 id。
    pub fn auto_speak_candidate(
        &self,
        auto_speak: bool,
        spoken_pending: bool,
        voice_busy: bool,
    ) -> Option<(u32, u32)> {
        let current = self
            .current
            .as_ref()
            .filter(|review| review.smart_managed)?;
        auto_speak_ready(auto_speak, spoken_pending, voice_busy)
            .then_some((current.id, current.comment_id))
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

    #[test]
    fn actions_expose_mode_and_wire_shape() {
        assert_eq!(
            LiveInboxAction::start_for(ConversationMode::Business),
            LiveInboxAction::StartVoice
        );
        assert_eq!(
            LiveInboxAction::start_for(ConversationMode::Chat),
            LiveInboxAction::StartChat
        );
        assert_eq!(
            LiveInboxAction::start_for(ConversationMode::Mixed),
            LiveInboxAction::StartMixed
        );
        assert_eq!(
            LiveInboxAction::Start.mode(),
            Some(InboxMode {
                voice_mode: false,
                conversation: false,
                mixed: false,
            })
        );
        assert_eq!(
            LiveInboxAction::StartVoice.mode(),
            Some(InboxMode {
                voice_mode: true,
                conversation: false,
                mixed: false,
            })
        );
        assert_eq!(
            LiveInboxAction::StartChat.mode(),
            Some(InboxMode {
                voice_mode: true,
                conversation: true,
                mixed: false,
            })
        );
        assert_eq!(
            LiveInboxAction::StartMixed.mode(),
            Some(InboxMode {
                voice_mode: true,
                conversation: true,
                mixed: true,
            })
        );
        for action in [
            LiveInboxAction::Status,
            LiveInboxAction::Preview,
            LiveInboxAction::EnableSmart,
            LiveInboxAction::Confirm,
        ] {
            assert_eq!(action.mode(), None);
        }
        let simple: LiveInboxAction = serde_json::from_str("\"preview_gift\"").unwrap();
        assert_eq!(simple, LiveInboxAction::PreviewGift);
        let compound: LiveInboxAction = serde_json::from_str("\"enable_auto_speak\"").unwrap();
        assert_eq!(compound, LiveInboxAction::EnableAutoSpeak);
    }

    #[test]
    fn trial_lock_covers_action_set_without_blocking_status_or_stop() {
        for action in [
            LiveInboxAction::Start,
            LiveInboxAction::StartVoice,
            LiveInboxAction::StartChat,
            LiveInboxAction::StartMixed,
            LiveInboxAction::ConfigureAddress,
            LiveInboxAction::Preview,
            LiveInboxAction::PreviewGift,
            LiveInboxAction::PreviewWelcome,
            LiveInboxAction::PreviewFollow,
            LiveInboxAction::PreviewLike,
            LiveInboxAction::Confirm,
            LiveInboxAction::EnableAvatar,
            LiveInboxAction::EnableSmart,
            LiveInboxAction::EnableAutoSpeak,
            LiveInboxAction::EnableAutoGifts,
            LiveInboxAction::EnableAutoWelcome,
            LiveInboxAction::EnableAutoFollow,
            LiveInboxAction::EnableAutoLikes,
        ] {
            assert!(action.takes_trial(), "{action:?}");
        }
        for action in [
            LiveInboxAction::ConfigureGifts,
            LiveInboxAction::ConfigureConversation,
            LiveInboxAction::Stop,
            LiveInboxAction::Status,
            LiveInboxAction::Tick,
            LiveInboxAction::DisableSmart,
            LiveInboxAction::DisableAutoSpeak,
            LiveInboxAction::DisableAutoGifts,
            LiveInboxAction::DisableAutoWelcome,
            LiveInboxAction::DisableAutoFollow,
            LiveInboxAction::DisableAutoLikes,
        ] {
            assert!(!action.takes_trial(), "{action:?}");
        }
    }

    #[test]
    fn preview_predicates_and_social_kinds_map_each_social_action() {
        for (action, kind) in [
            (LiveInboxAction::PreviewGift, SocialKind::Gift),
            (LiveInboxAction::PreviewWelcome, SocialKind::Welcome),
            (LiveInboxAction::PreviewFollow, SocialKind::Follow),
            (LiveInboxAction::PreviewLike, SocialKind::Like),
        ] {
            assert!(action.is_social_preview());
            assert!(action.is_preview());
            assert_eq!(action.social_kind(), Some(kind));
        }
        assert!(LiveInboxAction::Preview.is_preview());
        assert!(!LiveInboxAction::Preview.is_social_preview());
        assert_eq!(LiveInboxAction::Preview.social_kind(), None);
        for action in [
            LiveInboxAction::Confirm,
            LiveInboxAction::StartVoice,
            LiveInboxAction::EnableAvatar,
        ] {
            assert!(!action.is_preview());
            assert_eq!(action.social_kind(), None);
        }
    }

    #[test]
    fn auto_social_failures_split_contention_from_human_handoff() {
        for reason in ["BUSY", "LIVE_REVIEW_STALE", "BRIDGE_COMMENT_STALE"] {
            assert_eq!(
                auto_social_failure(reason),
                AutoSocialFailure::Contended,
                "{reason}"
            );
        }
        for reason in ["GIFT_POLICY_INVALID", "STATE_FAILED", "BRIDGE_DISABLED", ""] {
            assert_eq!(
                auto_social_failure(reason),
                AutoSocialFailure::NeedsHuman,
                "{reason}"
            );
        }
    }

    #[test]
    fn start_admission_keeps_error_precedence() {
        assert_eq!(start_admission(true, true, true, true), Err("TRIAL_ACTIVE"));
        assert_eq!(
            start_admission(false, true, true, true),
            Err("LIVE_VOICE_ACTIVE")
        );
        assert_eq!(
            start_admission(false, false, true, true),
            Err("TRIAL_ACTIVE")
        );
        assert_eq!(start_admission(false, false, false, true), Ok(()));
        assert_eq!(start_admission(false, false, true, false), Ok(()));
    }

    #[test]
    fn enable_admissions_report_the_same_gates_as_before() {
        assert_eq!(
            smart_enable_admission(true, false, false),
            Err("TRIAL_ACTIVE")
        );
        assert_eq!(
            smart_enable_admission(false, false, true),
            Err("BRIDGE_DISABLED")
        );
        assert_eq!(
            smart_enable_admission(false, true, false),
            Err("BRIDGE_DISABLED")
        );
        assert_eq!(smart_enable_admission(false, true, true), Ok(()));

        assert_eq!(
            auto_social_enable_admission(true, true, true, false, false),
            Err("GIFT_AUTO_UNAVAILABLE")
        );
        assert_eq!(
            auto_social_enable_admission(false, false, true, false, false),
            Err("GIFT_AUTO_UNAVAILABLE")
        );
        assert_eq!(
            auto_social_enable_admission(false, true, false, false, false),
            Err("GIFT_AUTO_UNAVAILABLE")
        );
        assert_eq!(
            auto_social_enable_admission(false, true, true, true, true),
            Err("GIFT_AUTO_UNAVAILABLE")
        );
        assert_eq!(
            auto_social_enable_admission(false, true, true, false, true),
            Ok(())
        );
        assert_eq!(
            auto_social_enable_admission(false, true, true, true, false),
            Ok(())
        );

        for busy in [
            (true, false, false, false, false, false, false),
            (false, true, false, false, false, false, false),
            (false, false, true, false, false, false, false),
            (false, false, false, true, false, false, false),
            (false, false, false, false, true, false, false),
            (false, false, false, false, false, true, false),
            (false, false, false, false, false, false, true),
        ] {
            assert_eq!(
                avatar_enable_admission(busy.0, busy.1, busy.2, busy.3, busy.4, busy.5, busy.6),
                Err("BUSY")
            );
        }
        assert_eq!(
            avatar_enable_admission(false, false, false, false, false, false, false),
            Ok(())
        );
    }

    #[test]
    fn review_actions_allow_confirm_while_semantic_is_inflight() {
        assert_eq!(
            review_action_admission(LiveInboxAction::Preview, true, false, false),
            Err("TRIAL_ACTIVE")
        );
        assert_eq!(
            review_action_admission(LiveInboxAction::Preview, false, true, false),
            Err("BUSY")
        );
        assert_eq!(
            review_action_admission(LiveInboxAction::PreviewGift, false, false, true),
            Err("BUSY")
        );
        assert_eq!(
            review_action_admission(LiveInboxAction::Preview, false, false, false),
            Ok(())
        );
        assert_eq!(
            review_action_admission(LiveInboxAction::Confirm, false, true, true),
            Ok(())
        );
    }

    #[test]
    fn blocks_preview_only_for_live_social_or_smart_managed_candidates() {
        let now = Instant::now();
        let mut social = social_preview(
            1,
            70,
            "谢谢".into(),
            Comment::pending(70),
            ReviewSlot::voice(),
            false,
            SocialKind::Gift,
        );
        assert!(social.blocks_preview(now));
        social.event.expires = now;
        assert!(!social.blocks_preview(now));

        let manual_faq = faq_candidate(
            2,
            71,
            1,
            "答复".into(),
            Comment::pending(71),
            ReviewSlot::voice(),
            false,
        );
        assert!(!manual_faq.blocks_preview(now));

        let mut managed = faq_candidate(
            3,
            72,
            1,
            "答复".into(),
            Comment::pending(72),
            ReviewSlot::voice(),
            true,
        );
        assert!(managed.blocks_preview(now));
        managed.event.expires = now;
        assert!(!managed.blocks_preview(now));
    }

    #[test]
    fn preview_and_confirm_admissions_map_expected_error_codes() {
        assert_eq!(social_preview_admission(true, false), Ok(()));
        assert_eq!(social_preview_admission(false, false), Err("BUSY"));
        assert_eq!(social_preview_admission(true, true), Err("BUSY"));

        assert_eq!(
            faq_preview_admission(false, true, false, false),
            Err("BUSY")
        );
        assert_eq!(faq_preview_admission(true, true, false, false), Ok(()));
        assert_eq!(
            faq_preview_admission(false, false, true, false),
            Err("REPLY_NOT_AVAILABLE")
        );
        assert_eq!(faq_preview_admission(false, false, true, true), Ok(()));

        assert_eq!(social_confirm_admission(true, true), Ok(()));
        assert_eq!(
            social_confirm_admission(false, true),
            Err("LIVE_REVIEW_STALE")
        );
        assert_eq!(
            social_confirm_admission(true, false),
            Err("LIVE_REVIEW_STALE")
        );

        assert_eq!(faq_confirm_admission(true, true), Ok(()));
        assert_eq!(faq_confirm_admission(false, true), Err("LIVE_REVIEW_STALE"));
        assert_eq!(faq_confirm_admission(true, false), Err("LIVE_REVIEW_STALE"));

        assert_eq!(
            avatar_confirm_admission(false, false, false, true, false),
            Ok(())
        );
        assert_eq!(
            avatar_confirm_admission(true, true, true, false, true),
            Ok(())
        );
        for args in [
            (true, false, true, false, true),
            (true, true, false, false, true),
            (true, true, true, true, true),
            (true, true, true, false, false),
        ] {
            assert_eq!(
                avatar_confirm_admission(args.0, args.1, args.2, args.3, args.4),
                Err("LIVE_REVIEW_STALE")
            );
        }

        assert_eq!(visual_confirm_admission(true, true, 3), Ok(()));
        assert_eq!(visual_confirm_admission(false, false, 3), Ok(()));
        assert_eq!(
            visual_confirm_admission(true, false, 3),
            Err("LIVE_REVIEW_STALE")
        );
        assert_eq!(
            visual_confirm_admission(true, false, 0),
            Err("LIVE_REVIEW_STALE")
        );
        assert_eq!(
            visual_confirm_admission(false, false, 0),
            Err("VISUAL_ROUND_INVALID")
        );
    }

    #[test]
    fn smart_review_and_auto_speak_gates_match_queue_states() {
        assert!(smart_review_admission(true, true, true, true, false, false));
        assert!(smart_review_admission(
            false, false, false, true, false, false
        ));
        for args in [
            (false, true, false, true, false, false),
            (false, false, true, true, false, false),
            (true, false, false, false, false, false),
            (true, false, false, true, true, false),
            (true, false, false, true, false, true),
        ] {
            assert!(!smart_review_admission(
                args.0, args.1, args.2, args.3, args.4, args.5
            ));
        }

        assert!(auto_speak_ready(true, false, false));
        assert!(!auto_speak_ready(false, false, false));
        assert!(!auto_speak_ready(true, true, false));
        assert!(!auto_speak_ready(true, false, true));

        let mut queue = ReviewQueue::default();
        assert_eq!(queue.auto_speak_candidate(true, false, false), None);
        queue.set(review(3, 30));
        assert_eq!(
            queue.auto_speak_candidate(true, false, false),
            Some((3, 30))
        );
        assert_eq!(queue.auto_speak_candidate(false, false, false), None);
        assert_eq!(queue.auto_speak_candidate(true, true, false), None);
        assert_eq!(queue.auto_speak_candidate(true, false, true), None);
        let mut manual = review(4, 40);
        manual.smart_managed = false;
        queue.set(manual);
        assert_eq!(queue.auto_speak_candidate(true, false, false), None);
    }

    #[test]
    fn auto_speak_failures_retry_only_on_busy() {
        assert_eq!(auto_speak_failure("BUSY"), AutoSpeakFailure::Busy);
        for reason in ["LIVE_REVIEW_STALE", "BRIDGE_DISABLED", "STATE_FAILED", ""] {
            assert_eq!(
                auto_speak_failure(reason),
                AutoSpeakFailure::NeedsHuman,
                "{reason}"
            );
        }
    }

    #[test]
    fn confirm_source_admission_requires_matching_preview_and_direct_event() {
        assert_eq!(confirm_source_admission(true, false, false), Ok(()));
        assert_eq!(confirm_source_admission(true, true, true), Ok(()));
        assert_eq!(
            confirm_source_admission(false, false, false),
            Err("LIVE_REVIEW_STALE")
        );
        assert_eq!(
            confirm_source_admission(true, true, false),
            Err("LIVE_REVIEW_STALE")
        );
    }

    #[test]
    fn playback_view_snapshots_prepared_state_and_coordinates() {
        let prepared = playback_view(5, &view("PLAYING_PREPARED", true, true));
        assert_eq!(
            prepared,
            PlaybackView {
                round: 5,
                epoch: 4,
                request_sequence: 9,
                prepared_playing: true,
            }
        );
        let idle = playback_view(0, &view("IDLE", false, true));
        assert_eq!(idle.round, 0);
        assert!(!idle.prepared_playing);
    }

    #[test]
    fn social_answers_delegate_to_policy_and_reject_missing_social_fields() {
        let policy = gift_thanks::Policy::default();
        let comment = Comment::pending(9);
        let events = [&comment];
        for kind in [SocialKind::Welcome, SocialKind::Follow, SocialKind::Gift] {
            assert_eq!(
                social_answer(kind, &events, &policy),
                Err("BRIDGE_COMMENT_STALE"),
                "{kind:?}"
            );
        }
        assert_eq!(
            social_answer(SocialKind::Like, &events, &policy),
            Err("LIVE_REVIEW_STALE")
        );
    }
}
