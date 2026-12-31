use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct AvatarBinding {
    pub(super) round: u64,
    pub(super) epoch: u64,
    pub(super) sequence: u64,
}

impl AvatarBinding {
    pub(super) fn capture(round: u64, view: &Event) -> Option<Self> {
        (round != 0 && view.content_prepared && faq_playing(view)).then_some(Self {
            round, epoch: view.epoch, sequence: view.request_sequence,
        })
    }
}

pub(super) struct AvatarReply {
    pub(super) id: u32,
    pub(super) origin: ReplyOrigin,
    pub(super) answer: Option<String>,
    pub(super) expires: std::time::Instant,
}

#[derive(Default)]
pub(super) struct LiveInbox {
    pub(super) narration: Option<Narration>,
    pub(super) address: Option<danmaku_bridge::Address>,
    pub(super) bridge: Option<danmaku_bridge::Bridge>,
    pub(super) review: Option<LiveReview>,
    pub(super) queued_reviews: std::collections::VecDeque<LiveReview>,
    pub(super) conversation_preferences: Option<ConversationPreferences>,
    pub(super) policy_revisions: Option<PolicyRevisions>,
    pub(super) gift_memory: Option<viewer_memory::GiftMemory>,
    pub(super) gift_memory_watermark: u32,
    pub(super) stream_generation: u32,
    pub(super) active: Option<nai_workbench_host::live_supervisor::AutomaticReplyTicket>,
    pub(super) avatar_round: Option<u64>,
    pub(super) avatar_binding: Option<AvatarBinding>,
    pub(super) avatar_reply: Option<AvatarReply>,
    pub(super) review_sequence: u32,
    pub(super) semantic: Option<(u32, nai_runtime_core::foundation::Operation)>,
    pub(super) voice_mode: bool,
    pub(super) voice: Option<nai_workbench_host::audition_supervisor::Controller>,
    pub(super) smart_review: bool,
    pub(super) auto_speak: bool,
    pub(super) smart_epoch: u64,
    pub(super) smart_inflight: Option<u32>,
    pub(super) last_smart_review: Option<std::time::Instant>,
    pub(super) spoken_event: Option<(u32, ReplyOrigin)>,
    pub(super) active_timing: Option<ReplyTiming>,
    pub(super) last_timing: Option<ReplyTiming>,
    pub(super) automatic_voice: bool,
    pub(super) conversation: bool,
    pub(super) mixed: bool,
    pub(super) recent_chat: std::collections::VecDeque<String>,
    pub(super) spoken_chat: Option<String>,
    pub(super) gift_policy: Option<gift_thanks::Policy>,
    pub(super) spoken_social_members: Vec<u32>,
    pub(super) auto_gifts: bool,
    pub(super) auto_welcome: bool,
    pub(super) auto_follow: bool,
    pub(super) auto_like: bool,
    pub(super) automatic_gift_in_flight: bool,
    pub(super) automatic_welcome_in_flight: bool,
    pub(super) automatic_follow_in_flight: bool,
    pub(super) automatic_like_in_flight: bool,
    pub(super) next_auto_gift: Option<std::time::Instant>,
    pub(super) director: LiveDirector,
    pub(super) director_request: u64,
    pub(super) program_receipt: Option<PlaybackState>,
    pub(super) story_receipt: Option<(StoryCursor, PlaybackState)>,
    pub(super) pending_candidate: Option<narrative_library::Candidate>,
}

/// 授权内容库当前播报位置的游标，供视图与断点核对使用。
#[derive(Clone, Debug)]
pub(super) struct ProgramCursor {
    pub(super) content_id: String,
    pub(super) round: u32,
}

/// 故事段落播放位置，绑定活跃分支版本与逐句审批通过的段落。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct StoryCursor {
    pub(super) branch_id: String,
    pub(super) version: u64,
    pub(super) paragraph_index: usize,
    pub(super) sentence_index: usize,
}

/// 讲稿来源：普通文本循环、授权内容库候选或故事已审批段落。
pub(super) enum NarrationSource {
    Plain,
    Program(ProgramCursor),
    Story(StoryCursor),
}

/// 纯语音直播的讲稿播报：按句循环，回复优先，失败即终止并如实记录。
pub(super) struct Narration {
    pub(super) sentences: Vec<String>,
    pub(super) next: usize,
    pub(super) current: Option<usize>,
    pub(super) failure: Option<String>,
    pub(super) source: NarrationSource,
}

#[cfg(test)]
pub(super) const NARRATION_SENTENCE_LIMIT: usize = narrative_library::NARRATION_SENTENCE_LIMIT;

pub(super) fn split_narration(text: &str) -> Vec<String> {
    narrative_library::split_sentences(text)
}

pub(super) fn narration_ready(inbox: &LiveInbox, trial_opened: bool) -> bool {
    let Some(narration) = &inbox.narration else {
        return false;
    };
    let now = director_now();
    narration.failure.is_none()
        && !trial_opened
        && inbox.spoken_event.is_none()
        && !inbox.voice_busy()
        && inbox.review.is_none()
        && inbox.semantic.is_none()
        && inbox.smart_inflight.is_none()
        && !inbox.director.main_protection_active(now)
        && !inbox.director.unknown_position()
}

/// Normalizes a terminal voice status into a director receipt state. A reply or
/// social task that ended before producing any audio (synthesis failure, stop
/// before playback) is `Aborted`, not an unknown-position lock: narration keeps
/// the strict `Unknown` mapping because its sentence cursor must stay protected.
pub(super) fn settled_playback_state(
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

/// Single director gate for every spoken task. Business cooldowns stay in the bridge;
/// the director owns permit arbitration, protection windows and revocation only.
pub(super) fn director_request(
    director: &mut LiveDirector,
    sequence: &mut u64,
    task: DirectorTask,
    has_mainline: bool,
) -> Result<DirectorRequest, String> {
    let now = director_now();
    *sequence = sequence.wrapping_add(1);
    let request = DirectorRequest {
        request_id: *sequence,
        epoch: director.epoch(),
        task,
        has_mainline,
        deadline: now + director.policy().candidate_deadline,
    };
    director
        .can_grant(now, request)
        .map(|()| request)
        .map_err(|_| "BUSY".into())
}

pub(super) fn request_director_permit(
    inbox: &mut LiveInbox,
    task: DirectorTask,
    has_mainline: bool,
) -> Result<DirectorRequest, String> {
    director_request(
        &mut inbox.director,
        &mut inbox.director_request,
        task,
        has_mainline,
    )
}

pub(super) fn wall_clock_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub(super) fn next_program_candidate(
    data: &DataRoot,
) -> Result<narrative_library::Candidate, String> {
    let mut library = open_narrative_library(data)?;
    let now = wall_clock_ms();
    library.refresh(now).map_err(|code| code.to_owned())?;
    let seed = now ^ u64::from(library.catalog(now).round);
    match library.next_candidate(now, seed) {
        Ok(candidate) => Ok(candidate),
        Err("NARRATIVE_ROUND_ROTATED") => {
            library.next_candidate(now, seed.wrapping_add(1)).map_err(|code| code.to_owned())
        }
        Err(code) => Err(code.to_owned()),
    }
}

/// 每句开播前写入内容库 pending 断点。同一内容的多句共用待播候选，直到最后
/// 一句提交后由 `commit_program_receipt` 换成下一候选。
pub(super) fn mark_program_pending(
    inbox: &mut LiveInbox,
    data: Option<&DataRoot>,
    index: usize,
) -> Result<(), String> {
    let program = inbox
        .narration
        .as_ref()
        .is_some_and(|narration| matches!(narration.source, NarrationSource::Program(_)));
    let marked = match (&inbox.pending_candidate, data) {
        (Some(candidate), Some(data)) => open_narrative_library(data)
            .and_then(|mut library| {
                library
                    .mark_pending(candidate, index)
                    .map_err(|error| error.to_owned())
            })
            .map(|()| true)?,
        _ => false,
    };
    if program && !marked {
        return Err("NARRATIVE_PENDING_COMMIT".into());
    }
    Ok(())
}

/// 仅在设备 Complete 回执后提交断点与历史；部分/未知位置显式阻断续播。
pub(super) fn commit_program_receipt(live: &Live, inbox: &mut LiveInbox) -> Result<(), String> {
    let Some(state) = inbox.program_receipt.take() else {
        return Ok(());
    };
    let Ok(data) = live.data.as_ref() else {
        return Ok(());
    };
    let mut library = open_narrative_library(data)?;
    let outcome = match state {
        PlaybackState::Complete => library.commit_sentence(wall_clock_ms()),
        PlaybackState::Partial | PlaybackState::Unknown | PlaybackState::Aborted => Err("NARRATIVE_UNKNOWN_POSITION"),
        PlaybackState::Playing | PlaybackState::Submitted => return Ok(()),
    };
    match outcome {
        Ok(None) => Ok(()),
        Ok(Some(_)) => {
            let candidate = next_program_candidate(data)?;
            if let Some(narration) = inbox.narration.as_mut() {
                narration.sentences = candidate.sentences.clone();
                narration.next = 0;
                narration.current = None;
                narration.source = NarrationSource::Program(ProgramCursor {
                    content_id: candidate.content_id.clone(),
                    round: candidate.round,
                });
            }
            inbox.pending_candidate = Some(candidate);
            Ok(())
        }
        Err(code) => {
            let _ = library.mark_unknown();
            if let Some(narration) = inbox.narration.as_mut() {
                narration.failure = Some(code.to_owned());
            }
            Err(code.to_owned())
        }
    }
}

/// 故事段仅由设备 Complete 回执提交已播历史；部分/未知位置不提交并终止播报。
pub(super) fn commit_story_receipt(live: &Live, inbox: &mut LiveInbox) -> Result<(), String> {
    let Some((cursor, state)) = inbox.story_receipt.take() else {
        return Ok(());
    };
    let Ok(data) = live.data.as_ref() else {
        return Ok(());
    };
    match state {
        PlaybackState::Complete => {}
        PlaybackState::Partial | PlaybackState::Unknown | PlaybackState::Aborted => {
            if let Some(narration) = inbox.narration.as_mut() {
                narration.failure = Some("STORY_PLAYBACK_INCOMPLETE".to_owned());
            }
            return Ok(());
        }
        PlaybackState::Playing | PlaybackState::Submitted => return Ok(()),
    }
    let committed = open_story_skill(data).and_then(|mut story| {
        story
            .commit_played(
                &cursor.branch_id,
                cursor.version,
                cursor.paragraph_index,
                cursor.sentence_index,
                wall_clock_ms(),
            )
            .map_err(|code| code.to_owned())
    });
    if let Err(code) = committed {
        if let Some(narration) = inbox.narration.as_mut() {
            narration.failure = Some(code.clone());
        }
        return Err(code);
    }
    let paragraph_done = inbox.narration.as_ref().is_some_and(|narration| {
        matches!(&narration.source, NarrationSource::Story(active) if active == &cursor)
            && cursor.sentence_index + 1 >= narration.sentences.len()
    });
    if paragraph_done {
        inbox.narration = None;
    } else if let Some(narration) = inbox.narration.as_mut()
        && let NarrationSource::Story(active) = &mut narration.source
    {
        active.sentence_index = cursor.sentence_index + 1;
        narration.next = cursor.sentence_index + 1;
    }
    Ok(())
}

/// Speaks the next narration sentence through the single director permit.
/// Queued reviews no longer starve the mainline indefinitely: bounded interaction
/// protection decides when replies yield to narration.
pub(super) fn advance_narration(live: &Live) -> Result<(), String> {
    let trial = live.trial.try_lock().map_err(|_| "BUSY")?;
    let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    inbox.settle_voice();
    commit_program_receipt(live, &mut inbox)?;
    commit_story_receipt(live, &mut inbox)?;
    if !narration_ready(&inbox, trial.opened) {
        return Ok(());
    }
    let request = match request_director_permit(&mut inbox, DirectorTask::Narration, true) {
        Ok(request) => request,
        Err(_) => return Ok(()),
    };
    let guard = live.controller.lock().map_err(|_| "STATE_FAILED")?;
    let selected = guard.as_ref().ok_or("CONFIG_REQUIRED")?;
    if selected
        .controller
        .as_ref()
        .is_some_and(|controller| controller.status().busy)
    {
        return Ok(());
    }
    let index = inbox.narration.as_ref().ok_or("STATE_FAILED")?.next;
    let text = inbox
        .narration
        .as_ref()
        .and_then(|narration| narration.sentences.get(index).cloned())
        .ok_or("STATE_FAILED")?;
    match voice_output(selected).and_then(|voice| voice.start(text).map(|_| voice)) {
        Ok(voice) => {
            if let Err(reason) = inbox.director.commit_grant(director_now(), request) {
                voice.stop();
                if let Some(narration) = inbox.narration.as_mut() {
                    narration.failure = Some(format!("{reason:?}"));
                }
                return Ok(());
            }
            if let Err(code) = mark_program_pending(&mut inbox, live.data.as_ref().ok(), index) {
                voice.stop();
                if let Some(narration) = inbox.narration.as_mut() {
                    narration.failure = Some(code);
                }
                return Ok(());
            }
            if let Some(narration) = inbox.narration.as_mut() {
                if let NarrationSource::Story(cursor) = &mut narration.source {
                    cursor.sentence_index = index;
                }
                narration.current = Some(index);
                narration.next = (index + 1) % narration.sentences.len();
            }
            inbox.spoken_event = None;
            inbox.voice = Some(voice);
        }
        Err(code) => {
            if let Some(narration) = inbox.narration.as_mut() {
                narration.failure = Some(code);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ConversationMode {
    Business,
    Chat,
    /// FAQ first, then guarded free chat: open questions are still answered
    /// without a human in the loop, so this is the default.
    #[default]
    Mixed,
}

#[derive(Clone, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ConversationPreferences {
    #[serde(default)]
    pub(super) mode: ConversationMode,
    #[serde(default)]
    pub(super) persona: String,
    #[serde(default)]
    pub(super) remember_gifters: bool,
    #[serde(default)]
    pub(super) rules: String,
    #[serde(default)]
    pub(super) blocked_words: Vec<String>,
    #[serde(default)]
    pub(super) max_reply_chars: Option<u32>,
    #[serde(default)]
    pub(super) refusal: String,
    #[serde(default = "default_true")]
    pub(super) speak_refusal: bool,
}

/// Persisted revision counters for the two saved runtime policies. Each
/// explicit save replaces the applied snapshot at the next decision boundary;
/// a save carrying an older expected revision is refused instead of
/// overwriting a newer value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub(super) struct PolicyRevisions {
    #[serde(default)]
    pub(super) conversation: u32,
    #[serde(default)]
    pub(super) gift: u32,
}

impl Default for ConversationPreferences {
    fn default() -> Self {
        Self {
            mode: ConversationMode::Mixed,
            persona: String::new(),
            remember_gifters: false,
            rules: String::new(),
            blocked_words: Vec::new(),
            max_reply_chars: None,
            refusal: String::new(),
            // Auto-handle instead of parking comments as "needs human": the
            // model's human decision and LLM failures both speak this line.
            speak_refusal: true,
        }
    }
}

pub(super) fn default_true() -> bool { true }

pub(super) const DEFAULT_REFUSAL: &str = "这个话题不方便回应，我们聊点别的。";
pub(super) const REPLY_CHARS_HARD_LIMIT: u32 = 96;

impl ConversationPreferences {
    pub(super) fn normalize(mut self) -> Result<Self, &'static str> {
        self.persona = self.persona.trim().to_owned();
        if self.persona.chars().count() > 240
            || self.persona.chars().any(|c| c.is_control() && c != '\n')
        {
            return Err("CONVERSATION_PREFS_INVALID");
        }
        self.rules = self.rules.trim().to_owned();
        if self.rules.chars().count() > 480
            || self.rules.chars().any(|c| c.is_control() && c != '\n')
        {
            return Err("CONVERSATION_PREFS_INVALID");
        }
        let mut words: Vec<String> = Vec::new();
        for word in self.blocked_words {
            let word = word.trim().to_owned();
            if word.is_empty() || words.contains(&word) {
                continue;
            }
            if word.chars().count() > 32 || word.chars().any(char::is_control) {
                return Err("CONVERSATION_PREFS_INVALID");
            }
            if words.len() >= 64 {
                return Err("CONVERSATION_PREFS_INVALID");
            }
            words.push(word);
        }
        self.blocked_words = words;
        if let Some(limit) = self.max_reply_chars
            && !(16..=REPLY_CHARS_HARD_LIMIT).contains(&limit)
        {
            return Err("CONVERSATION_PREFS_INVALID");
        }
        self.refusal = self.refusal.trim().to_owned();
        if self.refusal.chars().count() > 96 || self.refusal.chars().any(char::is_control) {
            return Err("CONVERSATION_PREFS_INVALID");
        }
        Ok(self)
    }

    pub(super) fn reply_char_limit(&self) -> usize {
        self.max_reply_chars.unwrap_or(REPLY_CHARS_HARD_LIMIT) as usize
    }

    pub(super) fn refusal_text(&self) -> String {
        if self.refusal.is_empty() {
            DEFAULT_REFUSAL.to_owned()
        } else {
            self.refusal.clone()
        }
    }

    pub(super) fn blocks(&self, text: &str) -> bool {
        self.blocked_words.iter().any(|word| text.contains(word))
    }

    /// 出口守门：操作员字数上限 + 屏蔽词；协议层 96 字硬上限在 parse_chat 已执行。
    pub(super) fn reply_permitted(&self, text: &str) -> bool {
        text.chars().count() <= self.reply_char_limit() && !self.blocks(text)
    }
}

impl LiveInbox {
    pub(super) fn refresh_stream_generation(&mut self) {
        let Some((_, generation, _, _)) = self.bridge.as_ref().and_then(danmaku_bridge::Bridge::stream_status)
        else { return };
        if generation != self.stream_generation {
            self.stream_generation = generation;
            self.active_timing = None;
            self.last_timing = None;
            self.disable_smart_review();
            self.review = None;
            self.cancel_semantic();
            self.recent_chat.clear();
            self.spoken_chat = None;
            if let Some(ticket) = self.active.take() {
                ticket.revoke();
            }
            if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
                voice.stop();
            }
        }
    }
    pub(super) fn load_conversation_preferences(&mut self, live: &Live) -> Result<(), String> {
        if self.conversation_preferences.is_none() {
            let data = live.data.as_ref().map_err(Clone::clone)?;
            let old = data.workbench_setting(WorkbenchSetting::ConversationPreferences)
                .map_err(|_| "CONVERSATION_PREFS_IO")?;
            let prefs: ConversationPreferences = old.map(serde_json::from_value)
                .transpose().map_err(|_| "CONVERSATION_PREFS_INVALID")?.unwrap_or_default();
            self.conversation_preferences = Some(prefs.normalize()?);
        }
        Ok(())
    }

    pub(super) fn save_conversation_preferences(&mut self, live: &Live, prefs: ConversationPreferences) -> Result<(), String> {
        let prefs = prefs.normalize()?;
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let key = WorkbenchSetting::ConversationPreferences;
        let old = data.workbench_setting(key).map_err(|_| "CONVERSATION_PREFS_IO")?;
        persist_setting_state(data, key, old.as_ref(), &prefs)?;
        if self.conversation_preferences.as_ref().is_none_or(|old| old.remember_gifters != prefs.remember_gifters) {
            self.gift_memory = None;
            if let Some(bridge) = &self.bridge {
                self.gift_memory_watermark = bridge.gift_memory_facts(self.gift_memory_watermark)?
                    .iter().map(|(id, _, _)| *id).max().unwrap_or(self.gift_memory_watermark);
            }
        }
        let changed_persona = self.conversation_preferences.as_ref()
            .is_none_or(|old| old.persona != prefs.persona);
        if self.conversation && changed_persona {
            self.disable_smart_review();
            self.recent_chat.clear();
            self.spoken_chat = None;
        }
        if self.smart_review && let Some(bridge) = &self.bridge {
            bridge.smart_admission(Some(&prefs.blocked_words));
        }
        self.conversation_preferences = Some(prefs);
        Ok(())
    }

    pub(super) fn load_policy_revisions(&mut self, live: &Live) -> Result<PolicyRevisions, String> {
        if let Some(revisions) = self.policy_revisions {
            return Ok(revisions);
        }
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let stored = data
            .workbench_setting(WorkbenchSetting::PolicyRevisions)
            .map_err(|_| "POLICY_REVISION_IO")?;
        let revisions: PolicyRevisions = stored
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| "POLICY_REVISION_IO")?
            .unwrap_or_default();
        self.policy_revisions = Some(revisions);
        Ok(revisions)
    }

    pub(super) fn store_policy_revisions(&mut self, live: &Live, next: PolicyRevisions) -> Result<(), String> {
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let key = WorkbenchSetting::PolicyRevisions;
        let old = data
            .workbench_setting(key)
            .map_err(|_| "POLICY_REVISION_IO")?;
        persist_setting_state(data, key, old.as_ref(), &next)
            .map_err(|_| "POLICY_REVISION_IO")?;
        self.policy_revisions = Some(next);
        Ok(())
    }

    /// Explicitly apply conversation preferences as a new revision. Saving is
    /// the apply boundary: the new snapshot is used from the next reply
    /// decision, in-flight playback is not interrupted, and a draft based on
    /// an older revision is refused instead of overwriting a newer value.
    pub(super) fn apply_conversation_preferences(
        &mut self,
        live: &Live,
        prefs: ConversationPreferences,
        expected_revision: Option<u32>,
    ) -> Result<u32, String> {
        let expected = expected_revision.ok_or("POLICY_REVISION_REQUIRED")?;
        let revisions = self.load_policy_revisions(live)?;
        if expected != revisions.conversation {
            return Err("POLICY_REVISION_STALE".into());
        }
        let prefs = prefs.normalize()?;
        self.load_conversation_preferences(live)?;
        let changed = self.conversation_preferences.as_ref() != Some(&prefs);
        let mode_changed = self
            .conversation_preferences
            .as_ref()
            .is_some_and(|old| old.mode != prefs.mode);
        let mode = prefs.mode;
        self.save_conversation_preferences(live, prefs)?;
        // A voice interaction session routes from these flags at each reply
        // decision. Apply a mode change here so the next judgement uses the
        // new revision, while in-flight playback, already-judged candidates and
        // the runtime switches stay untouched. Avatar mode binds its own mixed
        // routing (EnableAvatar), so it is not rewritten here.
        if mode_changed && self.voice_mode {
            let (conversation, mixed) = match mode {
                ConversationMode::Business => (false, false),
                ConversationMode::Chat => (true, false),
                ConversationMode::Mixed => (true, true),
            };
            self.conversation = conversation;
            self.mixed = mixed;
        }
        if !changed {
            return Ok(revisions.conversation);
        }
        let next = revisions
            .conversation
            .checked_add(1)
            .ok_or("POLICY_REVISION_IO")?;
        self.store_policy_revisions(
            live,
            PolicyRevisions { conversation: next, ..revisions },
        )?;
        Ok(next)
    }

    /// Explicitly apply the gift thanks policy under the same revision rules as
    /// conversation preferences. A pending social preview is cleared so stale
    /// wording is never spoken after the template changed.
    pub(super) fn apply_gift_policy(
        &mut self,
        live: &Live,
        policy: gift_thanks::Policy,
        expected_revision: Option<u32>,
    ) -> Result<u32, String> {
        let expected = expected_revision.ok_or("POLICY_REVISION_REQUIRED")?;
        let revisions = self.load_policy_revisions(live)?;
        if expected != revisions.gift {
            return Err("POLICY_REVISION_STALE".into());
        }
        policy.check()?;
        self.read_gift_policy(live)?;
        let changed = self.gift_policy.as_ref() != Some(&policy);
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let key = WorkbenchSetting::GiftThanksPolicy;
        let old = data.workbench_setting(key).map_err(|_| "GIFT_POLICY_IO")?;
        persist_setting_state(data, key, old.as_ref(), &policy)?;
        self.gift_policy = Some(policy);
        if self.review.as_ref().is_some_and(|review| {
            review.gift || review.welcome || review.follow || review.like
        }) {
            let review = self.review.take();
            if let (Some(bridge), Some(review)) = (&self.bridge, review) {
                bridge.clear_disposition(review.comment_id);
            }
        }
        if !changed {
            return Ok(revisions.gift);
        }
        let next = revisions.gift.checked_add(1).ok_or("POLICY_REVISION_IO")?;
        self.store_policy_revisions(live, PolicyRevisions { gift: next, ..revisions })?;
        Ok(next)
    }

    pub(super) fn refresh_gift_memory(&mut self, live: &Live) -> Result<(), String> {
        if !self.conversation_preferences.as_ref().is_some_and(|prefs| prefs.remember_gifters) {
            return Ok(());
        }
        let Some(bridge) = self.bridge.as_ref().filter(|bridge| bridge.running()) else {
            return Ok(());
        };
        let facts = bridge.gift_memory_facts(self.gift_memory_watermark)?;
        if facts.is_empty() && self.gift_memory.is_some() {
            return Ok(());
        }
        let now = viewer_memory::wall_time_ms().ok_or("VIEWER_MEMORY_IO")?;
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let key = WorkbenchSetting::ViewerGiftMemory;
        let old = data.workbench_setting(key).map_err(|_| "VIEWER_MEMORY_IO")?;
        let mut memory: viewer_memory::GiftMemory = old.clone().map(serde_json::from_value)
            .transpose().map_err(|_| "VIEWER_MEMORY_IO")?.unwrap_or_default();
        let latest = facts.iter().map(|(id, _, _)| *id).max().unwrap_or(self.gift_memory_watermark);
        memory.refresh(facts.into_iter().map(|(_, key, at)| (key, at)), now);
        let updated = serde_json::to_value(&memory).map_err(|_| "VIEWER_MEMORY_IO")?;
        if let Some(previous) = old.as_ref() {
            if previous != &updated {
                persist_setting_state(data, key, Some(previous), &updated)?;
            }
        } else if updated.as_object().is_some_and(|facts| !facts.is_empty()) {
            persist_setting_state(data, key, None, &updated)?;
        }
        self.gift_memory_watermark = latest;
        self.gift_memory = Some(memory);
        Ok(())
    }

    pub(super) fn enqueue_smart_review(&mut self, mut review: LiveReview, now: std::time::Instant) {
        if let Some(binding) = self.avatar_binding {
            review.voice_only = false;
            review.epoch = binding.epoch;
            review.round = binding.round;
            review.request_sequence = binding.sequence;
        }
        if self.smart_inflight == Some(review.comment_id) {
            review.review_window = self.last_smart_review.map(|start| (start, now));
        }
        if let Some(bridge) = &self.bridge {
            bridge.disposition(review.comment_id, "queued_review");
        }
        self.queued_reviews.push_back(review);
        self.promote_review(now);
    }

    pub(super) fn promote_review(&mut self, now: std::time::Instant) {
        self.queued_reviews.retain(|review| review.event.expires > now);
        if self.review.as_ref().is_some_and(|review| review.event.expires <= now) {
            self.review = None;
        }
        if self.review.is_none() && let Some(review) = self.queued_reviews.pop_front() {
            if let Some(bridge) = &self.bridge {
                bridge.disposition(review.comment_id, "candidate");
            }
            self.review = Some(review);
        }
    }

    pub(super) fn read_gift_policy(&mut self, live: &Live) -> Result<(), String> {
        if self.gift_policy.is_none() {
            let data = live.data.as_ref().map_err(Clone::clone)?;
            let saved = data.workbench_setting(WorkbenchSetting::GiftThanksPolicy)
                .map_err(|_| "GIFT_POLICY_IO")?;
            let policy: gift_thanks::Policy = saved.map(serde_json::from_value)
                .transpose().map_err(|_| "GIFT_POLICY_INVALID")?.unwrap_or_default();
            policy.check()?;
            self.gift_policy = Some(policy);
        }
        Ok(())
    }

    pub(super) fn bridge_address(&mut self, live: &Live) -> Result<danmaku_bridge::Address, String> {
        if let Some(address) = self.address {
            return Ok(address);
        }
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let value = data
            .workbench_setting(WorkbenchSetting::DanmakuBridgeAddress)
            .map_err(|_| "BRIDGE_ADDRESS_IO")?;
        let address = value
            .map(serde_json::from_value::<danmaku_bridge::Address>)
            .transpose()
            .map_err(|_| "BRIDGE_ADDRESS_INVALID")?
            .unwrap_or_default()
            .validate()?;
        self.address = Some(address);
        Ok(address)
    }

    pub(super) fn save_bridge_address(&mut self, live: &Live, raw: &str) -> Result<(), String> {
        let address = danmaku_bridge::Address::parse(raw)?;
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let key = WorkbenchSetting::DanmakuBridgeAddress;
        let original = data
            .workbench_setting(key)
            .map_err(|_| "BRIDGE_ADDRESS_IO")?;
        let saved = persist_setting_state(data, key, original.as_ref(), &address)?;
        self.address = Some(serde_json::from_value(saved).map_err(|_| "BRIDGE_ADDRESS_INVALID")?);
        Ok(())
    }

    pub(super) fn cancel_semantic(&mut self) {
        if let Some((_, op)) = self.semantic.take() {
            op.cancel();
        }
    }

    pub(super) fn finish_semantic(&mut self, sequence: u32) -> Result<(), &'static str> {
        if self.semantic.as_ref().map(|(current, _)| *current) != Some(sequence) {
            return Err("LIVE_REVIEW_STALE");
        }
        self.semantic = None;
        Ok(())
    }

    pub(super) fn voice_busy(&self) -> bool {
        self.voice.as_ref().is_some_and(|voice| voice.status().busy)
    }

    /// 独立安全动作：静音与接管各自只置对应标志，均立即撤权并停止当前出声；
    /// 恢复只解除两道安全闭锁，不伪造在途许可、不改动自动播报设置、不重启已停声音。
    pub(super) fn apply_safety(&mut self, action: LiveSafetyAction) -> LiveSafetyReceipt {
        let stop_voice = match action {
            LiveSafetyAction::Mute => {
                self.director.set_muted(true);
                self.cancel_semantic();
                self.automatic_voice = false;
                true
            }
            LiveSafetyAction::Takeover => {
                self.director.set_takeover(true);
                self.auto_speak = false;
                self.cancel_semantic();
                self.automatic_voice = false;
                true
            }
            LiveSafetyAction::Resume => {
                self.director.set_muted(false);
                self.director.set_takeover(false);
                false
            }
        };
        if stop_voice && let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
            voice.stop();
        }
        self.safety_receipt()
    }

    pub(super) fn safety_receipt(&self) -> LiveSafetyReceipt {
        LiveSafetyReceipt {
            muted: self.director.muted(),
            takeover: self.director.takeover(),
            epoch: self.director.epoch(),
        }
    }

    pub(super) fn close(&mut self) {
        // Revoke every outstanding permit and invalidate stale generation results.
        self.director.bump_epoch();
        self.disable_auto_gifts();
        self.disable_auto_welcome();
        self.disable_auto_follow();
        self.disable_auto_likes();
        self.disable_smart_review();
        self.narration = None;
        self.program_receipt = None;
        self.story_receipt = None;
        self.pending_candidate = None;
        self.bridge = None;
        self.stream_generation = 0;
        self.review = None;
        self.cancel_semantic();
        self.voice_mode = false;
        if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
            voice.stop();
        }
        if let Some(ticket) = self.active.take() {
            ticket.revoke();
        }
        self.spoken_event = None;
        self.active_timing = None;
        self.last_timing = None;
        self.conversation = false;
        self.mixed = false;
        self.recent_chat.clear();
        self.spoken_chat = None;
        self.spoken_social_members.clear();
    }

    pub(super) fn disable_auto_gifts(&mut self) {
        self.auto_gifts = false;
        self.next_auto_gift = None;
        if self.automatic_gift_in_flight {
            if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
                voice.stop();
            }
            self.automatic_gift_in_flight = false;
        }
    }

    pub(super) fn disable_auto_follow(&mut self) {
        self.auto_follow = false;
        if self.automatic_follow_in_flight {
            if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
                voice.stop();
            }
            self.automatic_follow_in_flight = false;
        }
    }

    pub(super) fn disable_auto_likes(&mut self) {
        self.auto_like = false;
        if self.automatic_like_in_flight {
            if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
                voice.stop();
            }
            self.automatic_like_in_flight = false;
        }
    }

    pub(super) fn settle_avatar(&mut self, cancel: bool) {
        let Some(reply) = self.avatar_reply.as_ref() else { return };
        let played = self.active.as_ref().is_some_and(|ticket| ticket.answer_played());
        if !played && !cancel && std::time::Instant::now() < reply.expires {
            return;
        }
        let reply = self.avatar_reply.take().unwrap();
        if let Some(ticket) = self.active.take() {
            ticket.revoke();
        }
        if let Some(bridge) = &self.bridge {
            bridge.disposition(reply.id, if played {
                reply.origin.completed_label()
            } else {
                "avatar_unconfirmed"
            });
        }
        if played && let Some(answer) = reply.answer {
            if self.recent_chat.len() == 4 {
                self.recent_chat.pop_front();
            }
            self.recent_chat.push_back(answer);
        }
    }

    pub(super) fn disable_smart_review(&mut self) {
        if self.avatar_round.take().is_some() {
            self.settle_avatar(true);
            self.avatar_binding = None;
            self.conversation = false;
            self.mixed = false;
            self.recent_chat.clear();
        }
        if let Some(bridge) = &self.bridge {
            bridge.smart_admission(None);
        }
        if self.smart_inflight.take().is_some() {
            self.cancel_semantic();
        }
        self.smart_review = false;
        self.auto_speak = false;
        self.smart_epoch = self.smart_epoch.wrapping_add(1);
        self.last_smart_review = None;
        let front = if self.review.as_ref().is_some_and(|review| review.smart_managed) {
            self.review.take()
        } else {
            None
        };
        for review in self.queued_reviews.drain(..).chain(front) {
            if let Some(bridge) = &self.bridge {
                bridge.clear_disposition(review.comment_id);
            }
        }
        if self.automatic_voice {
            if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
                voice.stop();
            }
            self.automatic_voice = false;
        }
    }

    pub(super) fn disable_auto_welcome(&mut self) {
        self.auto_welcome = false;
        if self.automatic_welcome_in_flight {
            if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
                voice.stop();
            }
            self.automatic_welcome_in_flight = false;
        }
    }

    /// Reconciles the director's active permit against the device view, including
    /// narration sentences (which have no spoken_event).
    /// Settles the active director permit and returns its terminal state, if any.
    pub(super) fn settle_director(&mut self) -> Option<PlaybackState> {
        let permit = self.director.active_permit()?;
        let Some(event) = self.voice.as_ref().map(|voice| voice.status()) else {
            let _ = self.director.settle(PlaybackReceipt {
                permit_id: permit.id,
                epoch: permit.epoch,
                state: PlaybackState::Unknown,
                played_samples: 0,
                expected_samples: 0,
            });
            return Some(PlaybackState::Unknown);
        };
        let view = LiveVoiceView::from(event.clone());
        let played = event.played_samples.unwrap_or(0);
        let expected = event.samples.unwrap_or(0);
        if view.busy {
            let state = if played > 0 {
                PlaybackState::Playing
            } else {
                PlaybackState::Submitted
            };
            let _ = self.director.settle(PlaybackReceipt {
                permit_id: permit.id,
                epoch: permit.epoch,
                state,
                played_samples: played,
                expected_samples: expected,
            });
            return None;
        }
        let state = settled_playback_state(permit.task, &view, event.samples, played);
        let settled = match self.director.settle(PlaybackReceipt {
            permit_id: permit.id,
            epoch: permit.epoch,
            state,
            played_samples: played,
            expected_samples: expected,
        }) {
            Ok(()) => state,
            Err(DirectorError::IncompleteSamples) => PlaybackState::Partial,
            Err(_) => PlaybackState::Unknown,
        };
        #[cfg(debug_assertions)]
        trace_voice(
            "permit",
            u32::try_from(permit.id).unwrap_or(0),
            format_args!(
                "settle busy={} completed={} code={} kind={} samples={:?} played={:?} state={state:?} settled={settled:?}",
                view.busy, view.completed, event.code, event.kind, event.samples, event.played_samples
            ),
        );
        let story_cursor = self.narration.as_ref().and_then(|narration| match &narration.source {
            NarrationSource::Story(cursor) => Some(cursor.clone()),
            _ => None,
        });
        let is_program = self.narration.as_ref().is_some_and(|narration| {
            matches!(narration.source, NarrationSource::Program(_))
        });
        if is_program {
            self.program_receipt = Some(settled);
        }
        if let Some(cursor) = story_cursor {
            self.story_receipt = Some((cursor, settled));
        }
        Some(settled)
    }

    pub(super) fn settle_voice(&mut self) {
        let director_state = self.settle_director();
        let (Some((id, origin)), Some(voice)) = (self.spoken_event, self.voice.as_ref()) else {
            return;
        };
        let status = voice.status();
        let receipt = LiveVoiceView::from(status.clone());
        if !receipt.busy {
            let complete = receipt.completed && director_state == Some(PlaybackState::Complete);
            #[cfg(debug_assertions)]
            trace_voice("event", id, format_args!("completed={} samples={:?} played={:?} code={}", receipt.completed, status.samples, status.played_samples, receipt.code));
            if let Some(bridge) = &self.bridge {
                let disposition = if complete {
                    origin.result(&receipt)
                } else if matches!(receipt.code.as_str(), "SOFTWARE_STOPPED" | "CANCELLED") {
                    "playback_stopped"
                } else {
                    "playback_failed"
                };
                for id in std::iter::once(id).chain(self.spoken_social_members.iter().copied()) {
                    bridge.disposition(id, disposition);
                }
            }
            if let Some(mut timing) = self.active_timing.take() {
                timing.tts_pcm_ms = status.timing.and_then(|t| t.tts_first_pcm_ms);
                timing.device_ms = status.timing.and_then(|t| t.device_first_observed_ms);
                timing.terminal_ms = status.timing.and_then(|t| t.terminal_ms);
                #[cfg(debug_assertions)]
                trace_voice("event", id, format_args!("stages={timing:?}"));
                self.last_timing = Some(timing);
            }
            self.spoken_event = None;
            self.automatic_voice = false;
            self.automatic_welcome_in_flight = false;
            self.automatic_follow_in_flight = false;
            self.automatic_like_in_flight = false;
            self.spoken_social_members.clear();
            self.automatic_gift_in_flight = false;
            if let Some(answer) = self.spoken_chat.take().filter(|_| complete) {
                if self.recent_chat.len() == 4 {
                    self.recent_chat.pop_front();
                }
                self.recent_chat.push_back(answer);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReplyOrigin {
    Faq,
    Model,
    HumanFallback,
    ModelFallback,
    Thanks,
    Welcome,
}

impl ReplyOrigin {
    pub(super) fn result(self, receipt: &LiveVoiceView) -> &'static str {
        if !receipt.completed {
            return match receipt.code.as_str() {
                "SOFTWARE_STOPPED" | "CANCELLED" => "playback_stopped",
                _ => "playback_failed",
            };
        }
        self.completed_label()
    }

    pub(super) fn completed_label(self) -> &'static str {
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

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub(super) struct ReplyTiming {
    pub(super) event_id: u32,
    pub(super) pending_ms: Option<u64>,
    pub(super) review_ms: u64,
    pub(super) queue_ms: u64,
    // Child offsets have different time origins. Never sum them.
    pub(super) tts_pcm_ms: Option<u64>,
    pub(super) device_ms: Option<u64>,
    pub(super) terminal_ms: Option<u64>,
}

impl ReplyTiming {
    pub(super) fn new(event_id: u32, received: Option<std::time::Instant>,
        (start, ready): (std::time::Instant, std::time::Instant), dispatch: std::time::Instant) -> Self {
        Self {
            event_id,
            pending_ms: received.and_then(|at| start.checked_duration_since(at)).map(|d| d.as_millis() as u64),
            review_ms: ready.saturating_duration_since(start).as_millis() as u64,
            queue_ms: dispatch.saturating_duration_since(ready).as_millis() as u64,
            tts_pcm_ms: None,
            device_ms: None,
            terminal_ms: None,
        }
    }
}

#[derive(Clone, serde::Serialize)]
pub(super) struct LiveReview {
    #[serde(skip)]
    pub(super) review_window: Option<(std::time::Instant, std::time::Instant)>,
    #[serde(skip)]
    pub(super) origin: ReplyOrigin,
    pub(super) id: u32,
    pub(super) comment_id: u32,
    pub(super) revision: u32,
    pub(super) answer: String,
    #[serde(skip)]
    pub(super) event: danmaku_bridge::Comment,
    #[serde(skip)]
    pub(super) round: u64,
    #[serde(skip)]
    pub(super) epoch: u64,
    #[serde(skip)]
    pub(super) request_sequence: u64,
    #[serde(skip)]
    pub(super) voice_only: bool,
    pub(super) semantic_question: Option<String>,
    pub(super) conversation: bool,
    pub(super) gift: bool,
    pub(super) welcome: bool,
    pub(super) follow: bool,
    pub(super) like: bool,
    #[serde(skip)]
    pub(super) smart_managed: bool,
    #[serde(skip)]
    pub(super) social_members: Vec<u32>,
}

impl LiveReview {
    pub(super) fn matches(
        &self,
        id: u32,
        epoch: u64,
        sequence: u64,
        round: u64,
        now: std::time::Instant,
    ) -> bool {
        self.id == id
            && self.event.expires > now
            && self.epoch == epoch
            && self.request_sequence == sequence
            && self.round == round
    }
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum LiveSafetyAction {
    Mute,
    Takeover,
    Resume,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub(super) struct LiveSafetyReceipt {
    pub(super) muted: bool,
    pub(super) takeover: bool,
    pub(super) epoch: u64,
}

#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum LiveInboxAction {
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

#[derive(serde::Serialize)]
pub(super) struct LiveInboxView {
    pub(super) narration: Option<NarrationView>,
    pub(super) address: String,
    pub(super) direct: bool,
    pub(super) stream_connected: bool,
    pub(super) stream_reconnecting: bool,
    pub(super) last_stream_event_ms: Option<u64>,
    pub(super) stream_port: Option<u16>,
    pub(super) listening: bool,
    pub(super) comments: Vec<danmaku_bridge::InboxRow>,
    pub(super) review: Option<LiveReview>,
    pub(super) voice_mode: bool,
    pub(super) avatar_auto: bool,
    pub(super) voice: Option<LiveVoiceView>,
    pub(super) last_timing: Option<ReplyTiming>,
    pub(super) smart_review: bool,
    pub(super) auto_speak: bool,
    pub(super) conversation: bool,
    pub(super) mixed: bool,
    pub(super) queued_reviews: usize,
    pub(super) review_queue_full: bool,
    pub(super) last_played_sample: Option<u64>,
    pub(super) visual_clock: Option<VisualClock>,
    pub(super) muted: bool,
    pub(super) takeover: bool,
    pub(super) conversation_preferences: Option<ConversationPreferences>,
    pub(super) gift_policy: Option<gift_thanks::Policy>,
    pub(super) auto_gifts: bool,
    pub(super) auto_welcome: bool,
    pub(super) auto_follow: bool,
    pub(super) auto_like: bool,
    pub(super) stream_caps: Option<danmaku_bridge::StreamCaps>,
    pub(super) stream_stats: Option<danmaku_bridge::StreamStats>,
    pub(super) room_live: Option<bool>,
    pub(super) room_name: Option<String>,
    pub(super) conversation_revision: u32,
    pub(super) gift_revision: u32,
}

#[derive(serde::Serialize)]
pub(super) struct NarrationView {
    pub(super) position: Option<usize>,
    pub(super) total: usize,
    pub(super) failure: Option<String>,
    pub(super) story: bool,
    pub(super) program: Option<ProgramView>,
}

#[derive(serde::Serialize)]
pub(super) struct ProgramView {
    pub(super) content_id: String,
    pub(super) round: u32,
}

#[derive(serde::Serialize)]
pub(super) struct LiveVoiceView {
    pub(super) busy: bool,
    pub(super) completed: bool,
    pub(super) code: String,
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

#[derive(Default)]
pub(super) struct InboxClock {
    pub(super) pending: std::sync::atomic::AtomicBool,
    pub(super) stopped: std::sync::atomic::AtomicBool,
}

impl InboxClock {
    // Keep at most one unacknowledged event, even during WebView suspension.
    pub(super) fn notify(&self, send: impl FnOnce() -> bool) {
        use std::sync::atomic::Ordering;
        if !self.pending.swap(true, Ordering::AcqRel) && !send() {
            self.pending.store(false, Ordering::Release);
        }
    }
}

pub(super) async fn advance_inbox(live: &Live) {
    if let Ok(mut inbox) = live.live_inbox.lock() {
        inbox.refresh_stream_generation();
        let _ = inbox.load_conversation_preferences(live);
        if inbox.refresh_gift_memory(live).is_err() {
            inbox.gift_memory = None;
        }
    }
    if !advance_auto_social(live) {
        advance_smart_review(live).await;
    }
    let _ = advance_narration(live);
}

pub(super) fn wait_for_review(
    completion: &std::sync::mpsc::Receiver<()>,
    stopped: &std::sync::atomic::AtomicBool,
    mut pump: impl FnMut(),
) {
    use std::sync::{atomic::Ordering, mpsc::RecvTimeoutError};
    let step = std::time::Duration::from_millis(200);
    loop {
        let result = completion.recv_timeout(step);
        if stopped.load(Ordering::Acquire) {
            return;
        }
        match result {
            Ok(()) => break,
            Err(RecvTimeoutError::Timeout) => pump(),
            Err(RecvTimeoutError::Disconnected) => {
                std::thread::sleep(std::time::Duration::from_secs(1));
                return;
            }
        }
    }
    // Immediate handoff, then service ready work during the normal one-second cooldown.
    for _ in 0..5 {
        if stopped.load(Ordering::Acquire) {
            return;
        }
        pump();
        std::thread::sleep(step);
    }
}

pub(super) fn run_inbox_clock(app: tauri::AppHandle) {
    use tauri::{Emitter, Manager};
    use std::sync::atomic::Ordering;
    let clock = app.state::<InboxClock>();
    let live = app.state::<Live>();
    while !clock.stopped.load(Ordering::Acquire) {
        let active = live.live_inbox.lock().is_ok_and(|i| {
            i.bridge.is_some() || i.narration.is_some() || i.voice_busy()
        });
        if active {
            clock.notify(|| app.emit_to("main", "nai-inbox-dirty", ()).is_ok());
            // One review cycle at a time. Never hold the inbox lock while waiting.
            let worker = app.clone();
            let (done, completion) = std::sync::mpsc::sync_channel(1);
            tauri::async_runtime::spawn(async move {
                advance_inbox(&worker.state::<Live>()).await;
                let _ = done.try_send(());
            });
            wait_for_review(&completion, &clock.stopped, || pump_ready_voice(&live));
            continue;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

// Tauri maps each command argument by name from the JS invoke payload, so the
// optional policy fields stay as flat arguments instead of a wrapper object.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(super) async fn live_inbox(
    clock: tauri::State<'_, InboxClock>,
    live: tauri::State<'_, Live>,
    action: LiveInboxAction,
    id: Option<u32>,
    address: Option<String>,
    gift_policy: Option<gift_thanks::Policy>,
    conversation_preferences: Option<ConversationPreferences>,
    expected_revision: Option<u32>,
) -> Result<LiveInboxView, String> {
    if matches!(action, LiveInboxAction::ConfigureConversation) {
        let prefs = conversation_preferences.ok_or("CONVERSATION_PREFS_INVALID")?;
        let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox.apply_conversation_preferences(&live, prefs, expected_revision)?;
        inbox.bridge_address(&live)?;
        return live_inbox_view(&inbox, std::time::Instant::now());
    }
    if matches!(action, LiveInboxAction::ConfigureGifts) {
        let policy = gift_policy.ok_or("GIFT_POLICY_INVALID")?;
        let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox.apply_gift_policy(&live, policy, expected_revision)?;
        inbox.bridge_address(&live)?;
        return live_inbox_view(&inbox, std::time::Instant::now());
    }
    if matches!(action, LiveInboxAction::Tick) {
        clock.pending.store(false, std::sync::atomic::Ordering::Release);
    }
    let result = live_inbox_action(&live, action, id, address.as_deref());
    if matches!(action, LiveInboxAction::Preview)
        && matches!(&result, Err(reason) if reason == "FAQ_NO_MATCH")
    {
        return review_live_semantic(&live, id.ok_or("BRIDGE_COMMENT_STALE")?, None).await;
    }
    result
}

pub(super) fn advance_auto_social(live: &Live) -> bool {
    use std::time::{Duration, Instant};
    let Ok(trial) = live.trial.try_lock() else { return false };
    let Ok(mut inbox) = live.live_inbox.lock() else { return false };
    let now = Instant::now();
    inbox.settle_voice();
    if (!inbox.auto_gifts && !inbox.auto_welcome && !inbox.auto_follow && !inbox.auto_like)
        || !inbox.voice_mode || trial.opened || inbox.voice_busy()
        || inbox.semantic.is_some() || inbox.smart_inflight.is_some()
        || inbox.review.as_ref().is_some_and(|review| review.event.expires > now)
        || inbox.next_auto_gift.is_some_and(|allowed| allowed > now)
    {
        return false;
    }
    let Some((bridge, policy)) = inbox.bridge.as_ref()
        .filter(|bridge| bridge.running())
        .zip(inbox.gift_policy.as_ref())
    else { return false };
    // Priority: settled gifts > follows > joins > likes; at most one spoken
    // line per tick and only while the device is idle.
    let (preview, ids) = 'select: {
        if inbox.auto_gifts {
            let ids = bridge.next_gifts(now, policy).unwrap_or_default();
            if !ids.is_empty() {
                break 'select (LiveInboxAction::PreviewGift, ids);
            }
        }
        if inbox.auto_follow {
            let ids = bridge.next_follows(now, policy.follow_secs).unwrap_or_default();
            if !ids.is_empty() {
                break 'select (LiveInboxAction::PreviewFollow, ids);
            }
        }
        if inbox.auto_welcome {
            let timestamp = viewer_memory::wall_time_ms();
            let ids = bridge.next_joins(now, policy.welcome_secs, |key| {
                inbox.gift_memory.as_ref().zip(timestamp)
                    .is_some_and(|(memory, timestamp)| memory.active(key, timestamp))
            }).unwrap_or_default();
            if !ids.is_empty() {
                break 'select (LiveInboxAction::PreviewWelcome, ids);
            }
        }
        if inbox.auto_like {
            let ids = bridge.next_likes(now, policy.like_min, policy.like_secs).unwrap_or_default();
            if !ids.is_empty() {
                break 'select (LiveInboxAction::PreviewLike, ids);
            }
        }
        return false;
    };
    let Some((&event_id, members)) = ids.split_first() else { return false };
    inbox.next_auto_gift = Some(now + Duration::from_secs(5));
    let result = review_live_comment(live, &mut inbox, preview, event_id, now, false)
        .and_then(|_| {
            if !members.is_empty() {
                let answer = social_group_answer(&inbox, event_id, members, preview, now)?;
                let review = inbox.review.as_mut().ok_or("LIVE_REVIEW_STALE")?;
                review.social_members = members.to_vec();
                review.answer = answer;
            }
            let id = inbox.review.as_ref().ok_or("LIVE_REVIEW_STALE")?.id;
            review_live_comment(live, &mut inbox, LiveInboxAction::Confirm, id, Instant::now(), false)
        });
    match result {
        Ok(()) => {
            inbox.automatic_gift_in_flight = matches!(preview, LiveInboxAction::PreviewGift);
            inbox.automatic_welcome_in_flight = matches!(preview, LiveInboxAction::PreviewWelcome);
            inbox.automatic_follow_in_flight = matches!(preview, LiveInboxAction::PreviewFollow);
            inbox.automatic_like_in_flight = matches!(preview, LiveInboxAction::PreviewLike);
            true
        }
        Err(reason) if matches!(reason.as_str(), "BUSY" | "LIVE_REVIEW_STALE" | "BRIDGE_COMMENT_STALE") => {
            if inbox.review.as_ref().is_some_and(|review| {
                (review.gift || review.welcome || review.follow || review.like)
                    && review.comment_id == event_id
            }) {
                inbox.review = None;
                if let Some(bridge) = &inbox.bridge {
                    bridge.clear_disposition(event_id);
                }
            }
            false
        }
        Err(_) => {
            inbox.review = None;
            if let Some(bridge) = &inbox.bridge {
                for id in ids {
                    bridge.disposition(id, "needs_human");
                }
            }
            false
        }
    }
}

pub(super) fn social_group_answer(inbox: &LiveInbox, id: u32, members: &[u32], action: LiveInboxAction, now: std::time::Instant) -> Result<String, String> {
    let pending = inbox.bridge.as_ref().ok_or("BRIDGE_DISABLED")?.list(now)?;
    let events = std::iter::once(id).chain(members.iter().copied())
        .map(|id| pending.iter().find(|event| event.id == id).ok_or("BRIDGE_COMMENT_STALE"))
        .collect::<Result<Vec<_>, _>>()?;
    let policy = inbox.gift_policy.as_ref().ok_or("GIFT_POLICY_INVALID")?;
    let answer = match action {
        LiveInboxAction::PreviewWelcome => policy.welcome_answer(&events),
        LiveInboxAction::PreviewFollow => policy.follow_answer(&events),
        LiveInboxAction::PreviewLike => {
            let total = events.iter().filter_map(|event| event.like()).fold(0u32, u32::saturating_add);
            if total == 0 {
                return Err("LIVE_REVIEW_STALE".into());
            }
            policy.like_answer(total)
        }
        _ => policy.group_answer(&events),
    };
    answer.map_err(str::to_owned)
}

pub(super) async fn review_live_semantic(live: &Live, event_id: u32, smart_epoch: Option<u64>) -> Result<LiveInboxView, String> {
    use semantic;
    use nai_runtime_core::foundation::Operation;
    use std::time::Instant;

    let (event, revision, config, candidates, operation, sequence) = {
        let trial = live.trial.try_lock().map_err(|_| "BUSY")?;
        let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
        if smart_epoch.is_some_and(|epoch| !inbox.smart_review || inbox.smart_epoch != epoch) {
            return Err("LIVE_REVIEW_STALE".into());
        }
        if !inbox.voice_mode {
            return Err("FAQ_NO_MATCH".into());
        }
        if trial.opened || inbox.semantic.is_some()
            || (smart_epoch.is_none() && (inbox.voice_busy() || inbox.review.is_some()))
        {
            return Err("BUSY".into());
        }
        let event = inbox
            .bridge
            .as_ref()
            .filter(|bridge| bridge.running())
            .ok_or("BRIDGE_DISABLED")?
            .list(Instant::now())?
            .into_iter()
            .find(|event| event.id == event_id && !event.content.is_empty())
            .ok_or("BRIDGE_COMMENT_STALE")?;
        let guard = live.controller.lock().map_err(|_| "STATE_FAILED")?;
        let selected = guard.as_ref().ok_or("CONFIG_REQUIRED")?;
        let faq = selected.faq.as_ref().map_err(|error| *error)?;
        let revision = faq.revision.ok_or("FAQ_NO_MATCH")?;
        let candidates = faq.candidates();
        if candidates.is_empty() {
            return Err("FAQ_NO_MATCH".into());
        }
        let config = trial_semantic_config(live, selected)?;
        let budget = event
            .expires
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(15000) as u32;
        let operation = Operation::model_task(budget).map_err(|_| "BRIDGE_COMMENT_STALE")?;
        inbox.review_sequence = inbox.review_sequence.checked_add(1).ok_or("STATE_FAILED")?;
        let sequence = inbox.review_sequence;
        inbox.semantic = Some((sequence, operation.clone()));
        (event, revision, config, candidates, operation, sequence)
    };
    let worker = operation.clone();
    let content = event.content.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        semantic::search(config, content, candidates, worker)
    })
    .await;

    let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    inbox.finish_semantic(sequence)?;
    operation.check().map_err(|_| "LLM_TIMEOUT")?;
    if !inbox.voice_mode
        || smart_epoch.is_some_and(|epoch| !inbox.smart_review || inbox.smart_epoch != epoch)
        || (smart_epoch.is_none() && inbox.voice_busy())
        || !inbox.bridge.as_ref().is_some_and(|bridge| bridge.running())
        || event.expires <= Instant::now()
    {
        return Err("LIVE_REVIEW_STALE".into());
    }
    let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
    let faq = selected
        .as_ref()
        .ok_or("CONFIG_REQUIRED")?
        .faq
        .as_ref()
        .map_err(|error| *error)?;
    if faq.revision != Some(revision) {
        return Err("LIVE_REVIEW_STALE".into());
    }
    let matched = result
        .map_err(|_| "LLM_REQUEST_FAILED")??
        .ok_or("FAQ_NO_MATCH")?;
    let answer = faq.answer(&matched.question, "", &confirmed_faq::Memory::default())?;
    let candidate = LiveReview {
        review_window: None,
        id: sequence,
        comment_id: event.id,
        revision,
        answer: answer.text,
        event,
        round: 0,
        epoch: 0,
        request_sequence: 0,
        voice_only: true,
        semantic_question: Some(matched.question),
        origin: ReplyOrigin::Faq,
        conversation: false,
        gift: false,
        welcome: false,
        follow: false,
        like: false,
        social_members: Vec::new(),
        smart_managed: smart_epoch.is_some(),
    };
    if smart_epoch.is_some() {
        inbox.enqueue_smart_review(candidate, Instant::now());
    } else {
        inbox.review = Some(candidate);
    }
    inbox.load_policy_revisions(live)?;
    live_inbox_view(&inbox, Instant::now())
}

// Local acceptance only. Never include viewer data, model output or credentials.
#[cfg(debug_assertions)]
pub(super) fn trace_voice(scope: &str, id: u32, stage: std::fmt::Arguments<'_>) {
    if std::env::var_os("NAI_TRACE_VOICE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        use std::io::Write;
        let ms = viewer_memory::wall_time_ms().unwrap_or_default();
        let _ = writeln!(std::io::stderr(), "voice-check {ms} {scope}={id} {stage}");
    }
}

pub(super) async fn review_live_chat(live: &Live, event_id: u32, epoch: u64) -> Result<(), String> {
    use semantic::{self, ChatDecision};
    use nai_runtime_core::foundation::Operation;
    use std::time::Instant;
    let (event, config, context, persona, rules, prefs, business, operation, sequence) = {
        let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
        if !inbox.conversation || inbox.smart_epoch != epoch || inbox.smart_inflight != Some(event_id) {
            return Err("LIVE_REVIEW_STALE".into());
        }
        inbox.load_conversation_preferences(live)?;
        let prefs = inbox.conversation_preferences.clone().unwrap_or_default();
        let persona = prefs.persona.clone();
        let rules = prefs.rules.clone();
        let now = Instant::now();
        let event = inbox.bridge.as_ref().filter(|bridge| bridge.running()).ok_or("BRIDGE_DISABLED")?
            .list(now)?.into_iter().find(|event| event.id == event_id).ok_or("BRIDGE_COMMENT_STALE")?;
        let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
        let selected = selected.as_ref().ok_or("CONFIG_REQUIRED")?;
        let config = trial_semantic_config(live, selected)?;
        // A missing/unpublished FAQ must not block free chat in mixed mode.
        let business = if inbox.mixed {
            selected.faq.as_ref().ok().and_then(|faq| {
                faq.revision.map(|revision| {
                    (revision, faq.candidates().into_iter().take(semantic::CHAT_QUESTION_LIMIT).map(|(question, _)| question).collect::<Vec<_>>())
                })
            })
        } else {
            None
        };
        let budget = event.expires.saturating_duration_since(now).as_millis().min(15000) as u32;
        let operation = Operation::model_task(budget).map_err(|_| "BRIDGE_COMMENT_STALE")?;
        inbox.review_sequence = inbox.review_sequence.checked_add(1).ok_or("STATE_FAILED")?;
        let sequence = inbox.review_sequence;
        inbox.semantic = Some((sequence, operation.clone()));
        (event, config, inbox.recent_chat.iter().cloned().collect(), persona, rules, prefs, business, operation, sequence)
    };
    let worker = operation.clone();
    let content = event.content.clone();
    let questions = business.as_ref().map(|(_, questions)| questions.clone());
    #[cfg(debug_assertions)]
    trace_voice("event", event_id, format_args!("chat=start"));
    let output = tauri::async_runtime::spawn_blocking(move || semantic::chat(config, content, context, persona, rules, questions, worker)).await;
    let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    inbox.finish_semantic(sequence)?;
    operation.check().map_err(|_| "LLM_TIMEOUT")?;
    if inbox.smart_epoch != epoch || !inbox.conversation || event.expires <= Instant::now()
        || !inbox.bridge.as_ref().is_some_and(|bridge| bridge.running())
    {
        return Err("LIVE_REVIEW_STALE".into());
    }
    #[cfg(debug_assertions)]
    trace_voice("event", event_id, format_args!("chat={}", match &output {
        Ok(Ok(ChatDecision::Reply { .. })) => "reply",
        Ok(Ok(ChatDecision::Skip {})) => "skip",
        Ok(Ok(ChatDecision::Business { .. })) => "business",
        Ok(Ok(ChatDecision::Clarify {})) => "clarify",
        Ok(Ok(ChatDecision::Human {})) => "human",
        Ok(Err(code)) => code,
        Err(_) => "worker_failed",
    }));
    let (answer, revision, semantic_question, origin) = match output.map_err(|_| "LLM_REQUEST_FAILED")?? {
        ChatDecision::Reply { text } => {
            if !prefs.reply_permitted(&text) {
                return Err("REPLY_RULE_BLOCKED".into());
            }
            (text, 0, None, ReplyOrigin::Model)
        }
        ChatDecision::Skip {} => return Err("CHAT_SKIP".into()),
        ChatDecision::Clarify {} => return Err("FAQ_CLARIFY".into()),
        ChatDecision::Human {} => {
            if prefs.speak_refusal {
                (prefs.refusal_text(), 0, None, ReplyOrigin::HumanFallback)
            } else {
                return Err("CHAT_NEEDS_HUMAN".into());
            }
        }
        ChatDecision::Business { id } => {
            let (revision, questions) = business.ok_or("LLM_ANSWER_INVALID")?;
            let index = id.ok_or("CHAT_NO_MATERIAL")?;
            let question = questions.get(index).ok_or("LLM_ANSWER_INVALID")?;
            let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
            let faq = selected.as_ref().ok_or("CONFIG_REQUIRED")?.faq.as_ref().map_err(|reason| *reason)?;
            if faq.revision != Some(revision) {
                return Err("LIVE_REVIEW_STALE".into());
            }
            let answer = faq.answer(question, "", &confirmed_faq::Memory::default())?;
            (answer.text, revision, Some(question.clone()), ReplyOrigin::Faq)
        }
    };
    let candidate = LiveReview {
        review_window: None,
        id: sequence, comment_id: event.id, revision, answer, event, round: 0,
        epoch: 0, request_sequence: 0, voice_only: true, semantic_question,
        origin,
        conversation: origin != ReplyOrigin::Faq,
        gift: false,
        welcome: false,
        follow: false,
        like: false,
        social_members: Vec::new(),
        smart_managed: true,
    };
    inbox.enqueue_smart_review(candidate, Instant::now());
    Ok(())
}

pub(super) fn review_spacing(pending: usize, waiting: usize, speaking: bool) -> std::time::Duration {
    std::time::Duration::from_secs(match waiting {
        0 if pending >= 2 && !speaking => 2,
        0 | 1 => 5,
        _ => 8,
    })
}

pub(super) fn dispatch_review(live: &Live, inbox: &mut LiveInbox, now: std::time::Instant) {
    inbox.promote_review(now);
    // A device may finish between settle_voice and this check. Preserve its
    // receipt until settlement releases the event slot.
    if inbox.auto_speak && inbox.spoken_event.is_none() && !inbox.voice_busy()
        && let Some((id, comment_id)) = inbox.review.as_ref()
            .filter(|candidate| candidate.smart_managed)
            .map(|candidate| (candidate.id, candidate.comment_id))
    {
        match review_live_comment(live, inbox, LiveInboxAction::Confirm, id, now, false) {
            Ok(()) => inbox.automatic_voice = inbox.voice_mode,
            Err(reason) if reason == "BUSY" => {}
            Err(_) => {
                inbox.review = None;
                if let Some(bridge) = &inbox.bridge {
                    bridge.disposition(comment_id, "needs_human");
                }
            }
        }
        inbox.promote_review(now);
    }
}

pub(super) fn pump_ready_voice(live: &Live) {
    let Ok(trial) = live.trial.try_lock() else { return };
    let Ok(mut inbox) = live.live_inbox.try_lock() else { return };
    if trial.opened || !inbox.smart_review || !inbox.auto_speak {
        return;
    }
    inbox.refresh_stream_generation();
    inbox.settle_voice();
    if inbox.smart_review && inbox.auto_speak && ready_for_review(live, &mut inbox) {
        dispatch_review(live, &mut inbox, std::time::Instant::now());
    }
}

pub(super) fn ready_for_review(live: &Live, inbox: &mut LiveInbox) -> bool {
    if inbox.voice_mode {
        return true;
    }
    let Some(round) = inbox.avatar_round else { return false };
    inbox.settle_avatar(false);
    let Ok(output) = controller(live) else {
        inbox.disable_smart_review();
        return false;
    };
    if output.local_playback_round() != round {
        inbox.disable_smart_review();
        return false;
    }
    if inbox.avatar_reply.is_some() || inbox.smart_inflight.is_some() {
        return false;
    }
    let Some(binding) = AvatarBinding::capture(round, &output.status()) else { return false };
    if let Some(review) = &inbox.review
        && !review.matches(review.id, binding.epoch, binding.sequence, round, std::time::Instant::now())
    {
        if let Some(bridge) = &inbox.bridge {
            bridge.disposition(review.comment_id, "review_expired");
        }
        inbox.review = None;
    }
    inbox.avatar_binding = Some(binding);
    true
}

pub(super) async fn advance_smart_review(live: &Live) {
    use std::time::Instant;

    let (event_id, epoch, mixed, exact) = {
        let Ok(trial) = live.trial.try_lock() else { return };
        let Ok(mut inbox) = live.live_inbox.lock() else { return };
        let now = Instant::now();
        inbox.settle_voice();
        if trial.opened || !inbox.smart_review || !ready_for_review(live, &mut inbox) {
            return;
        }
        dispatch_review(live, &mut inbox, now);
        if (!inbox.voice_mode && (inbox.review.is_some() || inbox.avatar_reply.is_some()))
            || !inbox.director.spoken_admission_open(inbox.queued_reviews.len())
            || inbox.semantic.is_some() || inbox.smart_inflight.is_some()
        {
            return;
        }
        let Some((event_id, pending)) = inbox.bridge.as_ref()
            .filter(|bridge| bridge.running())
            .and_then(|bridge| bridge.review_head(now).ok().flatten())
        else { return };
        let waiting = inbox.queued_reviews.len() + usize::from(inbox.review.is_some());
        let spacing = review_spacing(pending, waiting, inbox.voice_busy());
        if inbox.last_smart_review.is_some_and(|start| now.saturating_duration_since(start) < spacing) {
            return;
        }
        if let Some(words) = inbox
            .conversation_preferences
            .as_ref()
            .filter(|prefs| !prefs.blocked_words.is_empty())
            .map(|prefs| prefs.blocked_words.clone())
        {
            let hit = inbox
                .bridge
                .as_ref()
                .and_then(|bridge| bridge.list(now).ok())
                .and_then(|events| events.into_iter().find(|event| event.id == event_id))
                .is_some_and(|event| words.iter().any(|word| event.content.contains(word)));
            if hit {
                if let Some(bridge) = &inbox.bridge {
                    bridge.disposition(event_id, "rule_blocked");
                }
                return;
            }
        }
        // Admission runs on the stream reader. Recheck ownership under its lock.
        if !inbox.bridge.as_ref().is_some_and(|bridge| bridge.reserve_review(event_id, now)) {
            return;
        }
        inbox.smart_inflight = Some(event_id);
        inbox.last_smart_review = Some(now);
        let exact = (!inbox.conversation || inbox.mixed)
            .then(|| review_live_comment(live, &mut inbox, LiveInboxAction::Preview, event_id, now, true));
        (event_id, inbox.smart_epoch, inbox.mixed, exact)
    };

    let decision = match exact {
        None => review_live_chat(live, event_id, epoch).await,
        Some(Err(reason)) if mixed && reason == "FAQ_NO_MATCH" => review_live_chat(live, event_id, epoch).await,
        Some(Err(reason)) if reason == "FAQ_NO_MATCH" => review_live_semantic(live, event_id, Some(epoch)).await.map(|_| ()),
        Some(result) => result,
    };
    let Ok(mut inbox) = live.live_inbox.lock() else { return };
    if inbox.smart_epoch != epoch || inbox.smart_inflight != Some(event_id) {
        return;
    }
    // An unavailable or failing LLM must not park the comment as "needs human":
    // speak the operator-configured refusal/fallback line instead.
    let staged = matches!(&decision, Err(reason) if matches!(reason.as_str(),
        "LLM_NOT_CONFIGURED" | "LLM_REQUEST_FAILED" | "LLM_TIMEOUT" | "LLM_INPUT_TOO_LARGE"))
        && stage_llm_fallback(&mut inbox, event_id, Instant::now());
    if let Some(bridge) = &inbox.bridge {
        if !staged && let Some(outcome) = decision.err().as_deref().and_then(review_failure_state) {
            bridge.disposition(event_id, outcome);
        }
        bridge.release_review(event_id);
    }
    inbox.smart_inflight = None;
}

pub(super) fn review_failure_state(reason: &str) -> Option<&'static str> {
    Some(match reason {
        "FAQ_NO_MATCH" | "FAQ_CLARIFY" => "needs_clarification",
        "CHAT_SKIP" => "skipped",
        "CHAT_NO_MATERIAL" => "no_material",
        "CHAT_INVALID_JSON" => "invalid_json",
        "CHAT_INVALID_FIELDS" => "invalid_fields",
        "CHAT_INVALID_TEXT" => "invalid_text",
        "CHAT_BUSINESS_DISABLED" | "CHAT_INVALID_REFERENCE" => "invalid_reference",
        "CHAT_INVALID_RESPONSE" | "CHAT_EMPTY_CONTENT" | "LLM_ANSWER_TRUNCATED" => "invalid_response",
        "REPLY_RULE_BLOCKED" => "reply_blocked",
        "BRIDGE_COMMENT_STALE" | "LIVE_REVIEW_STALE" | "BUSY" => return None,
        _ => "needs_human",
    })
}

/// Stage the configured refusal line as an auto-speakable candidate when the
/// LLM is unavailable or fails, so comments are never parked as "needs human".
pub(super) fn stage_llm_fallback(inbox: &mut LiveInbox, event_id: u32, now: std::time::Instant) -> bool {
    let Some(prefs) = inbox.conversation_preferences.as_ref() else { return false };
    if !prefs.speak_refusal {
        return false;
    }
    let answer = prefs.refusal_text();
    let Some(bridge) = inbox.bridge.as_ref().filter(|bridge| bridge.running()) else {
        return false;
    };
    let Ok(events) = bridge.list(now) else { return false };
    let Some(event) = events.into_iter().find(|event| event.id == event_id) else {
        return false;
    };
    let Some(sequence) = inbox.review_sequence.checked_add(1) else { return false };
    inbox.review_sequence = sequence;
    let candidate = LiveReview {
        review_window: None,
        id: sequence,
        comment_id: event_id,
        revision: 0,
        answer,
        event,
        round: 0,
        epoch: 0,
        request_sequence: 0,
        voice_only: true,
        semantic_question: None,
        origin: ReplyOrigin::ModelFallback,
        conversation: true,
        gift: false,
        welcome: false,
        follow: false,
        like: false,
        social_members: Vec::new(),
        smart_managed: true,
    };
    inbox.enqueue_smart_review(candidate, now);
    true
}

pub(super) fn live_inbox_action(
    live: &Live,
    action: LiveInboxAction,
    id: Option<u32>,
    address: Option<&str>,
) -> Result<LiveInboxView, String> {
    // Serialize listening changes with the transition into private rehearsal.
    // Only actions that consult the rehearsal state take this lock; status,
    // tick, stop and disable actions must keep working while a trial
    // transition is merely in flight.
    let trial = if matches!(
        action,
        LiveInboxAction::Start
            | LiveInboxAction::StartVoice
            | LiveInboxAction::StartChat
            | LiveInboxAction::StartMixed
            | LiveInboxAction::ConfigureAddress
            | LiveInboxAction::Preview
            | LiveInboxAction::PreviewGift
            | LiveInboxAction::PreviewWelcome
            | LiveInboxAction::PreviewFollow
            | LiveInboxAction::PreviewLike
            | LiveInboxAction::Confirm
            | LiveInboxAction::EnableAvatar
            | LiveInboxAction::EnableSmart
            | LiveInboxAction::EnableAutoSpeak
            | LiveInboxAction::EnableAutoGifts
            | LiveInboxAction::EnableAutoWelcome
            | LiveInboxAction::EnableAutoFollow
            | LiveInboxAction::EnableAutoLikes
    ) {
        Some(live.trial.try_lock().map_err(|_| "BUSY")?)
    } else {
        None
    };
    // 场控启动音画自动回复前先做五项资源预检；任一不足显式阻断，不进入自动回复。
    if matches!(action, LiveInboxAction::EnableAvatar)
        && let Some(code) = visual_settings::blocker(live)
    {
        return Err(code.to_owned());
    }
    let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    inbox.refresh_stream_generation();
    inbox.load_policy_revisions(live)?;
    let now = std::time::Instant::now();
    match action {
        LiveInboxAction::ConfigureGifts => return Err("GIFT_POLICY_INVALID".into()),
        LiveInboxAction::ConfigureConversation => return Err("CONVERSATION_PREFS_INVALID".into()),
        LiveInboxAction::Start | LiveInboxAction::StartVoice | LiveInboxAction::StartChat | LiveInboxAction::StartMixed => {
            let trial = trial.as_deref().ok_or("STATE_FAILED")?;
            if trial.opened {
                return Err("TRIAL_ACTIVE".into());
            }
            let voice_mode = !matches!(action, LiveInboxAction::Start);
            let mixed = matches!(action, LiveInboxAction::StartMixed);
            let conversation = matches!(action, LiveInboxAction::StartChat | LiveInboxAction::StartMixed);
            if inbox.voice_busy() {
                return Err("LIVE_VOICE_ACTIVE".into());
            }
            if voice_mode {
                if trial
                    .audio
                    .as_ref()
                    .is_some_and(|audio| audio.status().busy)
                {
                    return Err("TRIAL_ACTIVE".into());
                }
                let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
                let selected = selected.as_ref().ok_or("CONFIG_REQUIRED")?;
                if selected
                    .controller
                    .as_ref()
                    .is_some_and(|controller| controller.status().busy)
                {
                    return Err("BUSY".into());
                }
            }
            if !inbox
                .bridge
                .as_ref()
                .is_some_and(danmaku_bridge::Bridge::running)
            {
                inbox.close();
                let address = inbox.bridge_address(live)?;
                let log = bridge_log(live);
                danmaku_bridge::log_line(log.as_ref(), &format!("command: live_inbox {action:?}"));
                inbox.bridge = Some(danmaku_bridge::Bridge::start_with(
                    address,
                    true,
                    log,
                )?);
            }
            if inbox.voice_mode != voice_mode || inbox.conversation != conversation || inbox.mixed != mixed {
                if (inbox.conversation != conversation || inbox.mixed != mixed)
                    && let Some(bridge) = &inbox.bridge
                {
                    bridge.clear_for_mode_change()?;
                }
                inbox.disable_smart_review();
                inbox.disable_auto_gifts();
                inbox.disable_auto_welcome();
                inbox.disable_auto_follow();
                inbox.disable_auto_likes();
                inbox.review = None;
                inbox.cancel_semantic();
                if let Some(ticket) = inbox.active.take() {
                    ticket.revoke();
                }
                inbox.voice = None;
                inbox.voice_mode = voice_mode;
                inbox.conversation = conversation;
                inbox.mixed = mixed;
                inbox.recent_chat.clear();
                inbox.spoken_chat = None;
            }
        }
        LiveInboxAction::ConfigureAddress => {
            let trial = trial.as_deref().ok_or("STATE_FAILED")?;
            if trial.opened || inbox.bridge.as_ref().is_some_and(|bridge| bridge.running()) {
                return Err("BRIDGE_ADDRESS_ACTIVE".into());
            }
            inbox.save_bridge_address(live, address.ok_or("BRIDGE_ADDRESS_INVALID")?)?;
        }
        LiveInboxAction::Stop => {
            danmaku_bridge::log_line(bridge_log(live).as_ref(), "command: live_inbox Stop");
            inbox.close();
        }
        LiveInboxAction::Status => {
            inbox.settle_voice();
            inbox.read_gift_policy(live)?;
            inbox.load_conversation_preferences(live)?;
        }
        LiveInboxAction::Tick => {
            inbox.settle_voice();
            let _ = inbox.load_conversation_preferences(live);
        }
        LiveInboxAction::EnableAvatar => {
            let trial = trial.as_deref().ok_or("STATE_FAILED")?;
            if trial.opened || inbox.voice_mode || inbox.voice_busy() || inbox.narration.is_some()
                || inbox.review.is_some() || inbox.semantic.is_some() || inbox.smart_review
            {
                return Err("BUSY".into());
            }
            let output = controller(live)?;
            let binding = AvatarBinding::capture(output.local_playback_round(), &output.status())
                .ok_or("REPLY_NOT_AVAILABLE")?;
            inbox.load_conversation_preferences(live)?;
            let bridge = inbox.bridge.as_ref().filter(|b| b.direct() && b.running())
                .ok_or("BRIDGE_DISABLED")?;
            bridge.clear_for_mode_change()?;
            if let Some(prefs) = &inbox.conversation_preferences {
                bridge.smart_admission(Some(&prefs.blocked_words));
            }
            inbox.avatar_round = Some(binding.round);
            inbox.avatar_binding = Some(binding);
            inbox.conversation = true;
            inbox.mixed = true;
            inbox.smart_review = true;
            inbox.auto_speak = true;
        }
        LiveInboxAction::EnableSmart | LiveInboxAction::EnableAutoSpeak => {
            let trial = trial.as_deref().ok_or("STATE_FAILED")?;
            // Rehearsal ownership outranks the bridge guard: report the same
            // TRIAL_ACTIVE as Start*/ConfigureAddress/EnableAvatar instead of
            // folding an open trial into BRIDGE_DISABLED.
            if trial.opened {
                return Err("TRIAL_ACTIVE".into());
            }
            if !inbox.voice_mode || !inbox.bridge.as_ref().is_some_and(|bridge| bridge.running()) {
                return Err("BRIDGE_DISABLED".into());
            }
            if matches!(action, LiveInboxAction::EnableAutoSpeak) {
                if !inbox.smart_review {
                    return Err("BRIDGE_DISABLED".into());
                }
                inbox.director.set_muted(false);
                inbox.director.set_takeover(false);
                inbox.auto_speak = true;
            } else {
                if inbox.semantic.is_some() && !inbox.smart_review {
                    return Err("BUSY".into());
                }
                inbox.director.set_muted(false);
                inbox.director.set_takeover(false);
                inbox.load_conversation_preferences(live)?;
                if let (Some(bridge), Some(prefs)) = (&inbox.bridge, &inbox.conversation_preferences) {
                    if let Some(review) = &inbox.review {
                        bridge.disposition(review.comment_id, "candidate");
                    }
                    bridge.smart_admission(Some(&prefs.blocked_words));
                }
                inbox.smart_review = true;
            }
        }
        LiveInboxAction::DisableSmart => inbox.disable_smart_review(),
        LiveInboxAction::DisableAutoSpeak => {
            // Safety mute and manual takeover outrank every autonomous action.
            inbox.director.set_muted(true);
            inbox.director.set_takeover(true);
            if inbox.avatar_round.is_some() {
                inbox.disable_smart_review();
            }
            inbox.auto_speak = false;
            if inbox.automatic_voice {
                if let Some(voice) = inbox.voice.as_ref().filter(|voice| voice.status().busy) {
                    voice.stop();
                }
                inbox.automatic_voice = false;
            }
        }
        LiveInboxAction::EnableAutoGifts | LiveInboxAction::EnableAutoWelcome
        | LiveInboxAction::EnableAutoFollow | LiveInboxAction::EnableAutoLikes => {
            let trial = trial.as_deref().ok_or("STATE_FAILED")?;
            if trial.opened || !inbox.voice_mode
                || !inbox.bridge.as_ref().is_some_and(|bridge| bridge.running())
            {
                return Err("GIFT_AUTO_UNAVAILABLE".into());
            }
            // Settled gifts arrive as `settled=true` events from the danmaku
            // v1 stream (or the nai_v1 HTTP path); raw combo updates never do.
            if matches!(action, LiveInboxAction::EnableAutoGifts)
                && inbox.bridge.as_ref().and_then(|bridge| bridge.caps())
                    .is_some_and(|caps| !caps.gift)
            {
                return Err("GIFT_AUTO_UNAVAILABLE".into());
            }
            inbox.read_gift_policy(live)?;
            match action {
                LiveInboxAction::EnableAutoGifts => inbox.auto_gifts = true,
                LiveInboxAction::EnableAutoWelcome => inbox.auto_welcome = true,
                LiveInboxAction::EnableAutoFollow => inbox.auto_follow = true,
                _ => inbox.auto_like = true,
            }
        }
        LiveInboxAction::DisableAutoGifts => inbox.disable_auto_gifts(),
        LiveInboxAction::DisableAutoWelcome => inbox.disable_auto_welcome(),
        LiveInboxAction::DisableAutoFollow => inbox.disable_auto_follow(),
        LiveInboxAction::DisableAutoLikes => inbox.disable_auto_likes(),
        LiveInboxAction::Preview | LiveInboxAction::PreviewGift | LiveInboxAction::PreviewWelcome
        | LiveInboxAction::PreviewFollow | LiveInboxAction::PreviewLike | LiveInboxAction::Confirm => {
            let trial = trial.as_deref().ok_or("STATE_FAILED")?;
            if trial.opened {
                return Err("TRIAL_ACTIVE".into());
            }
            if !matches!(action, LiveInboxAction::Confirm)
                && (inbox.semantic.is_some() || inbox.smart_inflight.is_some())
            {
                return Err("BUSY".into());
            }
            if matches!(action, LiveInboxAction::PreviewGift | LiveInboxAction::PreviewWelcome
                | LiveInboxAction::PreviewFollow | LiveInboxAction::PreviewLike)
            {
                inbox.read_gift_policy(live)?;
            }
            let id = id.ok_or("BRIDGE_COMMENT_STALE")?;
            review_live_comment(live, &mut inbox, action, id, now, false)?;
        }
    }
    inbox.promote_review(now);
    inbox.bridge_address(live)?;
    live_inbox_view(&inbox, now)
}

pub(super) fn live_inbox_view(inbox: &LiveInbox, now: std::time::Instant) -> Result<LiveInboxView, String> {
    let active = inbox.bridge.as_ref().filter(|bridge| bridge.running());
    let stream = active.and_then(danmaku_bridge::Bridge::stream_status);
    let room = active.map(danmaku_bridge::Bridge::room).unwrap_or_default();
    let comments = active
        .map(|bridge| bridge.recent(now))
        .transpose()?
        .unwrap_or_default();
    Ok(LiveInboxView {
        narration: inbox.narration.as_ref().map(|narration| NarrationView {
            position: narration.current.map(|index| index + 1),
            total: narration.sentences.len(),
            failure: narration.failure.clone(),
            story: matches!(narration.source, NarrationSource::Story(_)),
            program: match &narration.source {
                NarrationSource::Program(program) => Some(ProgramView {
                    content_id: program.content_id.clone(),
                    round: program.round,
                }),
                _ => None,
            },
        }),
        address: inbox.address.ok_or("BRIDGE_ADDRESS_IO")?.url(),
        listening: active.is_some(),
        direct: active.is_some_and(danmaku_bridge::Bridge::direct),
        stream_connected: stream.is_some_and(|(connected, _, _, _)| connected),
        stream_reconnecting: stream.is_some_and(|(connected, generation, _, _)| !connected && generation > 0),
        last_stream_event_ms: stream.and_then(|(_, _, latest, _)| latest),
        stream_port: stream.and_then(|(_, _, _, port)| port),
        comments,
        review: inbox
            .review
            .as_ref()
            .filter(|candidate| active.is_some() && candidate.event.expires > now)
            .cloned(),
        voice_mode: inbox.voice_mode,
        last_timing: inbox.last_timing,
        avatar_auto: inbox.avatar_round.is_some(),
        voice: inbox.voice.as_ref().map(|voice| voice.status().into()),
        smart_review: inbox.smart_review,
        auto_speak: inbox.auto_speak,
        conversation: inbox.conversation,
        mixed: inbox.mixed,
        queued_reviews: inbox.queued_reviews.len(),
        review_queue_full: !inbox.director.spoken_admission_open(inbox.queued_reviews.len()),
        last_played_sample: inbox.director.last_played_sample(),
        visual_clock: inbox.director.bound_visual(),
        muted: inbox.director.muted(),
        takeover: inbox.director.takeover(),
        conversation_preferences: inbox.conversation_preferences.clone(),
        gift_policy: inbox.gift_policy.clone(),
        auto_gifts: inbox.auto_gifts,
        auto_welcome: inbox.auto_welcome,
        auto_follow: inbox.auto_follow,
        auto_like: inbox.auto_like,
        stream_caps: active.and_then(danmaku_bridge::Bridge::caps),
        stream_stats: active.map(danmaku_bridge::Bridge::stats),
        room_live: room.live,
        room_name: room.name,
        conversation_revision: inbox.policy_revisions.unwrap_or_default().conversation,
        gift_revision: inbox.policy_revisions.unwrap_or_default().gift,
    })
}

pub(super) fn review_live_comment(
    live: &Live,
    inbox: &mut LiveInbox,
    action: LiveInboxAction,
    id: u32,
    now: std::time::Instant,
    queue_candidate: bool,
) -> Result<(), String> {
    let bridge = inbox
        .bridge
        .as_ref()
        .filter(|bridge| bridge.running())
        .ok_or("BRIDGE_DISABLED")?;
    let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
    let selected = selected.as_ref().ok_or("CONFIG_REQUIRED")?;
    let (epoch, request_sequence, round) = if inbox.voice_mode {
        if (!queue_candidate && inbox.voice_busy())
            || selected
                .controller
                .as_ref()
                .is_some_and(|controller| controller.status().busy)
        {
            return Err("BUSY".into());
        }
        (0, 0, 0)
    } else {
        let controller = selected.controller.as_ref().ok_or("REPLY_NOT_AVAILABLE")?;
        let view = controller.status();
        let round = controller.local_playback_round();
        if round == 0 || !faq_playing(&view) {
            return Err("REPLY_NOT_AVAILABLE".into());
        }
        (view.epoch, view.request_sequence, round)
    };
    let memory = confirmed_faq::Memory::default();
    if matches!(action, LiveInboxAction::PreviewGift | LiveInboxAction::PreviewWelcome
        | LiveInboxAction::PreviewFollow | LiveInboxAction::PreviewLike) {
        if !inbox.voice_mode || inbox.review.as_ref().is_some_and(|review| review.event.expires > now) {
            return Err("BUSY".into());
        }
        let event = bridge.list(now)?.into_iter().find(|event| event.id == id)
            .ok_or("BRIDGE_COMMENT_STALE")?;
        let answer = social_group_answer(inbox, id, &[], action, now)?;
        inbox.review_sequence = inbox.review_sequence.checked_add(1).ok_or("STATE_FAILED")?;
        inbox.review = Some(LiveReview {
            review_window: None,
            id: inbox.review_sequence, comment_id: id, revision: 0, answer, event,
            round, epoch, request_sequence, voice_only: true, semantic_question: None,
            origin: if matches!(action, LiveInboxAction::PreviewWelcome) { ReplyOrigin::Welcome } else { ReplyOrigin::Thanks },
            conversation: inbox.conversation,
            gift: matches!(action, LiveInboxAction::PreviewGift),
            welcome: matches!(action, LiveInboxAction::PreviewWelcome),
            follow: matches!(action, LiveInboxAction::PreviewFollow),
            like: matches!(action, LiveInboxAction::PreviewLike),
            social_members: Vec::new(), smart_managed: false,
        });
        bridge.disposition(id, "candidate");
        return Ok(());
    }
    if matches!(action, LiveInboxAction::Preview) {
        if !queue_candidate && inbox.review.as_ref().is_some_and(|review| {
            (review.gift || review.welcome || review.follow || review.like || review.smart_managed)
                && review.event.expires > now
        }) {
            return Err("BUSY".into());
        }
        if inbox.conversation && !inbox.mixed {
            return Err("REPLY_NOT_AVAILABLE".into());
        }
        let faq = selected.faq.as_ref().map_err(|error| *error)?;
        let revision = faq.revision.ok_or("FAQ_NO_MATCH")?;
        if !queue_candidate { inbox.review = None; }
        let event = bridge
            .list(now)?
            .into_iter()
            .find(|event| event.id == id && !event.content.is_empty())
            .ok_or("BRIDGE_COMMENT_STALE")?;
        let answer = faq.answer(&event.content, "", &memory)?;
        inbox.review_sequence = inbox.review_sequence.checked_add(1).ok_or("STATE_FAILED")?;
        let candidate = LiveReview {
            review_window: None,
            id: inbox.review_sequence,
            comment_id: event.id,
            revision,
            answer: answer.text,
            event,
            round,
            epoch,
            request_sequence,
            voice_only: inbox.voice_mode,
            semantic_question: None,
            origin: ReplyOrigin::Faq,
            conversation: false,
            gift: false,
            welcome: false,
            follow: false,
            like: false,
            social_members: Vec::new(),
            smart_managed: queue_candidate,
        };
        if queue_candidate {
            inbox.enqueue_smart_review(candidate, now);
        } else {
            inbox.review = Some(candidate);
        }
    } else {
        let candidate = inbox.review.as_ref().ok_or("LIVE_REVIEW_STALE")?;
        if !candidate.matches(id, epoch, request_sequence, round, now)
            || candidate.voice_only != inbox.voice_mode
            || (!inbox.mixed && candidate.conversation != inbox.conversation)
        {
            return Err("LIVE_REVIEW_STALE".into());
        }
        if bridge.direct() && !bridge.list(now)?.iter().any(|event| event.id == candidate.event.id) {
            return Err("LIVE_REVIEW_STALE".into());
        }
        let social_kind = if candidate.gift {
            Some(LiveInboxAction::PreviewGift)
        } else if candidate.welcome {
            Some(LiveInboxAction::PreviewWelcome)
        } else if candidate.follow {
            Some(LiveInboxAction::PreviewFollow)
        } else if candidate.like {
            Some(LiveInboxAction::PreviewLike)
        } else {
            None
        };
        if let Some(kind) = social_kind {
            let expected = social_group_answer(inbox, candidate.event.id, &candidate.social_members, kind, now)?;
            if !inbox.voice_mode || expected != candidate.answer {
                return Err("LIVE_REVIEW_STALE".into());
            }
        } else if !candidate.conversation {
            let faq = selected.faq.as_ref().map_err(|error| *error)?;
            let question = candidate.semantic_question.as_deref().unwrap_or(&candidate.event.content);
            if faq.revision != Some(candidate.revision)
                || faq.answer(question, "", &memory)?.text != candidate.answer
            {
                return Err("LIVE_REVIEW_STALE".into());
            }
        }
        let question = candidate.event.content.clone();
        let answer = candidate.answer.clone();
        let task = if social_kind.is_some() {
            DirectorTask::AutoSocial
        } else {
            DirectorTask::Reply
        };
        if inbox.voice_mode {
            let voice = voice_output(selected)?;
            if candidate.event.expires <= std::time::Instant::now() {
                return Err("LIVE_REVIEW_STALE".into());
            }
            if let Some(kind) = social_kind
                && !candidate.social_members.is_empty()
                && social_group_answer(inbox, candidate.event.id, &candidate.social_members, kind, std::time::Instant::now())? != answer
            {
                return Err("LIVE_REVIEW_STALE".into());
            }
            let has_mainline = inbox.narration.as_ref().is_some_and(|narration| {
                narration.failure.is_none()
                    && inbox.spoken_event.is_none()
                    && !inbox.voice_busy()
            });
            let director = &mut inbox.director;
            let sequence = &mut inbox.director_request;
            let request = director_request(director, sequence, task, has_mainline)?;
            let dispatch = std::time::Instant::now();
            voice.start(answer.clone())?;
            if inbox.director.commit_grant(director_now(), request).is_err() {
                voice.stop();
                return Err("BUSY".into());
            }
            inbox.active_timing = candidate.review_window.map(|window| {
                ReplyTiming::new(candidate.event.id, bridge.received_at(candidate.event.id), window, dispatch)
            });
            inbox.voice = Some(voice);
            inbox.spoken_chat = (candidate.conversation
                && !candidate.gift
                && !candidate.welcome
                && !candidate.follow
                && !candidate.like)
                .then_some(answer);
            inbox.spoken_social_members = candidate.social_members.clone();
            inbox.spoken_event = Some((candidate.event.id, candidate.origin));
            bridge.disposition(candidate.event.id, "speaking");
            for &id in &candidate.social_members {
                bridge.disposition(id, "speaking");
                let _ = bridge.take(id, now);
            }
        } else {
            let controller = selected.controller.as_ref().ok_or("REPLY_NOT_AVAILABLE")?;
            let ticket = nai_workbench_host::live_supervisor::AutomaticReplyTicket::new(
                candidate.event.expires,
                round,
            );
            if candidate.smart_managed && (inbox.avatar_round != Some(round) || !inbox.auto_speak
                || inbox.avatar_reply.is_some() || !inbox.smart_review)
            {
                return Err("LIVE_REVIEW_STALE".into());
            }
            // 单任务驱动音画：绑定未释放时只接受当前任务的时钟，旧帧/旧时钟直接判过期。
            let clock = VisualClock {
                round: candidate.round,
                epoch: candidate.epoch,
                request_sequence: candidate.request_sequence,
            };
            if inbox.director.bound_visual().is_some() && !inbox.director.accepts_visual(clock) {
                return Err("LIVE_REVIEW_STALE".into());
            }
            if clock.round == 0 {
                return Err("VISUAL_ROUND_INVALID".into());
            }
            let director = &mut inbox.director;
            let sequence = &mut inbox.director_request;
            let request = director_request(director, sequence, task, false)?;
            controller.reviewed_reply(
                question,
                answer.clone(),
                ticket.clone(),
                candidate.request_sequence,
            )?;
            let permit = match inbox.director.commit_grant(director_now(), request) {
                Ok(permit) => permit,
                Err(_) => return Err("BUSY".into()),
            };
            if let Err(error) = inbox.director.bind_visual(permit.id, clock) {
                // 绑定失败视作音画任务异常：立即撤权阻止旧帧继续播放。
                inbox.director.set_muted(true);
                return Err(error.code().into());
            }
            if candidate.smart_managed {
                inbox.avatar_reply = Some(AvatarReply {
                    id: candidate.comment_id,
                    origin: candidate.origin,
                    answer: candidate.conversation.then_some(answer),
                    expires: candidate.event.expires,
                });
                bridge.disposition(candidate.comment_id, "avatar_submitted");
            }
            inbox.active = Some(ticket);
        }
        // Same-UID greeting cooldown (I01 welcome ordering): remember every UID
        // that actually took part in a delivered welcome, including members
        // merged into the same greeting.
        if candidate.welcome {
            let mut ids = vec![candidate.event.id];
            ids.extend(candidate.social_members.iter().copied());
            let _ = bridge.note_welcome(&ids, now);
        }
        let event_id = candidate.event.id;
        inbox.review = None;
        // Consume only after the single host action slot accepts submission.
        let _ = bridge.take(event_id, now);
    }
    Ok(())
}
