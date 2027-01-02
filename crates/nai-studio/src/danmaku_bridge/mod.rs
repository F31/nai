use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod adapter;

const PORT: u16 = nai_contracts::identifiers::DEFAULT_EVENT_PORT;
const LIMIT: usize = 16;
const TTL: Duration = Duration::from_secs(30);
const VIEWER_TTL: Duration = Duration::from_secs(120);
/// Same-UID greeting cooldown (default 10 minutes, session-scoped).
const WELCOME_COOLDOWN: Duration = Duration::from_secs(600);
const VIEWER_LIMIT: usize = 64;
const RECENT_LIMIT: usize = 64;
const RECENT_TTL: Duration = Duration::from_secs(120);
const HEADER: usize = 4096;
const BODY: usize = 8192;
const SEEN_ID_LIMIT: usize = 512;
const SEEN_ID_TTL: Duration = Duration::from_secs(120);
const SEEN_VIEWER_LIMIT: usize = 256;
const SEEN_VIEWER_TTL: Duration = Duration::from_secs(3600);
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Address {
    port: u16,
}

impl Default for Address {
    fn default() -> Self {
        Self { port: PORT }
    }
}

impl Address {
    pub fn parse(raw: &str) -> Result<Self, &'static str> {
        let raw = raw.trim();
        let port = raw
            .strip_prefix("http://127.0.0.1:")
            .ok_or("BRIDGE_ADDRESS_INVALID")?;
        let port = port.strip_suffix('/').unwrap_or(port);
        if port.is_empty() || port.len() > 5 || !port.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err("BRIDGE_ADDRESS_INVALID");
        }
        let port = port.parse::<u16>().map_err(|_| "BRIDGE_ADDRESS_INVALID")?;
        Self { port }.validate()
    }

    pub fn validate(self) -> Result<Self, &'static str> {
        if self.port == 0 {
            return Err("BRIDGE_ADDRESS_INVALID");
        }
        Ok(self)
    }

    pub fn url(self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

#[derive(Deserialize)]
struct Payload {
    platform: String,
    content: String,
    #[serde(default)]
    nick: String,
    #[serde(default)]
    kind: String,
    uid: Option<String>,
    room: Option<String>,
    generation: Option<u32>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Incoming {
    Social(SocialPayload),
    Comment(Payload),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SocialPayload {
    version: u8,
    source: String,
    platform: String,
    room: String,
    generation: u32,
    event_id: String,
    occurred_at_ms: u64,
    nick: String,
    uid: Option<String>,
    kind: String,
    #[serde(default, deserialize_with = "present")]
    gift_item: Option<String>,
    #[serde(default, deserialize_with = "present")]
    gift_num: Option<u32>,
    #[serde(default)]
    gift_value: Option<u64>,
    #[serde(default)]
    gift_group: Option<String>,
    #[serde(default, deserialize_with = "present")]
    settled: Option<bool>,
}

fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SocialKind {
    Join,
    Gift {
        gift_item: String,
        gift_num: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        gift_value: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        gift_group: Option<String>,
    },
    Follow,
    Like {
        count: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SocialEnqueue {
    New,
    Merged,
    Rejected,
}

fn token(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn valid_label(value: &str) -> bool {
    !value.trim().is_empty() && value.chars().count() <= 64 && !value.chars().any(char::is_control)
}

#[derive(Clone, Copy, Default, Serialize)]
struct ViewerActivity {
    comments: u32,
    joins: u32,
    gifts: u32,
    gift_units: u32,
}

struct Viewer {
    uid: String,
    scoped: bool,
    last_seen: Instant,
    activity: ViewerActivity,
}

#[derive(Clone, Serialize)]
pub struct Comment {
    pub id: u32,
    pub content: String,
    nick: String,
    #[serde(flatten)]
    social: Option<SocialKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    previous_activity: Option<ViewerActivity>,
    #[serde(skip)]
    uid: Option<String>,
    #[serde(skip)]
    scoped: bool,
    #[serde(skip)]
    social_occurred_ms: Option<u64>,
    #[serde(skip)]
    pub expires: Instant,
}

impl Comment {
    pub fn join(&self) -> Option<&str> {
        matches!(self.social, Some(SocialKind::Join)).then_some(self.nick.as_str())
    }
    pub fn gift(&self) -> Option<(&str, &str, u32)> {
        match self.social.as_ref()? {
            SocialKind::Gift {
                gift_item,
                gift_num,
                ..
            } => Some((&self.nick, gift_item, *gift_num)),
            SocialKind::Join | SocialKind::Follow | SocialKind::Like { .. } => None,
        }
    }

    pub fn follow(&self) -> Option<&str> {
        matches!(self.social, Some(SocialKind::Follow)).then_some(self.nick.as_str())
    }

    pub fn like(&self) -> Option<u32> {
        match self.social.as_ref()? {
            SocialKind::Like { count } => Some(*count),
            _ => None,
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn pending(id: u32) -> Self {
        Self {
            id,
            content: "测试评论".into(),
            nick: "观众".into(),
            social: None,
            previous_activity: None,
            uid: None,
            scoped: false,
            social_occurred_ms: None,
            expires: Instant::now() + std::time::Duration::from_secs(30),
        }
    }
}

const QUESTION_WINDOW: Duration = Duration::from_secs(10);

fn question_key(text: &str) -> Option<&str> {
    let trimmed = text.trim_end_matches(['?', '？']);
    let key = trimmed.trim_end();
    (trimmed.len() < text.len() && key.chars().any(char::is_alphanumeric)).then_some(key)
}

struct Recent {
    question_scope: Option<(String, u32)>,
    event: Comment,
    received: Instant,
    received_at_ms: Option<u64>,
    submitted: bool,
    disposition: Option<&'static str>,
    display: Option<StreamDisplay>,
}

#[derive(Clone, Serialize)]
struct StreamDisplay {
    platform: String,
    kind: String,
    body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    nick: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uid: Option<String>,
}

#[derive(Serialize)]
pub struct InboxRow {
    #[serde(flatten)]
    pub event: Comment,
    received_at_ms: Option<u64>,
    expired: bool,
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    display: Option<StreamDisplay>,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct StreamStats {
    pub lines: u64,
    pub parsed: u64,
    pub connects: u64,
    pub parse_errors: u64,
    pub duplicate_ids: u64,
    pub stale_generation: u64,
    pub viewer_duplicate: u64,
    pub raw_gifts: u64,
    pub settled_gifts: u64,
    pub dropped: u64,
    pub dropped_chat: u64,
    pub repeated_chat: u64,
    pub grouped_chat: u64,
    pub displaced_chat: u64,
    pub dropped_social: u64,
    pub filtered: u64,
    pub live_updates: u64,
}

/// Per-kind consumer capabilities for the direct event stream. Raw combo gifts
/// (`settled=false`) are display-only by contract; only settled gifts may be
/// thanked. Chat/enter/follow/like are consumed locally and rate-limited.
#[derive(Clone, Copy, Serialize)]
pub struct StreamCaps {
    pub chat: bool,
    pub gift: bool,
    pub gift_raw: bool,
    pub enter: bool,
    pub follow: bool,
    pub like: bool,
    pub subscribe: bool,
    pub super_chat: bool,
}

pub const STREAM_CAPS: StreamCaps = StreamCaps {
    chat: true,
    gift: true,
    gift_raw: false,
    enter: true,
    follow: true,
    like: true,
    subscribe: true,
    super_chat: true,
};

#[derive(Clone, Default, Serialize)]
pub struct RoomState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl RoomState {
    pub fn update(&mut self, live: Option<bool>, name: Option<String>) {
        if live.is_some() {
            self.live = live;
        }
        if name.is_some() {
            self.name = name.map(|name| name.chars().take(64).collect());
        }
    }
}

#[derive(Default)]
struct Inbox {
    pending: VecDeque<Comment>,
    smart_words: Option<Vec<String>>,
    reviewing: Option<u32>,
    recent: VecDeque<Recent>,
    seen: VecDeque<Comment>,
    seen_social: VecDeque<(String, Instant)>,
    seen_ids: VecDeque<(String, Instant)>,
    seen_viewers: VecDeque<(String, Instant)>,
    stream_scope: Option<(String, u32)>,
    social_scope: Option<(String, u32)>,
    stats: StreamStats,
    room: RoomState,
    allow_social: bool,
    show_direct_comments: bool,
    viewers: VecDeque<Viewer>,
    last_stream_event_ms: Option<u64>,
    /// Hashed `(room, uid)` -> wall-clock Instant of the last delivered welcome.
    welcome_cooldown: HashMap<String, Instant>,
}

impl Inbox {
    fn prune(&mut self, now: Instant) {
        self.pending.retain(|c| c.expires > now);
        self.recent.retain(|row| {
            (self.show_direct_comments && row.display.is_some())
                || now.saturating_duration_since(row.received) < RECENT_TTL
        });
        self.seen.retain(|c| c.expires > now);
        self.seen_social.retain(|(_, expires)| *expires > now);
        self.seen_ids.retain(|(_, expires)| *expires > now);
        self.seen_viewers.retain(|(_, expires)| *expires > now);
        self.viewers
            .retain(|viewer| now.saturating_duration_since(viewer.last_seen) < VIEWER_TTL);
        self.welcome_cooldown
            .retain(|_, at| now.saturating_duration_since(*at) < WELCOME_COOLDOWN);
    }

    fn welcome_key(&self, uid: &str) -> String {
        let room = self
            .social_scope
            .as_ref()
            .or(self.stream_scope.as_ref())
            .map(|(room, _)| room.as_str())
            .unwrap_or("");
        crate::viewer_memory::viewer_key(room, uid)
    }

    fn welcome_cooling(&self, row: &Recent, now: Instant) -> bool {
        let Some(uid) = row.event.uid.as_deref() else {
            return false;
        };
        self.welcome_cooldown
            .get(&self.welcome_key(uid))
            .is_some_and(|at| now.saturating_duration_since(*at) < WELCOME_COOLDOWN)
    }

    /// Idempotency by the contract `id`; returns true when the id was seen.
    fn seen_id(&mut self, id: &str, now: Instant) -> bool {
        if self.seen_ids.iter().any(|(seen, _)| seen == id) {
            return true;
        }
        if self.seen_ids.len() >= SEEN_ID_LIMIT {
            self.seen_ids.pop_front();
        }
        self.seen_ids.push_back((id.to_owned(), now + SEEN_ID_TTL));
        false
    }

    fn viewer_known(&self, key: &str) -> bool {
        self.seen_viewers.iter().any(|(seen, _)| seen == key)
    }

    fn mark_viewer(&mut self, key: String, now: Instant) {
        if self.seen_viewers.len() >= SEEN_VIEWER_LIMIT {
            self.seen_viewers.pop_front();
        }
        self.seen_viewers.push_back((key, now + SEEN_VIEWER_TTL));
    }

    /// Adopt a new room/generation scope; stale social thanks are revoked.
    fn adopt_stream_scope(&mut self, room: String, generation: u32) {
        if self.stream_scope.as_ref() == Some(&(room.clone(), generation)) {
            return;
        }
        self.stream_scope = Some((room.clone(), generation));
        self.social_scope = Some((room, generation));
        self.seen_viewers.clear();
        self.revoke_social_rows();
    }

    /// Drop pending social rows (gifts/joins/follows/likes) of the old scope and
    /// mark their list rows expired so they can never be thanked late.
    fn revoke_social_rows(&mut self) {
        let revoked: Vec<u32> = self
            .pending
            .iter()
            .filter(|row| row.social.is_some())
            .map(|row| row.id)
            .collect();
        self.pending.retain(|row| row.social.is_none());
        for row in &mut self.recent {
            if row.disposition.is_none()
                && row.event.social.is_some()
                && revoked.contains(&row.event.id)
            {
                row.disposition = Some("expired");
            }
        }
    }

    fn record(&mut self, event: &Comment, now: Instant) {
        if !self.allow_social && !self.show_direct_comments {
            return;
        }
        let limit = if self.show_direct_comments {
            200
        } else {
            RECENT_LIMIT
        };
        if self.recent.len() >= limit {
            // Review and social selection read recent rows. Keep live queue entries
            // reachable even if display-only traffic rotates the entire history.
            // Both history limits are greater than LIMIT.
            let oldest_free = self
                .recent
                .iter()
                .position(|row| !self.pending.iter().any(|item| item.id == row.event.id))
                .unwrap_or(0);
            self.recent.remove(oldest_free);
        }
        let received_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|time| u64::try_from(time.as_millis()).ok());
        self.recent.push_back(Recent {
            question_scope: None,
            event: event.clone(),
            received: now,
            received_at_ms,
            submitted: false,
            disposition: None,
            display: None,
        });
    }

    /// Record an HTTP ingress row with the same `display` shape the
    /// subscription adapter produces, so both bridges render identically.
    fn record_with_display(&mut self, event: &Comment, display: StreamDisplay, now: Instant) {
        self.record(event, now);
        if let Some(row) = self
            .recent
            .back_mut()
            .filter(|row| row.event.id == event.id)
        {
            row.display = Some(display);
        }
    }

    // Only rank unreviewed comments. min_by_key preserves arrival order on ties.
    fn review_head(&self, now: Instant) -> Option<(u32, usize)> {
        let mut count = 0;
        let row = self
            .recent
            .iter()
            .filter(|row| {
                row.disposition.is_none()
                    && !row.submitted
                    && row.event.social.is_none()
                    && row.event.expires > now
            })
            .min_by_key(|row| {
                count += 1;
                if now.saturating_duration_since(row.received) >= QUESTION_WINDOW {
                    0
                } else if row.event.content.contains(['?', '？']) {
                    1
                } else {
                    2
                }
            })?;
        Some((row.event.id, count))
    }

    fn recent_rows(&mut self, now: Instant) -> Vec<InboxRow> {
        self.prune(now);
        self.recent
            .iter()
            .map(|row| InboxRow {
                event: row.event.clone(),
                received_at_ms: row.received_at_ms,
                expired: row.event.expires <= now,
                display: row.display.clone(),
                state: if row.event.expires <= now
                    && matches!(row.disposition, Some("candidate" | "queued_review"))
                {
                    "review_expired"
                } else if row.event.expires <= now
                    && row.disposition.is_none()
                    && row.event.social.is_some()
                {
                    "expired"
                } else if let Some(state) = row.disposition {
                    state
                } else if row.event.social.is_some() {
                    "received"
                } else if row.submitted {
                    "submitted"
                } else if row.event.expires <= now {
                    "expired"
                } else {
                    "pending"
                },
            })
            .collect()
    }

    fn observe_viewer(&mut self, row: &mut Comment, now: Instant) {
        let Some(uid) = row.uid.as_ref().filter(|_| self.allow_social) else {
            return;
        };
        let prior = self
            .viewers
            .iter()
            .position(|viewer| viewer.uid == *uid && viewer.scoped == row.scoped)
            .and_then(|index| self.viewers.remove(index));
        let mut activity = prior
            .as_ref()
            .map_or_else(ViewerActivity::default, |viewer| viewer.activity);
        row.previous_activity = prior.map(|viewer| viewer.activity);
        match &row.social {
            None => activity.comments = activity.comments.saturating_add(1),
            Some(SocialKind::Join) => activity.joins = activity.joins.saturating_add(1),
            Some(SocialKind::Gift { gift_num, .. }) => {
                activity.gifts = activity.gifts.saturating_add(1);
                activity.gift_units = activity.gift_units.saturating_add(*gift_num);
            }
            Some(SocialKind::Follow | SocialKind::Like { .. }) => {}
        }
        if self.viewers.len() >= VIEWER_LIMIT {
            self.viewers.pop_front();
        }
        self.viewers.push_back(Viewer {
            uid: uid.clone(),
            scoped: row.scoped,
            last_seen: now,
            activity,
        });
    }

    fn enqueue(&mut self, payload: Payload, now: Instant) -> &'static str {
        self.enqueue_chat(payload, now, None)
    }

    fn enqueue_chat(
        &mut self,
        payload: Payload,
        now: Instant,
        stream: Option<(&str, u32)>,
    ) -> &'static str {
        self.prune(now);
        let content = payload.content.trim();
        let nick = payload.nick.trim();
        if payload.platform != "抖音"
            || !matches!(payload.kind.as_str(), "" | "comment" | "chat")
            || content.is_empty()
            || content.chars().count() > 256
            || nick.chars().count() > 64
            || content.chars().chain(nick.chars()).any(char::is_control)
        {
            return "filtered";
        }
        let scope = match (payload.room, payload.generation) {
            (Some(room), Some(generation)) if token(&room) && generation > 0 => {
                Some((room, generation))
            }
            (None, None) => None,
            _ => return "filtered",
        };
        if scope
            .as_ref()
            .zip(self.social_scope.as_ref())
            .is_some_and(|(claimed, current)| claimed != current)
        {
            return "scope_mismatch";
        }
        let scoped = scope.is_some();
        let uid = payload.uid.filter(|uid| token(uid));
        if self.seen.iter().any(|c| {
            c.scoped == scoped
                && c.content == content
                && match (&c.uid, &uid) {
                    (Some(a), Some(b)) => a == b,
                    (None, None) => c.nick == nick,
                    _ => false,
                }
        }) {
            return "duplicate";
        }
        let question = self
            .smart_words
            .as_ref()
            .filter(|words| self.show_direct_comments && !words.iter().any(|w| content.contains(w)))
            .and_then(|_| question_key(content));
        if let (Some(key), Some((room, generation))) = (question, stream)
            && self
                .recent
                .iter()
                .rev()
                .take_while(|r| now.saturating_duration_since(r.received) < QUESTION_WINDOW)
                .any(|r| {
                    r.question_scope
                        .as_ref()
                        .is_some_and(|(name, gen_id)| name == room && *gen_id == generation)
                        && !r.submitted
                        && r.event.expires > now
                        && matches!(r.disposition, None | Some("candidate" | "queued_review"))
                        && question_key(&r.event.content) == Some(key)
                        && self.pending.iter().any(|item| item.id == r.event.id)
                })
        {
            return "grouped";
        }
        if self.seen.len() >= LIMIT * 4 {
            return "full";
        }
        let victim = if self.pending.len() >= LIMIT {
            if question.is_none() {
                return "full";
            }
            let Some(index) = self.recent.iter().rposition(|row| {
                row.disposition.is_none()
                    && !row.submitted
                    && row.event.social.is_none()
                    && self.reviewing != Some(row.event.id)
                    && now.saturating_duration_since(row.received) < QUESTION_WINDOW
                    && !row.event.content.contains(['?', '？'])
                    && self.pending.iter().any(|item| item.id == row.event.id)
            }) else {
                return "full";
            };
            Some(index)
        } else {
            None
        };
        let Ok(id) =
            NEXT_ID.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        else {
            return "full";
        };
        if let Some(index) = victim {
            let row = &mut self.recent[index];
            row.disposition = Some("chat_displaced");
            self.pending.retain(|item| item.id != row.event.id);
            self.stats.displaced_chat = self.stats.displaced_chat.saturating_add(1);
        }
        if self.allow_social
            && let Some(scope) = scope
        {
            self.social_scope = Some(scope);
        }
        let display = StreamDisplay {
            platform: "抖音".into(),
            kind: "Chat".into(),
            body: content.to_owned(),
            nick: Some(nick.to_owned()),
            uid: None,
        };
        let mut comment = Comment {
            id,
            content: content.into(),
            nick: nick.into(),
            social: None,
            uid,
            scoped,
            social_occurred_ms: None,
            previous_activity: None,
            expires: now + TTL,
        };
        self.observe_viewer(&mut comment, now);
        self.record_with_display(&comment, display, now);
        if question.is_some()
            && let Some(row) = self.recent.back_mut()
        {
            row.question_scope = stream.map(|(room, generation)| (room.to_owned(), generation));
        }
        self.pending.push_back(comment.clone());
        self.seen.push_back(comment);
        "queued"
    }

    fn enqueue_social(
        &mut self,
        payload: SocialPayload,
        now: Instant,
        unix_ms: u64,
    ) -> &'static str {
        if !self.allow_social
            || payload.version != 1
            || payload.source != "danmaku"
            || payload.platform != "抖音"
            || !token(&payload.room)
            || !token(&payload.event_id)
            || payload.generation == 0
            || !valid_label(&payload.nick)
        {
            return "filtered";
        }
        let event = match (
            payload.kind.as_str(),
            payload.gift_item,
            payload.gift_num,
            payload.settled,
        ) {
            ("join", None, None, None) => SocialKind::Join,
            ("gift", Some(gift_item), Some(gift_num), Some(true))
                if valid_label(&gift_item) && (1..=1_000_000).contains(&gift_num) =>
            {
                SocialKind::Gift {
                    gift_item,
                    gift_num,
                    gift_value: payload.gift_value.filter(|value| *value <= 100_000_000),
                    gift_group: payload.gift_group.filter(|group| token(group)),
                }
            }
            _ => return "filtered",
        };
        let Some(age) = unix_ms.checked_sub(payload.occurred_at_ms) else {
            return "stale";
        };
        let ttl_ms = TTL.as_millis() as u64;
        if age >= ttl_ms || !(1..=9_007_199_254_740_991).contains(&payload.occurred_at_ms) {
            return "stale";
        }
        self.prune(now);
        let scope = (payload.room, payload.generation);
        if self
            .social_scope
            .as_ref()
            .is_some_and(|current| current != &scope)
        {
            return "scope_mismatch";
        }
        if self
            .seen_social
            .iter()
            .any(|(id, _)| id == &payload.event_id)
        {
            return "duplicate";
        }
        if self.pending.len() >= LIMIT
            || self
                .pending
                .iter()
                .filter(|row| row.social.is_some())
                .count()
                >= LIMIT / 2
            || self.seen_social.len() >= LIMIT * 2
        {
            return "full";
        }
        let Ok(id) =
            NEXT_ID.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        else {
            return "full";
        };
        self.social_scope = Some(scope);
        let expires = now + Duration::from_millis(ttl_ms - age);
        self.seen_social.push_back((payload.event_id, now + TTL));
        let mut row = Comment {
            id,
            content: String::new(),
            nick: payload.nick,
            social: Some(event),
            uid: payload.uid.filter(|uid| token(uid)),
            scoped: true,
            social_occurred_ms: Some(payload.occurred_at_ms),
            previous_activity: None,
            expires,
        };
        let display = match row.social.as_ref() {
            Some(SocialKind::Join) => Some(StreamDisplay {
                platform: "抖音".into(),
                kind: "EnterRoom".into(),
                body: "进入直播间".into(),
                nick: Some(row.nick.clone()),
                uid: None,
            }),
            Some(SocialKind::Gift {
                gift_item,
                gift_num,
                gift_value,
                ..
            }) => {
                let mut body = format!("送出 {gift_item} × {gift_num}");
                if let Some(value) = gift_value {
                    body.push_str(&format!("（{value} 钻）"));
                }
                Some(StreamDisplay {
                    platform: "抖音".into(),
                    kind: "Gift".into(),
                    body: body.chars().take(2048).collect(),
                    nick: Some(row.nick.clone()),
                    uid: None,
                })
            }
            _ => None,
        };
        self.observe_viewer(&mut row, now);
        match display {
            Some(display) => self.record_with_display(&row, display, now),
            None => self.record(&row, now),
        }
        self.pending.push_back(row);
        "queued"
    }

    /// Direct-stream social events (no room scope or event id; dedup by an
    /// unacknowledged same-nick row). Likes coalesce into one open pending row.
    fn enqueue_stream_social(
        &mut self,
        social: SocialKind,
        nick: Option<String>,
        uid: Option<String>,
        now: Instant,
    ) -> SocialEnqueue {
        let nick = nick
            .filter(|nick| valid_label(nick))
            .unwrap_or_else(|| "朋友".into());
        self.prune(now);
        if let SocialKind::Like { count } = &social
            && let Some(position) = self.pending.iter().position(|row| row.like().is_some())
        {
            let id = self.pending[position].id;
            let open = self
                .recent
                .iter()
                .any(|row| row.event.id == id && row.disposition.is_none() && !row.submitted);
            if open {
                if let Some(SocialKind::Like { count: total }) = &mut self.pending[position].social
                {
                    *total = total.saturating_add(*count).min(999_999);
                }
                return SocialEnqueue::Merged;
            }
        }
        // Per-user idempotency (uid, else nick) lives in the stream router;
        // this only enforces queue capacity.
        if self.pending.len() >= LIMIT
            || self
                .pending
                .iter()
                .filter(|row| row.social.is_some())
                .count()
                >= LIMIT / 2
        {
            return SocialEnqueue::Rejected;
        }
        let Ok(id) =
            NEXT_ID.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        else {
            return SocialEnqueue::Rejected;
        };
        let mut row = Comment {
            id,
            content: String::new(),
            nick,
            social: Some(social),
            uid: uid.filter(|uid| token(uid)),
            scoped: false,
            social_occurred_ms: None,
            previous_activity: None,
            expires: now + TTL,
        };
        self.observe_viewer(&mut row, now);
        self.record(&row, now);
        self.pending.push_back(row);
        SocialEnqueue::New
    }
}

pub struct Bridge {
    stop: Arc<AtomicBool>,
    inbox: Arc<Mutex<Inbox>>,
    direct: bool,
    connection: Option<Arc<DirectConnection>>,
}

#[derive(Default)]
struct DirectConnection {
    connected: AtomicBool,
    generation: AtomicU32,
    port: AtomicU32,
}

impl Bridge {
    /// Start listening. In stream mode `log` receives connection/stat lines.
    pub fn start_with(
        address: Address,
        allow_social: bool,
        log: Option<PathBuf>,
    ) -> Result<Self, &'static str> {
        let endpoint = SocketAddr::from((Ipv4Addr::LOCALHOST, address.port));
        if address.port == PORT {
            return Self::scan_subscription(PORT, allow_social, log);
        }
        let listener = TcpListener::bind(endpoint).map_err(|_| "BRIDGE_BIND_FAILED")?;
        Self::start_listener(listener, allow_social)
    }

    #[cfg(test)]
    fn connect_subscription(endpoint: SocketAddr, live: bool) -> Result<Self, &'static str> {
        Self::connect_subscription_at(None, Some(endpoint), None, live, None)
    }

    #[cfg(test)]
    fn scan_port_file(port_file: PathBuf, live: bool) -> Result<Self, &'static str> {
        Self::connect_subscription_at(None, None, Some(port_file), live, None)
    }

    #[cfg(test)]
    fn connect_subscription_at(
        base_port: Option<u16>,
        fixed: Option<SocketAddr>,
        port_file: Option<PathBuf>,
        live: bool,
        log: Option<PathBuf>,
    ) -> Result<Self, &'static str> {
        let connection = Arc::new(DirectConnection::default());
        let bridge = Self {
            stop: Arc::new(AtomicBool::new(false)),
            inbox: Arc::new(Mutex::new(Inbox {
                allow_social: live,
                show_direct_comments: live,
                ..Inbox::default()
            })),
            direct: true,
            connection: Some(connection.clone()),
        };
        let stop = bridge.stop.clone();
        let inbox = bridge.inbox.clone();
        std::thread::Builder::new()
            .name("nai-danmaku-stream".into())
            .spawn(move || {
                run_subscription(base_port, fixed, port_file, log, &connection, &inbox, &stop)
            })
            .map_err(|_| "BRIDGE_BIND_FAILED")?;
        Ok(bridge)
    }

    fn scan_subscription(
        base_port: u16,
        live: bool,
        log: Option<PathBuf>,
    ) -> Result<Self, &'static str> {
        let connection = Arc::new(DirectConnection::default());
        let bridge = Self {
            stop: Arc::new(AtomicBool::new(false)),
            inbox: Arc::new(Mutex::new(Inbox {
                allow_social: live,
                show_direct_comments: live,
                ..Inbox::default()
            })),
            direct: true,
            connection: Some(connection.clone()),
        };
        let stop = bridge.stop.clone();
        let inbox = bridge.inbox.clone();
        let port_file = event_port_file();
        log_line(
            log.as_ref(),
            &format!("start: base_port={base_port} port_file={:?}", port_file),
        );
        std::thread::Builder::new()
            .name("nai-danmaku-stream".into())
            .spawn(move || {
                run_subscription(
                    Some(base_port),
                    None,
                    port_file,
                    log,
                    &connection,
                    &inbox,
                    &stop,
                )
            })
            .map_err(|_| "BRIDGE_BIND_FAILED")?;
        Ok(bridge)
    }

    pub fn start_listener(listener: TcpListener, allow_social: bool) -> Result<Self, &'static str> {
        listener
            .set_nonblocking(true)
            .map_err(|_| "BRIDGE_BIND_FAILED")?;
        let bridge = Self {
            stop: Arc::new(AtomicBool::new(false)),
            direct: false,
            connection: None,
            inbox: Arc::new(Mutex::new(Inbox {
                allow_social,
                ..Inbox::default()
            })),
        };
        let stop = bridge.stop.clone();
        let inbox = bridge.inbox.clone();
        std::thread::Builder::new()
            .name("nai-danmaku".into())
            .spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, _)) => serve(stream, &inbox, &stop),
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(15));
                        }
                        Err(_) => break,
                    }
                }
                stop.store(true, Ordering::Release);
            })
            .map_err(|_| "BRIDGE_BIND_FAILED")?;
        Ok(bridge)
    }

    pub fn running(&self) -> bool {
        !self.stop.load(Ordering::Acquire)
    }

    /// In-memory bridge with queued comments, for bin-level tests only.
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_bridge(pending: Vec<Comment>) -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            inbox: Arc::new(Mutex::new(Inbox {
                pending: pending.into(),
                ..Inbox::default()
            })),
            direct: true,
            connection: None,
        }
    }

    pub fn direct(&self) -> bool {
        self.direct
    }

    /// Per-kind consumer capabilities of the event-stream adapter; `None` when
    /// the bridge is running in HTTP-ingress mode.
    pub fn caps(&self) -> Option<StreamCaps> {
        self.connection.as_ref().map(|_| STREAM_CAPS)
    }

    pub fn stats(&self) -> StreamStats {
        self.inbox
            .lock()
            .map(|inbox| inbox.stats)
            .unwrap_or_default()
    }

    pub fn room(&self) -> RoomState {
        self.inbox
            .lock()
            .map(|inbox| inbox.room.clone())
            .unwrap_or_default()
    }

    pub fn stream_status(&self) -> Option<(bool, u32, Option<u64>, Option<u16>)> {
        let state = self.connection.as_ref()?;
        let connected = state.connected.load(Ordering::Acquire);
        let generation = state.generation.load(Ordering::Acquire);
        let port = match state.port.load(Ordering::Acquire) {
            0 => None,
            port => u16::try_from(port).ok(),
        };
        let latest = self
            .inbox
            .lock()
            .ok()
            .and_then(|inbox| inbox.last_stream_event_ms);
        Some((connected, generation, latest, port))
    }

    pub fn list(&self, now: Instant) -> Result<Vec<Comment>, &'static str> {
        let mut inbox = self.inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox.prune(now);
        Ok(inbox.pending.iter().cloned().collect())
    }

    pub fn recent(&self, now: Instant) -> Result<Vec<InboxRow>, &'static str> {
        let mut inbox = self.inbox.lock().map_err(|_| "STATE_FAILED")?;
        Ok(inbox.recent_rows(now))
    }

    pub fn clear_for_mode_change(&self) -> Result<(), &'static str> {
        let mut inbox = self.inbox.lock().map_err(|_| "STATE_FAILED")?;
        if inbox.show_direct_comments {
            // Preserve stream diagnostics and deduplication across a policy
            // change, but never route old events under the new policy.
            inbox.pending.clear();
            let now = Instant::now();
            for row in &mut inbox.recent {
                row.event.expires = now;
                if matches!(row.disposition, None | Some("candidate" | "queued_review")) {
                    row.disposition = Some("expired");
                }
            }
            return Ok(());
        }
        *inbox = Inbox {
            allow_social: inbox.allow_social,
            show_direct_comments: inbox.show_direct_comments,
            ..Inbox::default()
        };
        Ok(())
    }

    pub fn review_head(&self, now: Instant) -> Result<Option<(u32, usize)>, &'static str> {
        let mut inbox = self.inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox.prune(now);
        Ok(inbox.review_head(now))
    }

    #[cfg(test)]
    pub fn next_for_review(&self, now: Instant) -> Result<Option<u32>, &'static str> {
        Ok(self.review_head(now)?.map(|(id, _)| id))
    }

    pub fn next_gifts(
        &self,
        now: Instant,
        policy: &crate::gift_thanks::Policy,
    ) -> Result<Vec<u32>, &'static str> {
        let mut inbox = self.inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox.prune(now);
        let gifts = inbox.recent.iter().filter_map(|row| {
            let (_, item, _) = row.event.gift()?;
            (row.disposition.is_none() && !row.submitted && row.event.expires > now)
                .then_some((row, item))
        });
        let Some((first, item)) = gifts
            .clone()
            .min_by_key(|(_, item)| !policy.is_priority(item))
        else {
            return Ok(Vec::new());
        };
        if policy.merge_secs == 0 || policy.is_priority(item) {
            return Ok(vec![first.event.id]);
        }
        let until = first.received + Duration::from_secs(u64::from(policy.merge_secs));
        if now < until && until < first.event.expires {
            return Ok(Vec::new());
        }
        Ok(gifts
            .filter(|(row, candidate)| *candidate == item && row.received <= until)
            .take(4)
            .map(|(row, _)| row.event.id)
            .collect())
    }

    pub fn gift_memory_facts(&self, after: u32) -> Result<Vec<(u32, String, u64)>, &'static str> {
        let inbox = self.inbox.lock().map_err(|_| "STATE_FAILED")?;
        let Some((room, _)) = &inbox.social_scope else {
            return Ok(Vec::new());
        };
        Ok(inbox
            .recent
            .iter()
            .filter_map(|row| {
                let event = &row.event;
                if event.id <= after {
                    return None;
                }
                event.gift()?;
                let key = crate::viewer_memory::viewer_key(room, event.uid.as_deref()?);
                Some((event.id, key, event.social_occurred_ms?))
            })
            .collect())
    }

    pub fn next_joins(
        &self,
        now: Instant,
        window: u8,
        remembered: impl Fn(&str) -> bool,
    ) -> Result<Vec<u32>, &'static str> {
        let mut inbox = self.inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox.prune(now);
        let priority = |row: &Recent| {
            row.event
                .previous_activity
                .is_some_and(|activity| activity.gifts > 0)
                || inbox
                    .social_scope
                    .as_ref()
                    .zip(row.event.uid.as_deref())
                    .is_some_and(|((room, _), uid)| {
                        remembered(&crate::viewer_memory::viewer_key(room, uid))
                    })
        };
        let joins = inbox.recent.iter().filter(|row| {
            row.event.join().is_some()
                && row.disposition.is_none()
                && !row.submitted
                && row.event.expires > now
                && row
                    .event
                    .previous_activity
                    .is_none_or(|activity| activity.joins == 0)
                && !inbox.welcome_cooling(row, now)
        });
        let Some(first) = joins.clone().min_by_key(|row| !priority(row)) else {
            return Ok(Vec::new());
        };
        let duration = Duration::from_secs(u64::from(window));
        let until = first.received + duration;
        if now < until && until < first.event.expires {
            return Ok(Vec::new());
        }
        let mut ids = vec![first.event.id];
        if window > 0 && !priority(first) {
            ids.extend(
                joins
                    .filter(|row| {
                        row.event.id != first.event.id
                            && !priority(row)
                            && row.received.saturating_duration_since(first.received) <= duration
                            && first.received.saturating_duration_since(row.received) <= duration
                    })
                    .take(3)
                    .map(|row| row.event.id),
            );
        }
        Ok(ids)
    }

    pub fn next_follows(&self, now: Instant, window: u8) -> Result<Vec<u32>, &'static str> {
        let mut inbox = self.inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox.prune(now);
        let follows = inbox.recent.iter().filter(|row| {
            row.event.follow().is_some()
                && row.disposition.is_none()
                && !row.submitted
                && row.event.expires > now
        });
        let Some(first) = follows.clone().next() else {
            return Ok(Vec::new());
        };
        let duration = Duration::from_secs(u64::from(window));
        let until = first.received + duration;
        if now < until && until < first.event.expires {
            return Ok(Vec::new());
        }
        let mut ids = vec![first.event.id];
        if window > 0 {
            ids.extend(
                follows
                    .filter(|row| {
                        row.event.id != first.event.id
                            && row.received.saturating_duration_since(first.received) <= duration
                            && first.received.saturating_duration_since(row.received) <= duration
                    })
                    .take(3)
                    .map(|row| row.event.id),
            );
        }
        Ok(ids)
    }

    pub fn next_likes(
        &self,
        now: Instant,
        min_count: u32,
        window: u8,
    ) -> Result<Vec<u32>, &'static str> {
        let mut inbox = self.inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox.prune(now);
        let likes: Vec<&Recent> = inbox
            .recent
            .iter()
            .filter(|row| {
                row.event.like().is_some()
                    && row.disposition.is_none()
                    && !row.submitted
                    && row.event.expires > now
            })
            .collect();
        let Some(first) = likes.first() else {
            return Ok(Vec::new());
        };
        let total = likes
            .iter()
            .filter_map(|row| row.event.like())
            .fold(0u32, u32::saturating_add);
        let windowed_out = window == 0
            || now.saturating_duration_since(first.received)
                >= Duration::from_secs(u64::from(window));
        if total < min_count && !windowed_out {
            return Ok(Vec::new());
        }
        Ok(likes.iter().map(|row| row.event.id).collect())
    }

    pub fn received_at(&self, id: u32) -> Option<Instant> {
        self.inbox
            .lock()
            .ok()?
            .recent
            .iter()
            .find(|row| row.event.id == id)
            .map(|row| row.received)
    }

    pub fn smart_admission(&self, words: Option<&[String]>) {
        if !self.direct {
            return;
        }
        if let Ok(mut inbox) = self.inbox.lock() {
            inbox.smart_words = words.map(<[String]>::to_vec);
            if words.is_none() {
                inbox.reviewing = None;
                for row in &mut inbox.recent {
                    row.question_scope = None;
                }
            }
        }
    }

    pub fn reserve_review(&self, id: u32, now: Instant) -> bool {
        let Ok(mut inbox) = self.inbox.lock() else {
            return false;
        };
        if !inbox
            .pending
            .iter()
            .any(|item| item.id == id && item.expires > now)
        {
            return false;
        }
        inbox.reviewing = Some(id);
        true
    }

    pub fn release_review(&self, id: u32) {
        if let Ok(mut inbox) = self.inbox.lock()
            && inbox.reviewing == Some(id)
        {
            inbox.reviewing = None;
        }
    }

    pub fn disposition(&self, id: u32, state: &'static str) {
        if let Ok(mut inbox) = self.inbox.lock()
            && let Some(row) = inbox.recent.iter_mut().find(|row| row.event.id == id)
        {
            row.disposition = Some(state);
        }
    }

    pub fn clear_disposition(&self, id: u32) {
        if let Ok(mut inbox) = self.inbox.lock() {
            let pending = inbox.pending.iter().any(|event| event.id == id);
            if let Some(row) = inbox.recent.iter_mut().find(|row| row.event.id == id) {
                row.disposition = (row.display.is_some() && !pending).then_some("received");
            }
        }
    }

    /// Mark the given events (primary join plus merged members) as greeted so
    /// automatic welcome skips the same UID until the cooldown elapses.
    pub fn note_welcome(&self, ids: &[u32], now: Instant) -> Result<(), &'static str> {
        let mut inbox = self.inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox
            .welcome_cooldown
            .retain(|_, at| now.saturating_duration_since(*at) < WELCOME_COOLDOWN);
        for &id in ids {
            let uid = inbox
                .recent
                .iter()
                .rev()
                .find(|row| row.event.id == id)
                .and_then(|row| row.event.uid.clone());
            if let Some(uid) = uid {
                let key = inbox.welcome_key(&uid);
                inbox.welcome_cooldown.insert(key, now);
            }
        }
        Ok(())
    }

    pub fn take(&self, id: u32, now: Instant) -> Result<Comment, &'static str> {
        let mut inbox = self.inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox.prune(now);
        let index = inbox
            .pending
            .iter()
            .position(|comment| comment.id == id)
            .ok_or("BRIDGE_COMMENT_STALE")?;
        let event = inbox.pending.remove(index).ok_or("BRIDGE_COMMENT_STALE")?;
        if let Some(row) = inbox.recent.iter_mut().find(|row| row.event.id == id) {
            row.submitted = true;
        }
        Ok(event)
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

const PORT_WINDOW: u16 = 11;
const PROBE: Duration = Duration::from_millis(1500);

fn stream_socket(stream: &TcpStream) -> Result<(), ()> {
    use socket2::{SockRef, TcpKeepalive};
    let keepalive = TcpKeepalive::new()
        .with_time(Duration::from_secs(5))
        .with_interval(Duration::from_secs(2));
    SockRef::from(stream)
        .set_tcp_keepalive(&keepalive)
        .map_err(|_| ())?;
    stream
        .set_read_timeout(Some(Duration::from_millis(250)))
        .map_err(|_| ())
}

/// Danmaku event-port file. The layout is danmaku's, so the path is explicit
/// via environment rather than hardcoded: `NAI_DANMAKU_EVENT_PORT_FILE` or
/// `NAI_DANMAKU_ROOT` (its `logs/.event_port`).
fn event_port_file() -> Option<PathBuf> {
    std::env::var_os("NAI_DANMAKU_EVENT_PORT_FILE")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("NAI_DANMAKU_ROOT")
                .map(|root| PathBuf::from(root).join("logs").join(".event_port"))
        })
}

fn event_port(path: Option<&PathBuf>) -> Option<u16> {
    let text = std::fs::read_to_string(path?).ok()?;
    let port = text.trim().parse::<u16>().ok()?;
    (port > 0).then_some(port)
}

/// Appends a timestamped line to the bridge diagnostic log, when configured.
/// Callers record the originating command so an unexpected `start:` line can
/// be attributed to the exact action that opened the bridge.
pub fn log_line(log: Option<&PathBuf>, message: &str) {
    let Some(path) = log else { return };
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_secs())
        .unwrap_or(0);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{stamp} {message}");
    }
}

fn adopt_stream(
    base_port: Option<u16>,
    fixed: Option<SocketAddr>,
    port_file: Option<&PathBuf>,
    inbox: &Mutex<Inbox>,
    stop: &AtomicBool,
) -> Option<(TcpStream, u16, Vec<u8>, bool)> {
    use std::io::ErrorKind;
    let mut candidates: Vec<SocketAddr> = Vec::new();
    if let Some(endpoint) = fixed {
        candidates.push(endpoint);
    } else {
        // Re-read the port file on every (re)connect attempt: danmaku may have
        // shifted ports after a restart while we were disconnected.
        if let Some(port) = event_port(port_file) {
            candidates.push(SocketAddr::from((Ipv4Addr::LOCALHOST, port)));
        }
        if let Some(base) = base_port {
            for off in 0..PORT_WINDOW {
                let endpoint = SocketAddr::from((Ipv4Addr::LOCALHOST, base.saturating_add(off)));
                if !candidates.contains(&endpoint) {
                    candidates.push(endpoint);
                }
            }
        }
    }
    if candidates.is_empty() {
        return None;
    }
    let probe = fixed.is_none();
    for endpoint in candidates {
        if stop.load(Ordering::Acquire) {
            return None;
        }
        let Ok(mut stream) = TcpStream::connect_timeout(&endpoint, Duration::from_millis(250))
        else {
            continue;
        };
        if stream_socket(&stream).is_err() {
            continue;
        }
        let mut block = [0; 2048];
        let mut line = Vec::new();
        let mut discard = false;
        let deadline = Instant::now() + PROBE;
        let mut rejected = false;
        let mut validated = false;
        'probe: while !stop.load(Ordering::Acquire) {
            let count = match stream.read(&mut block) {
                Ok(0) => {
                    rejected = true;
                    break 'probe;
                }
                Ok(count) => count,
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    if !probe || Instant::now() >= deadline {
                        break 'probe;
                    }
                    continue 'probe;
                }
                Err(_) => {
                    rejected = true;
                    break 'probe;
                }
            };
            for &byte in &block[..count] {
                if byte == b'\n' {
                    if !discard {
                        if !consume_stream_line(inbox, &line, !validated) {
                            rejected = true;
                            break 'probe;
                        }
                        validated = true;
                    }
                    line.clear();
                    discard = false;
                } else if line.len() < BODY {
                    line.push(byte);
                } else {
                    discard = true;
                }
            }
            if validated {
                break 'probe;
            }
        }
        if !rejected {
            return Some((stream, endpoint.port(), line, discard));
        }
    }
    None
}

fn run_subscription(
    base_port: Option<u16>,
    fixed: Option<SocketAddr>,
    port_file: Option<PathBuf>,
    log: Option<PathBuf>,
    state: &DirectConnection,
    inbox: &Mutex<Inbox>,
    stop: &AtomicBool,
) {
    let mut delay = 1;
    while !stop.load(Ordering::Acquire) {
        if let Some((mut stream, port, line, discard)) =
            adopt_stream(base_port, fixed, port_file.as_ref(), inbox, stop)
        {
            state.port.store(u32::from(port), Ordering::Release);
            state.connected.store(true, Ordering::Release);
            log_line(log.as_ref(), &format!("connected port {port}"));
            if let Ok(mut inbox) = inbox.lock() {
                inbox.stats.connects = inbox.stats.connects.saturating_add(1);
            }
            read_event_stream(&mut stream, inbox, stop, line, discard);
            let stats = inbox.lock().map(|inbox| inbox.stats);
            if let Ok(mut inbox) = inbox.lock() {
                inbox.pending.clear();
                inbox.seen.clear();
                for row in &mut inbox.recent {
                    if !row.submitted
                        && matches!(row.disposition, None | Some("candidate" | "queued_review"))
                        && row.event.expires > Instant::now()
                    {
                        row.disposition = Some("received");
                    }
                }
            }
            if let Ok(stats) = stats {
                log_line(
                    log.as_ref(),
                    &format!(
                        "disconnected port {port}: lines={} parsed={} parse_errors={} duplicate_ids={} stale_generation={} raw_gifts={} settled_gifts={} dropped={}",
                        stats.lines,
                        stats.parsed,
                        stats.parse_errors,
                        stats.duplicate_ids,
                        stats.stale_generation,
                        stats.raw_gifts,
                        stats.settled_gifts,
                        stats.dropped
                    ),
                );
            }
            state.generation.fetch_add(1, Ordering::AcqRel);
            state.connected.store(false, Ordering::Release);
            state.port.store(0, Ordering::Release);
            delay = 1;
        }
        for _ in 0..delay * 10 {
            if stop.load(Ordering::Acquire) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        delay = (delay + 1).min(5);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Placement {
    /// The routing layer already recorded a row for this event (chat/queue/social).
    Open,
    /// Add an informational list row; no pending/thanks entry.
    DisplayOnly,
    ChatFull,
    ChatRepeat,
    ChatGrouped,
    /// Non-user events (LiveStatus) only update room state.
    Hidden,
}

fn receive_stream_event(inbox: &mut Inbox, event: adapter::Envelope, now: Instant) {
    inbox.stats.lines = inbox.stats.lines.saturating_add(1);
    inbox.prune(now);
    if event.check().is_err() {
        inbox.stats.parse_errors = inbox.stats.parse_errors.saturating_add(1);
        return;
    }
    inbox.stats.parsed = inbox.stats.parsed.saturating_add(1);
    if inbox.seen_id(&event.id, now) {
        inbox.stats.duplicate_ids = inbox.stats.duplicate_ids.saturating_add(1);
        return;
    }
    if let Some((room, generation)) = event.room_scope() {
        match inbox.stream_scope.clone() {
            Some((current_room, current_generation)) if current_room == room => {
                if generation < current_generation {
                    inbox.stats.stale_generation = inbox.stats.stale_generation.saturating_add(1);
                    return;
                }
                if generation > current_generation {
                    inbox.adopt_stream_scope(room.to_owned(), generation);
                }
            }
            _ => inbox.adopt_stream_scope(room.to_owned(), generation),
        }
    }
    let received = crate::viewer_memory::wall_time_ms();
    inbox.last_stream_event_ms = received;
    let now_ms = received.unwrap_or(0);
    let stamp = event.ts_ms(now_ms);
    let display = StreamDisplay {
        platform: event.platform.chars().take(64).collect(),
        kind: event.kind.chars().take(64).collect(),
        body: event.display(),
        nick: event.nick().map(|nick| nick.chars().take(64).collect()),
        uid: event.uid().map(|uid| uid.chars().take(128).collect()),
    };
    let placement = route_stream_event(inbox, &event, now, now_ms);
    if !inbox.show_direct_comments {
        return;
    }
    finish_display(inbox, stamp, display, now, placement);
}

fn route_stream_event(
    inbox: &mut Inbox,
    event: &adapter::Envelope,
    now: Instant,
    now_ms: u64,
) -> Placement {
    match event.kind.as_str() {
        "Chat" => {
            if !event.is_douyin() {
                inbox.stats.filtered = inbox.stats.filtered.saturating_add(1);
                return Placement::DisplayOnly;
            }
            let Some(content) = event.chat_content() else {
                inbox.stats.filtered = inbox.stats.filtered.saturating_add(1);
                return Placement::DisplayOnly;
            };
            let reason = inbox.enqueue_chat(
                Payload {
                    platform: "抖音".into(),
                    content,
                    nick: event.nick().unwrap_or_default(),
                    uid: event.uid(),
                    kind: "chat".into(),
                    room: None,
                    generation: None,
                },
                now,
                event.room_scope(),
            );
            match reason {
                "queued" => Placement::Open,
                "grouped" => {
                    inbox.stats.grouped_chat = inbox.stats.grouped_chat.saturating_add(1);
                    Placement::ChatGrouped
                }
                "full" => {
                    inbox.stats.dropped = inbox.stats.dropped.saturating_add(1);
                    inbox.stats.dropped_chat = inbox.stats.dropped_chat.saturating_add(1);
                    Placement::ChatFull
                }
                "duplicate" => {
                    inbox.stats.repeated_chat = inbox.stats.repeated_chat.saturating_add(1);
                    Placement::ChatRepeat
                }
                _ => Placement::DisplayOnly,
            }
        }
        "Gift" => route_gift(inbox, event, now, now_ms),
        "EnterRoom" => route_viewer(inbox, SocialKind::Join, "join", event, now),
        "Follow" => route_viewer(inbox, SocialKind::Follow, "follow", event, now),
        "Like" => route_like(inbox, event, now),
        "LiveStatus" => {
            let status = event.live_status();
            inbox.room.update(status.live, status.name);
            inbox.stats.live_updates = inbox.stats.live_updates.saturating_add(1);
            Placement::Hidden
        }
        _ => Placement::DisplayOnly,
    }
}

/// Only `settled=true` gifts reach the thanks queue; raw combo updates are
/// display-only by contract. NAI never re-implements combo merging.
fn route_gift(
    inbox: &mut Inbox,
    event: &adapter::Envelope,
    now: Instant,
    now_ms: u64,
) -> Placement {
    let Some(gift) = event.gift() else {
        inbox.stats.filtered = inbox.stats.filtered.saturating_add(1);
        return Placement::DisplayOnly;
    };
    if !event.settled() {
        inbox.stats.raw_gifts = inbox.stats.raw_gifts.saturating_add(1);
        return Placement::DisplayOnly;
    }
    inbox.stats.settled_gifts = inbox.stats.settled_gifts.saturating_add(1);
    if !event.is_douyin() || !inbox.show_direct_comments {
        return Placement::DisplayOnly;
    }
    let Some((room, generation)) = event.room_scope() else {
        inbox.stats.filtered = inbox.stats.filtered.saturating_add(1);
        return Placement::DisplayOnly;
    };
    let Some(nick) = event.nick() else {
        return Placement::DisplayOnly;
    };
    let reason = inbox.enqueue_social(
        SocialPayload {
            version: 1,
            source: "danmaku".into(),
            platform: "抖音".into(),
            room: room.to_owned(),
            generation,
            event_id: event.id.clone(),
            occurred_at_ms: event.ts_ms(now_ms),
            nick,
            uid: event.uid(),
            kind: "gift".into(),
            gift_item: Some(gift.item),
            gift_num: Some(gift.count),
            gift_value: gift.value,
            gift_group: gift.group,
            settled: Some(true),
        },
        now,
        now_ms,
    );
    match reason {
        "queued" => Placement::Open,
        "full" => {
            inbox.stats.dropped = inbox.stats.dropped.saturating_add(1);
            inbox.stats.dropped_social = inbox.stats.dropped_social.saturating_add(1);
            Placement::DisplayOnly
        }
        _ => Placement::DisplayOnly,
    }
}

fn route_viewer(
    inbox: &mut Inbox,
    social: SocialKind,
    label: &str,
    event: &adapter::Envelope,
    now: Instant,
) -> Placement {
    if !event.is_douyin() || !inbox.show_direct_comments {
        inbox.stats.filtered = inbox.stats.filtered.saturating_add(1);
        return Placement::DisplayOnly;
    }
    let Some(nick) = event.nick() else {
        return Placement::DisplayOnly;
    };
    let key = viewer_key(label, event, inbox.stream_scope.as_ref());
    if inbox.viewer_known(&key) {
        inbox.stats.viewer_duplicate = inbox.stats.viewer_duplicate.saturating_add(1);
        return Placement::DisplayOnly;
    }
    match inbox.enqueue_stream_social(social, Some(nick), event.uid(), now) {
        SocialEnqueue::New => {
            inbox.mark_viewer(key, now);
            Placement::Open
        }
        SocialEnqueue::Merged => Placement::DisplayOnly,
        SocialEnqueue::Rejected => {
            inbox.stats.dropped = inbox.stats.dropped.saturating_add(1);
            inbox.stats.dropped_social = inbox.stats.dropped_social.saturating_add(1);
            Placement::DisplayOnly
        }
    }
}

/// Likes aggregate into one pending row per window; each raw event still gets
/// its own display row so the list matches what viewers see.
fn route_like(inbox: &mut Inbox, event: &adapter::Envelope, now: Instant) -> Placement {
    if !event.is_douyin() || !inbox.show_direct_comments {
        inbox.stats.filtered = inbox.stats.filtered.saturating_add(1);
        return Placement::DisplayOnly;
    }
    match inbox.enqueue_stream_social(
        SocialKind::Like {
            count: event.like_count(),
        },
        event.nick(),
        event.uid(),
        now,
    ) {
        SocialEnqueue::New => Placement::Open,
        SocialEnqueue::Merged => Placement::DisplayOnly,
        SocialEnqueue::Rejected => {
            inbox.stats.dropped = inbox.stats.dropped.saturating_add(1);
            inbox.stats.dropped_social = inbox.stats.dropped_social.saturating_add(1);
            Placement::DisplayOnly
        }
    }
}

fn viewer_key(label: &str, event: &adapter::Envelope, scope: Option<&(String, u32)>) -> String {
    let actor = event
        .uid()
        .unwrap_or_else(|| format!("nick:{}", event.nick().unwrap_or_default()));
    let scope = scope
        .map(|(room, generation)| format!("{room}/{generation}"))
        .unwrap_or_default();
    format!("{label}|{scope}|{actor}")
}

fn finish_display(
    inbox: &mut Inbox,
    stamp: u64,
    display: StreamDisplay,
    now: Instant,
    placement: Placement,
) {
    match placement {
        Placement::Hidden => return,
        Placement::DisplayOnly
        | Placement::ChatFull
        | Placement::ChatRepeat
        | Placement::ChatGrouped => {
            let Ok(id) =
                NEXT_ID.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            else {
                return;
            };
            let event = Comment {
                id,
                content: String::new(),
                nick: String::new(),
                social: None,
                previous_activity: None,
                uid: None,
                scoped: false,
                social_occurred_ms: None,
                expires: now,
            };
            inbox.record(&event, now);
        }
        Placement::Open => {}
    }
    if let Some(row) = inbox.recent.back_mut() {
        row.received_at_ms = Some(stamp);
        row.display = Some(display);
        match placement {
            Placement::ChatFull => row.disposition = Some("chat_full"),
            Placement::ChatGrouped => row.disposition = Some("chat_grouped"),
            Placement::ChatRepeat => row.disposition = Some("chat_repeat"),
            Placement::DisplayOnly => row.disposition = Some("received"),
            Placement::Open | Placement::Hidden => {}
        }
    }
}

// Only the first envelope identifies the endpoint. A later bad line is
// isolated regardless of how TCP splits the same sequence of bytes.
fn consume_stream_line(inbox: &Mutex<Inbox>, line: &[u8], first: bool) -> bool {
    let event = adapter::Envelope::parse(line).ok();
    if first && event.as_ref().is_none_or(|event| event.check().is_err()) {
        return false;
    }
    if let Ok(mut inbox) = inbox.lock() {
        match event {
            Some(event) => receive_stream_event(&mut inbox, event, Instant::now()),
            None => inbox.stats.parse_errors = inbox.stats.parse_errors.saturating_add(1),
        }
    }
    true
}

fn read_event_stream(
    stream: &mut TcpStream,
    inbox: &Mutex<Inbox>,
    stop: &AtomicBool,
    mut line: Vec<u8>,
    mut discard: bool,
) {
    use std::io::ErrorKind;
    let mut block = [0; 2048];
    while !stop.load(Ordering::Acquire) {
        let count = match stream.read(&mut block) {
            Ok(0) => return,
            Ok(count) => count,
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                continue;
            }
            Err(_) => return,
        };
        for &byte in &block[..count] {
            if byte == b'\n' {
                if !discard && !stop.load(Ordering::Acquire) {
                    consume_stream_line(inbox, &line, false);
                }
                line.clear();
                discard = false;
            } else if line.len() < BODY {
                line.push(byte);
            } else {
                discard = true;
            }
        }
    }
}

/// Serializes tests that bind ephemeral loopback listeners and start bridge
/// stream threads: `PORT_WINDOW` probes can otherwise connect to another
/// test's listener and consume its `accept()`, producing a cross-test flake.
#[cfg(test)]
static SOCKET_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
fn socket_test_guard() -> std::sync::MutexGuard<'static, ()> {
    SOCKET_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
#[test]
fn subscription_accepts_fragmented_douyin_comments_only() {
    let _socket_guard = socket_test_guard();
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let bridge = Bridge::connect_subscription(server.local_addr().unwrap(), true).unwrap();
    let (mut sender, _) = server.accept().unwrap();
    assert!(bridge.direct());
    writeln!(
        sender,
        "{}",
        serde_json::json!({"v":1,"id":"enter-1","platform":"抖音","kind":"EnterRoom",
        "room":{"id":"12345","generation":1},"actor":{"nick":"visitor","uid":"u-1"},"data":{}})
    )
    .unwrap();
    writeln!(
        sender,
        "{}",
        serde_json::json!({"v":1,"id":"chat-kuaishou","platform":"快手","kind":"Chat",
        "actor":{"nick":"visitor"},"data":{"content":"other"}})
    )
    .unwrap();
    let line =
        serde_json::json!({"v":1,"id":"chat-1","ts":1760000000.5,"platform":"抖音","kind":"Chat",
        "room":{"id":"12345","generation":1},"actor":{"nick":"viewer","uid":"uid-1"},
        "data":{"content":"hello"}})
        .to_string();
    sender.write_all(line.as_bytes()).unwrap();
    let pending = |bridge: &Bridge| {
        bridge
            .list(Instant::now())
            .unwrap()
            .into_iter()
            .filter(|comment| comment.social.is_none())
            .collect::<Vec<_>>()
    };
    assert!(pending(&bridge).is_empty());
    sender.write_all(b"\n").unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let comments = pending(&bridge);
        if !comments.is_empty() {
            assert_eq!(comments.len(), 1);
            assert_eq!(comments[0].content, "hello");
            let rows = bridge.recent(Instant::now()).unwrap();
            assert_eq!(rows.len(), 3);
            assert_eq!(rows[0].state, "received");
            assert_eq!(rows[0].display.as_ref().unwrap().kind, "EnterRoom");
            assert_eq!(rows[1].state, "received");
            assert_eq!(rows[1].display.as_ref().unwrap().platform, "快手");
            assert_eq!(rows[2].event.id, comments[0].id);
            assert_eq!(rows[2].state, "pending");
            let id = comments[0].id;
            assert_eq!(bridge.next_for_review(Instant::now()).unwrap(), Some(id));
            bridge.disposition(id, "needs_clarification");
            assert_eq!(bridge.next_for_review(Instant::now()).unwrap(), None);
            assert_eq!(
                bridge.recent(Instant::now()).unwrap()[2].state,
                "needs_clarification"
            );
            let parsed = bridge.stats().parsed;
            bridge.clear_for_mode_change().unwrap();
            let rows = bridge.recent(Instant::now()).unwrap();
            assert_eq!(rows.len(), 3);
            assert_eq!(rows[2].state, "needs_clarification");
            assert!(rows[2].expired);
            assert_eq!(bridge.stats().parsed, parsed);
            assert!(bridge.list(Instant::now()).unwrap().is_empty());
            assert_eq!(bridge.next_for_review(Instant::now()).unwrap(), None);
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
#[test]
fn subscription_maps_all_kinds_and_thanks_only_settled_gifts() {
    let _socket_guard = socket_test_guard();
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let bridge = Bridge::connect_subscription(server.local_addr().unwrap(), true).unwrap();
    let (mut sender, _) = server.accept().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        bridge.stream_status().map(|(connected, _, _, _)| connected),
        Some(true),
        "空闲无弹幕不得判为断线"
    );
    let room = serde_json::json!({"id":"12345","generation":1});
    for line in [
        serde_json::json!({"v":1,"id":"enter-1","platform":"抖音","kind":"EnterRoom","room":room,
            "actor":{"nick":"访客甲","uid":"u-1"},"data":{}}),
        serde_json::json!({"v":1,"id":"like-1","platform":"抖音","kind":"Like","room":room,
            "actor":{"nick":"访客甲","uid":"u-1"},"data":{"count":3}}),
        serde_json::json!({"v":1,"id":"gift-raw-1","platform":"抖音","kind":"Gift","room":room,
            "actor":{"nick":"粉丝乙","uid":"u-2"},
            "data":{"item":"墨镜","count":2,"diamond":100,"group":"g1"},"settled":false}),
        serde_json::json!({"v":1,"id":"gift-settled-1","platform":"抖音","kind":"Gift","room":room,
            "actor":{"nick":"粉丝乙","uid":"u-2"},
            "data":{"item":"墨镜","count":2,"value":200,"value_unit":"diamond","group":"g1"},
            "settled":true}),
        serde_json::json!({"v":1,"id":"mystery-1","platform":"抖音","kind":"FansClub",
            "actor":{"nick":"粉丝乙"},"data":{"level":4}}),
        serde_json::json!({"v":1,"id":"live-1","platform":"抖音","kind":"LiveStatus","room":room,
            "data":{"live":true,"name":"测试直播间"}}),
    ] {
        writeln!(sender, "{line}").unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let rows = bridge.recent(Instant::now()).unwrap();
        // The last two envelopes update counters without adding display rows.
        if rows.len() >= 4 && bridge.room().live == Some(true) {
            let enter = rows[0].display.clone().unwrap();
            assert_eq!(enter.kind, "EnterRoom");
            assert_eq!(enter.body, "进入直播间");
            assert_eq!(enter.nick.as_deref(), Some("访客甲"));
            assert_eq!(enter.uid.as_deref(), Some("u-1"));
            assert_eq!(rows[0].state, "received");
            let like = rows[1].display.clone().unwrap();
            assert_eq!(like.kind, "Like");
            assert_eq!(like.body, "点赞 × 3");
            let raw = rows[2].display.clone().unwrap();
            assert_eq!(raw.kind, "Gift");
            assert_eq!(raw.body, "送出 墨镜 × 2");
            assert_eq!(rows[2].state, "received");
            let settled = rows[3].display.clone().unwrap();
            assert_eq!(settled.kind, "Gift");
            assert_eq!(settled.body, "送出 墨镜 × 2（200 钻）");
            assert_eq!(settled.nick.as_deref(), Some("粉丝乙"));
            // Subscription settled gifts are first-class remember_gifters facts.
            let facts = bridge.gift_memory_facts(0).unwrap();
            assert_eq!(facts.len(), 1);
            assert_eq!(facts[0].1, crate::viewer_memory::viewer_key("12345", "u-2"));
            assert!(facts[0].2 > 0);
            let pending = bridge.list(Instant::now()).unwrap();
            assert_eq!(pending.iter().filter(|row| row.gift().is_some()).count(), 1);
            let gift = pending.iter().find(|row| row.gift().is_some()).unwrap();
            assert_eq!(gift.gift().unwrap().1, "墨镜");
            assert_eq!(gift.gift().unwrap().2, 2);
            assert_eq!(gift.uid.as_deref(), Some("u-2"));
            assert!(pending.iter().any(|row| row.join() == Some("访客甲")));
            assert_eq!(pending.iter().filter_map(|row| row.like()).sum::<u32>(), 3);
            let stats = bridge.stats();
            assert_eq!(stats.raw_gifts, 1);
            assert_eq!(stats.settled_gifts, 1);
            assert_eq!(stats.parse_errors, 1, "unknown kind is dropped and counted");
            assert_eq!(stats.live_updates, 1);
            assert_eq!(bridge.room().live, Some(true));
            assert_eq!(bridge.room().name.as_deref(), Some("测试直播间"));
            assert!(
                bridge
                    .caps()
                    .is_some_and(|caps| caps.gift && !caps.gift_raw)
            );
            assert!(
                bridge
                    .stream_status()
                    .and_then(|(_, _, latest, _)| latest)
                    .is_some()
            );
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
#[test]
fn subscription_reconnect_revokes_stale_candidates() {
    let _socket_guard = socket_test_guard();
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let bridge = Bridge::connect_subscription(server.local_addr().unwrap(), true).unwrap();
    let (mut first, _) = server.accept().unwrap();
    writeln!(
        first,
        "{}",
        serde_json::json!({"v":1,"id":"chat-old","platform":"抖音","kind":"Chat",
        "actor":{"nick":"viewer"},"data":{"content":"旧连接评论"}})
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let stale_id = loop {
        if let Some(id) = bridge.next_for_review(Instant::now()).unwrap() {
            break id;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    };
    drop(first);
    let (mut second, _) = server.accept().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let (connected, generation, _, _) = bridge.stream_status().unwrap();
        if connected && generation >= 1 {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(bridge.next_for_review(Instant::now()).unwrap(), None);
    let rows = bridge.recent(Instant::now()).unwrap();
    let stale = rows.iter().find(|row| row.event.id == stale_id).unwrap();
    assert_eq!(stale.state, "received");
    writeln!(
        second,
        "{}",
        serde_json::json!({"v":1,"id":"chat-new","platform":"抖音","kind":"Chat",
        "actor":{"nick":"viewer"},"data":{"content":"新连接评论"}})
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(id) = bridge.next_for_review(Instant::now()).unwrap() {
            assert_ne!(id, stale_id);
            break;
        }
        assert!(
            Instant::now() < deadline,
            "new stream comment never reached review: status={:?} stats={:?} recent={:?}",
            bridge.stream_status(),
            bridge.stats(),
            bridge.recent(Instant::now()).map(|rows| {
                rows.iter()
                    .map(|row| (row.event.id, row.state))
                    .collect::<Vec<_>>()
            })
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
#[test]
fn scan_subscription_rejects_impostor_and_adopts_shifted_port() {
    let _socket_guard = socket_test_guard();
    let impostor = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let base = impostor.local_addr().unwrap().port();
    let mut offset = 1;
    let shifted = loop {
        assert!(offset < PORT_WINDOW, "无可用顺延端口");
        match TcpListener::bind((Ipv4Addr::LOCALHOST, base.saturating_add(offset))) {
            Ok(listener) => break listener,
            Err(_) => offset += 1,
        }
    };
    let shifted_port = base.saturating_add(offset);
    impostor.set_nonblocking(true).unwrap();
    let impostor_stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let impostor_thread_stop = impostor_stop.clone();
    let impostor_thread = std::thread::spawn(move || {
        use std::io::ErrorKind;
        use std::sync::atomic::Ordering;
        while !impostor_thread_stop.load(Ordering::Acquire) {
            match impostor.accept() {
                Ok((mut conn, _)) => {
                    let _ = conn.write_all(b"{\"note\":\"not-danmaku\"}\n");
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => return,
            }
        }
    });
    let bridge = Bridge::scan_subscription(base, true, None).unwrap();
    let (mut sender, _) = shifted.accept().unwrap();
    writeln!(
        sender,
        "{}",
        serde_json::json!({"v":1,"id":"chat-shifted","platform":"抖音","kind":"Chat",
        "actor":{"nick":"viewer"},"data":{"content":"顺延端口评论"}})
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let comments = bridge.list(Instant::now()).unwrap();
        if !comments.is_empty() {
            assert_eq!(comments.len(), 1);
            assert_eq!(comments[0].content, "顺延端口评论");
            let (_, _, _, port) = bridge.stream_status().unwrap();
            assert_eq!(port, Some(shifted_port));
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    impostor_stop.store(true, std::sync::atomic::Ordering::Release);
    impostor_thread.join().unwrap();
}

#[cfg(test)]
#[test]
fn port_file_discovery_reconnects_to_new_port() {
    let _socket_guard = socket_test_guard();
    use std::io::ErrorKind;
    let dir = tempfile::tempdir().unwrap();
    let port_file = dir.path().join("logs").join(".event_port");
    std::fs::create_dir_all(port_file.parent().unwrap()).unwrap();
    let first = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let first_port = first.local_addr().unwrap().port();
    std::fs::write(&port_file, first_port.to_string()).unwrap();
    let bridge = Bridge::scan_port_file(port_file.clone(), true).unwrap();
    let (mut sender, _) = first.accept().unwrap();
    writeln!(
        sender,
        "{}",
        serde_json::json!({"v":1,"id":"chat-port-1","platform":"抖音","kind":"Chat",
        "actor":{"nick":"viewer"},"data":{"content":"first-port"}})
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let comments = bridge.list(Instant::now()).unwrap();
        if comments
            .iter()
            .any(|comment| comment.content == "first-port")
        {
            assert_eq!(bridge.stream_status().unwrap().3, Some(first_port));
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(sender);
    drop(first);
    let second = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    second.set_nonblocking(true).unwrap();
    let second_port = second.local_addr().unwrap().port();
    assert_ne!(second_port, first_port);
    std::fs::write(&port_file, second_port.to_string()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut sender = loop {
        match second.accept() {
            Ok((sender, _)) => break sender,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => panic!("accept failed"),
        }
    };
    writeln!(
        sender,
        "{}",
        serde_json::json!({"v":1,"id":"chat-port-2","platform":"抖音","kind":"Chat",
        "actor":{"nick":"viewer"},"data":{"content":"second-port"}})
    )
    .unwrap();
    loop {
        let comments = bridge.list(Instant::now()).unwrap();
        if comments
            .iter()
            .any(|comment| comment.content == "second-port")
        {
            assert_eq!(bridge.stream_status().unwrap().3, Some(second_port));
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
#[test]
fn stop_does_not_reopen_subscription_bridge() {
    let _socket_guard = socket_test_guard();
    let dir = tempfile::tempdir().unwrap();
    let port_file = dir.path().join(".event_port");
    let log_path = dir.path().join("danmaku-bridge.log");
    let first = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    std::fs::write(&port_file, first.local_addr().unwrap().port().to_string()).unwrap();
    log_line(Some(&log_path), "command: test_start");
    let bridge = Bridge::connect_subscription_at(
        None,
        None,
        Some(port_file.clone()),
        true,
        Some(log_path.clone()),
    )
    .unwrap();
    let (mut sender, _) = first.accept().unwrap();
    writeln!(
        sender,
        "{}",
        serde_json::json!({"v":1,"id":"chat-stop-probe","platform":"抖音","kind":"Chat",
        "actor":{"nick":"viewer"},"data":{"content":"首条"}})
    )
    .unwrap();
    drop(sender);
    drop(first);
    let read_log = || std::fs::read_to_string(&log_path).unwrap_or_default();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !read_log().contains("disconnected port") {
        assert!(
            Instant::now() < deadline,
            "bridge never disconnected: {}",
            read_log()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    // A live port file still pointing at an accepting listener must not revive
    // the subscription once the bridge is stopped/dropped.
    let later = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    later.set_nonblocking(true).unwrap();
    std::fs::write(&port_file, later.local_addr().unwrap().port().to_string()).unwrap();
    drop(bridge);
    std::thread::sleep(Duration::from_millis(1200));
    assert!(
        matches!(later.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock),
        "stopped bridge must not reconnect to the port file"
    );
    let log = read_log();
    assert_eq!(
        log.matches("command: test_start").count(),
        1,
        "unexpected restart: {log}"
    );
    assert_eq!(
        log.lines()
            .filter(|line| line.contains(" connected port "))
            .count(),
        1,
        "unexpected reconnect: {log}"
    );
}

#[cfg(test)]
#[test]
fn bad_json_line_is_skipped_without_breaking_the_stream() {
    let _socket_guard = socket_test_guard();
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let bridge = Bridge::connect_subscription(server.local_addr().unwrap(), true).unwrap();
    let (mut sender, _) = server.accept().unwrap();
    let mut batch = Vec::new();
    writeln!(
        batch,
        "{}",
        serde_json::json!({"v":1,"id":"chat-before-bad","platform":"抖音","kind":"Chat",
        "actor":{"nick":"viewer"},"data":{"content":"before-bad-line"}})
    )
    .unwrap();
    batch.write_all(b"{\"not\":\"an envelope\"}\n").unwrap();
    writeln!(
        batch,
        "{}",
        serde_json::json!({"v":1,"id":"chat-after-bad","platform":"抖音","kind":"Chat",
        "actor":{"nick":"viewer"},"data":{"content":"after-bad-line"}})
    )
    .unwrap();
    sender.write_all(&batch).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let comments = bridge.list(Instant::now()).unwrap();
        if comments
            .iter()
            .any(|comment| comment.content == "after-bad-line")
        {
            assert!(
                comments
                    .iter()
                    .any(|comment| comment.content == "before-bad-line")
            );
            assert!(bridge.stats().parse_errors >= 1);
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn body_offset(bytes: &[u8]) -> Result<Option<(usize, usize)>, ()> {
    let mut headers = [httparse::EMPTY_HEADER; 24];
    let mut request = httparse::Request::new(&mut headers);
    let httparse::Status::Complete(offset) = request.parse(bytes).map_err(|_| ())? else {
        return Ok(None);
    };
    if offset > HEADER || request.method != Some("POST") || request.path != Some("/api/danmaku") {
        return Err(());
    }
    let mut json = false;
    let mut length = None;
    for header in request.headers {
        if header.name.eq_ignore_ascii_case("Origin")
            || header.name.eq_ignore_ascii_case("Transfer-Encoding")
        {
            return Err(());
        }
        if header.name.eq_ignore_ascii_case("Content-Length") {
            if length.is_some() {
                return Err(());
            }
            length = Some(
                std::str::from_utf8(header.value)
                    .map_err(|_| ())?
                    .parse::<usize>()
                    .map_err(|_| ())?,
            );
        }
        if header.name.eq_ignore_ascii_case("Content-Type") {
            json = std::str::from_utf8(header.value)
                .ok()
                .and_then(|v| v.split(';').next())
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json"));
        }
    }
    let length = length
        .filter(|n| json && (1..=BODY).contains(n))
        .ok_or(())?;
    Ok(Some((offset, length)))
}

fn read_payload(stream: &mut TcpStream, stop: &AtomicBool) -> Result<Incoming, ()> {
    let deadline = Instant::now() + Duration::from_millis(750);
    let mut bytes = Vec::new();
    let mut block = [0; 2048];
    let mut body = None;
    loop {
        if stop.load(Ordering::Acquire) {
            return Err(());
        }
        let left = deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or(())?;
        stream.set_read_timeout(Some(left)).map_err(|_| ())?;
        let n = stream.read(&mut block).map_err(|_| ())?;
        if n == 0 || bytes.len() + n > HEADER + BODY {
            return Err(());
        }
        bytes.extend_from_slice(&block[..n]);
        if body.is_none() {
            body = body_offset(&bytes)?;
            if body.is_none() && bytes.len() > HEADER {
                return Err(());
            }
        }
        if let Some((offset, length)) = body
            && bytes.len() >= offset + length
        {
            return serde_json::from_slice(&bytes[offset..offset + length]).map_err(|_| ());
        }
    }
}

fn serve(mut stream: TcpStream, inbox: &Mutex<Inbox>, stop: &AtomicBool) {
    let (status, reason) = match read_payload(&mut stream, stop) {
        Ok(payload) if !stop.load(Ordering::Acquire) => {
            let reason = inbox.lock().map_or("idle", |mut inbox| {
                let now = Instant::now();
                match payload {
                    Incoming::Comment(payload) => inbox.enqueue(payload, now),
                    Incoming::Social(payload) => {
                        let Ok(unix) = SystemTime::now().duration_since(UNIX_EPOCH) else {
                            return "idle";
                        };
                        inbox.enqueue_social(payload, now, unix.as_millis() as u64)
                    }
                }
            });
            ("200 OK", reason)
        }
        _ => ("400 Bad Request", "invalid"),
    };
    let body = serde_json::json!({"ok": status == "200 OK", "queued": reason == "queued", "reason": reason}).to_string();
    let _ = stream.set_write_timeout(Some(Duration::from_millis(100)));
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_priority_ages_without_renewing_expiry() {
        let now = Instant::now();
        let mut inbox = Inbox {
            allow_social: true,
            ..Inbox::default()
        };
        for (offset, content) in [(0, "你好"), (1, "可以吗？"), (2, "why?")] {
            let payload = Payload {
                platform: "抖音".into(),
                content: content.into(),
                nick: String::new(),
                kind: String::new(),
                uid: None,
                room: None,
                generation: None,
            };
            assert_eq!(
                inbox.enqueue(payload, now + Duration::from_secs(offset)),
                "queued"
            );
        }
        let first = inbox.recent[0].event.id;
        let second = inbox.recent[1].event.id;
        assert_eq!(
            inbox.review_head(now + Duration::from_secs(9)),
            Some((second, 3))
        );
        assert_eq!(
            inbox.review_head(now + Duration::from_secs(10)),
            Some((first, 3))
        );
        inbox.recent[1].disposition = Some("queued_review");
        inbox.recent[2].submitted = true;
        assert_eq!(
            inbox.review_head(now + Duration::from_secs(10)),
            Some((first, 1))
        );
        assert_eq!(inbox.review_head(now + TTL), None);
        let rows = inbox.recent_rows(now + TTL + Duration::from_secs(2));
        assert_eq!(rows[0].state, "expired");
        assert_eq!(rows[1].state, "review_expired");
        assert_eq!(rows[2].state, "submitted");
    }

    #[test]
    fn recent_rows_keep_expired_comments_without_renewing_review_deadline() {
        let now = Instant::now();
        let mut inbox = Inbox {
            allow_social: true,
            ..Inbox::default()
        };
        let payload = |content: &str| Payload {
            platform: "抖音".into(),
            content: content.into(),
            nick: String::new(),
            kind: String::new(),
            uid: None,
            room: None,
            generation: None,
        };
        assert_eq!(inbox.enqueue(payload("一"), now), "queued");
        assert_eq!(inbox.recent_rows(now)[0].state, "pending");
        let rows = inbox.recent_rows(now + TTL);
        assert_eq!(rows[0].state, "expired");
        assert!(inbox.pending.is_empty());
        assert_eq!(inbox.enqueue(payload("二"), now + TTL), "queued");
        inbox.recent[1].disposition = Some("needs_clarification");
        assert!(!inbox.recent_rows(now + TTL)[1].expired);
        let expired = inbox.recent_rows(now + TTL + TTL);
        assert_eq!(expired.last().unwrap().state, "needs_clarification");
        assert!(expired.last().unwrap().expired);
        assert!(inbox.pending.is_empty());
        let now = now + TTL + TTL;
        for index in 0..(RECENT_LIMIT + 3) {
            assert_eq!(
                inbox.enqueue(
                    payload(&format!("event-{index}")),
                    now + TTL * (1 + index as u32)
                ),
                "queued"
            );
            assert!(inbox.recent.len() <= RECENT_LIMIT);
        }
        assert!(
            inbox
                .recent_rows(now + TTL * (RECENT_LIMIT as u32 + 3) + RECENT_TTL)
                .is_empty()
        );
    }

    #[test]
    fn only_explicit_ipv4_loopback_addresses_are_accepted() {
        assert_eq!(
            Address::parse(" http://127.0.0.1:18876/ ").unwrap().url(),
            "http://127.0.0.1:18876"
        );
        for input in [
            "http://0.0.0.0:8796",
            "https://127.0.0.1:8796",
            "http://127.0.0.1:0",
            "http://127.0.0.1:70000",
            "http://127.0.0.1:8796/api/danmaku",
            "http://localhost:8796",
            "http://127.0.0.1:+8796",
        ] {
            assert!(Address::parse(input).is_err(), "{input}");
        }
    }

    #[test]
    fn viewer_memory_expires_and_keeps_unscoped_comments_separate() {
        let now = Instant::now();
        let payload = |content: &str, uid: Option<&str>, scope: bool| Payload {
            platform: "抖音".into(),
            content: content.into(),
            nick: "同名".into(),
            kind: "comment".into(),
            uid: uid.map(str::to_owned),
            room: scope.then(|| "room1".into()),
            generation: scope.then_some(1),
        };
        let mut inbox = Inbox {
            allow_social: true,
            ..Inbox::default()
        };
        assert_eq!(
            inbox.enqueue(payload("一", Some("user"), false), now),
            "queued"
        );
        assert_eq!(
            inbox.enqueue(payload("二", Some("user"), true), now),
            "queued"
        );
        assert!(inbox.pending.back().unwrap().previous_activity.is_none());
        assert_eq!(inbox.enqueue(payload("三", None, true), now), "queued");
        assert!(inbox.pending.back().unwrap().previous_activity.is_none());
        assert_eq!(
            inbox.enqueue(payload("四", Some("user"), true), now + VIEWER_TTL),
            "queued"
        );
        assert!(inbox.pending.back().unwrap().previous_activity.is_none());
    }

    #[test]
    fn social_events_require_settlement_pin_scope_and_reserve_comment_capacity() {
        let now = Instant::now();
        let unix = 1_700_000_000_000;
        let payload = |id: &str, generation: u32, settled: bool| SocialPayload {
            version: 1,
            source: "danmaku".into(),
            platform: "抖音".into(),
            room: "room1".into(),
            generation,
            event_id: id.into(),
            occurred_at_ms: unix,
            nick: "来宾".into(),
            uid: Some("user1".into()),
            kind: "gift".into(),
            gift_item: Some("小心心".into()),
            gift_num: Some(5),
            gift_value: Some(50),
            gift_group: Some("group-1".into()),
            settled: Some(settled),
        };
        let mut inbox = Inbox::default();
        assert_eq!(
            inbox.enqueue_social(payload("one", 1, true), now, unix),
            "filtered"
        );
        inbox.allow_social = true;
        assert_eq!(
            inbox.enqueue_social(payload("one", 1, false), now, unix),
            "filtered"
        );
        assert_eq!(
            inbox.enqueue_social(payload("one", 1, true), now, unix + 30_000),
            "stale"
        );
        assert_eq!(
            inbox.enqueue_social(payload("one", 1, true), now, unix),
            "queued"
        );
        assert_eq!(
            inbox.enqueue_social(payload("one", 1, true), now, unix),
            "duplicate"
        );
        assert_eq!(
            inbox.enqueue_social(payload("two", 2, true), now, unix),
            "scope_mismatch"
        );
        let gift = serde_json::to_value(&inbox.pending[0]).unwrap();
        assert_eq!(gift["gift_num"], 5);
        for index in 1..8 {
            let mut event = payload(&format!("gift{index}"), 1, true);
            if index == 1 {
                event.gift_item = Some("鲜花".into());
            }
            assert_eq!(inbox.enqueue_social(event, now, unix), "queued");
        }
        assert_eq!(
            inbox.enqueue_social(payload("overflow", 1, true), now, unix),
            "full"
        );
        assert_eq!(
            inbox.enqueue(
                Payload {
                    platform: "抖音".into(),
                    content: "产品规格".into(),
                    kind: "comment".into(),
                    nick: String::new(),
                    uid: None,
                    room: None,
                    generation: None
                },
                now
            ),
            "queued"
        );
        let ordinary = inbox.pending[0].id;
        let priority = inbox.pending[1].id;
        let bridge = Bridge {
            stop: Arc::new(AtomicBool::new(false)),
            inbox: Arc::new(Mutex::new(inbox)),
            direct: false,
            connection: None,
        };
        let policy = serde_json::from_str(
            r#"{"priority_gifts":["鲜花"],"ordinary":"谢谢{礼物}","priority":"特别感谢{礼物}"}"#,
        )
        .unwrap();
        assert_eq!(bridge.next_gifts(now, &policy).unwrap(), vec![priority]);
        bridge.disposition(priority, "speaking");
        assert!(bridge.next_gifts(now, &policy).unwrap().is_empty());
        let group = bridge
            .next_gifts(now + Duration::from_secs(3), &policy)
            .unwrap();
        assert_eq!(group.len(), 4);
        assert_eq!(group[0], ordinary);
        assert!(!group.contains(&priority));
        let pending = bridge.list(now).unwrap();
        let events: Vec<_> = pending
            .iter()
            .filter(|event| group.contains(&event.id))
            .collect();
        assert_eq!(
            policy.group_answer(&events).unwrap(),
            "谢谢大家送来的小心心，共20份！"
        );
        assert!(bridge.next_gifts(now + TTL, &policy).unwrap().is_empty());
    }

    #[test]
    fn follow_and_like_batches_wait_for_window_or_threshold() {
        let now = Instant::now();
        let mut inbox = Inbox {
            show_direct_comments: true,
            ..Inbox::default()
        };
        assert_eq!(
            inbox.enqueue_stream_social(SocialKind::Follow, Some("甲".into()), None, now),
            SocialEnqueue::New
        );
        assert_eq!(
            inbox.enqueue_stream_social(
                SocialKind::Follow,
                Some("乙".into()),
                None,
                now + Duration::from_secs(2)
            ),
            SocialEnqueue::New
        );
        assert_eq!(
            inbox.enqueue_stream_social(SocialKind::Like { count: 10 }, None, None, now),
            SocialEnqueue::New
        );
        let bridge = Bridge {
            stop: Arc::new(AtomicBool::new(false)),
            inbox: Arc::new(Mutex::new(inbox)),
            direct: true,
            connection: None,
        };
        assert!(
            bridge
                .next_follows(now + Duration::from_secs(4), 5)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            bridge
                .next_follows(now + Duration::from_secs(5), 5)
                .unwrap()
                .len(),
            2
        );
        assert!(
            bridge
                .next_likes(now + Duration::from_secs(10), 20, 20)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            bridge
                .next_likes(now + Duration::from_secs(10), 10, 20)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            bridge
                .next_likes(now + Duration::from_secs(21), 20, 20)
                .unwrap()
                .len(),
            1
        );
        let first = bridge
            .next_follows(now + Duration::from_secs(5), 5)
            .unwrap()[0];
        bridge.disposition(first, "thanked");
        assert_eq!(
            bridge
                .next_follows(now + Duration::from_secs(8), 5)
                .unwrap()
                .len(),
            1
        );
        assert!(
            bridge
                .next_follows(now + TTL + Duration::from_secs(2), 5)
                .unwrap()
                .is_empty()
        );
        assert!(bridge.next_likes(now + TTL, 1, 30).unwrap().is_empty());
    }

    #[test]
    fn welcome_prioritizes_recent_gifter_then_groups_and_skips_repeat_joins() {
        let now = Instant::now();
        let mut inbox = Inbox {
            allow_social: true,
            ..Inbox::default()
        };
        for (id, activity) in [
            (1, ViewerActivity::default()),
            (
                2,
                ViewerActivity {
                    joins: 1,
                    ..ViewerActivity::default()
                },
            ),
            (
                3,
                ViewerActivity {
                    gifts: 1,
                    ..ViewerActivity::default()
                },
            ),
            (4, ViewerActivity::default()),
        ] {
            inbox.record(
                &Comment {
                    id,
                    nick: "观众".into(),
                    content: String::new(),
                    social: Some(SocialKind::Join),
                    uid: Some(id.to_string()),
                    scoped: true,
                    previous_activity: Some(activity),
                    social_occurred_ms: None,
                    expires: now + TTL,
                },
                now,
            );
        }
        let bridge = Bridge {
            stop: Arc::new(AtomicBool::new(false)),
            inbox: Arc::new(Mutex::new(inbox)),
            direct: false,
            connection: None,
        };
        assert!(bridge.next_joins(now, 3, |_| false).unwrap().is_empty());
        assert_eq!(
            bridge
                .next_joins(now + Duration::from_secs(3), 3, |_| false)
                .unwrap(),
            vec![3]
        );
        bridge.disposition(3, "welcomed");
        assert_eq!(
            bridge
                .next_joins(now + Duration::from_secs(3), 3, |_| false)
                .unwrap(),
            vec![1, 4]
        );
        assert!(
            bridge
                .next_joins(now + TTL, 3, |_| false)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn welcome_cooldown_skips_same_uid_for_ten_minutes_and_keeps_others() {
        let now = Instant::now();
        let join = |id, uid: &str| Comment {
            id,
            nick: format!("观众{id}"),
            content: String::new(),
            social: Some(SocialKind::Join),
            uid: Some(uid.to_owned()),
            scoped: true,
            previous_activity: None,
            social_occurred_ms: None,
            expires: now + TTL,
        };
        let mut inbox = Inbox {
            allow_social: true,
            ..Inbox::default()
        };
        inbox.record(&join(1, "u-a"), now);
        inbox.record(&join(2, "u-b"), now);
        let bridge = Bridge {
            stop: Arc::new(AtomicBool::new(false)),
            inbox: Arc::new(Mutex::new(inbox)),
            direct: false,
            connection: None,
        };
        bridge.note_welcome(&[1], now).unwrap();
        {
            let guard = bridge.inbox.lock().unwrap();
            let row = guard.recent.iter().find(|row| row.event.id == 1).unwrap();
            assert!(guard.welcome_cooling(row, now + Duration::from_secs(599)));
            assert!(!guard.welcome_cooling(row, now + WELCOME_COOLDOWN));
        }
        {
            let mut guard = bridge.inbox.lock().unwrap();
            guard.record(&join(3, "u-a"), now);
            guard.record(&join(4, "u-c"), now);
        }
        // u-a is cooling; u-b and the never-greeted u-c are still selected.
        assert_eq!(
            bridge
                .next_joins(now + Duration::from_secs(3), 3, |_| false)
                .unwrap(),
            vec![2, 4]
        );
        bridge.disposition(2, "welcomed");
        bridge.disposition(4, "welcomed");
        assert!(
            bridge
                .next_joins(now + Duration::from_secs(6), 3, |_| false)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn http_ingress_rows_carry_display_shape_without_uid() {
        let now = Instant::now();
        let unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let mut inbox = Inbox {
            allow_social: true,
            ..Inbox::default()
        };
        assert_eq!(
            inbox.enqueue(
                Payload {
                    platform: "抖音".into(),
                    content: "你好".into(),
                    nick: "观众".into(),
                    kind: String::new(),
                    uid: Some("u-1".into()),
                    room: Some("room1".into()),
                    generation: Some(1),
                },
                now
            ),
            "queued"
        );
        assert_eq!(
            inbox.enqueue_social(
                SocialPayload {
                    version: 1,
                    source: "danmaku".into(),
                    platform: "抖音".into(),
                    room: "room1".into(),
                    generation: 1,
                    event_id: "row-join".into(),
                    occurred_at_ms: unix,
                    nick: "观众".into(),
                    uid: Some("u-1".into()),
                    kind: "join".into(),
                    gift_item: None,
                    gift_num: None,
                    gift_value: None,
                    gift_group: None,
                    settled: None,
                },
                now,
                unix
            ),
            "queued"
        );
        assert_eq!(
            inbox.enqueue_social(
                SocialPayload {
                    version: 1,
                    source: "danmaku".into(),
                    platform: "抖音".into(),
                    room: "room1".into(),
                    generation: 1,
                    event_id: "row-gift".into(),
                    occurred_at_ms: unix,
                    nick: "观众".into(),
                    uid: Some("u-1".into()),
                    kind: "gift".into(),
                    gift_item: Some("小心心".into()),
                    gift_num: Some(2),
                    gift_value: Some(10),
                    gift_group: None,
                    settled: Some(true),
                },
                now,
                unix
            ),
            "queued"
        );
        let rows: Vec<serde_json::Value> = inbox
            .recent_rows(now)
            .iter()
            .map(|row| serde_json::to_value(row).unwrap())
            .collect();
        assert_eq!(rows.len(), 3);
        let chat = &rows[0];
        assert_eq!(chat["display"]["platform"], "抖音");
        assert_eq!(chat["display"]["kind"], "Chat");
        assert_eq!(chat["display"]["body"], "你好");
        assert_eq!(chat["display"]["nick"], "观众");
        assert!(chat["display"].get("uid").is_none() && chat.get("uid").is_none());
        assert_eq!(rows[1]["display"]["kind"], "EnterRoom");
        assert_eq!(rows[1]["display"]["body"], "进入直播间");
        assert_eq!(rows[1]["display"]["nick"], "观众");
        assert_eq!(rows[2]["display"]["kind"], "Gift");
        assert_eq!(rows[2]["display"]["body"], "送出 小心心 × 2（10 钻）");
        assert!(rows[2]["display"].get("uid").is_none());
    }

    #[test]
    fn actual_http_ingress_filters_duplicates_and_expires() {
        let _socket_guard = socket_test_guard();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let bridge = Bridge::start_listener(listener, false).unwrap();
        let send = |value: &str, origin: &str| {
            let mut socket = TcpStream::connect(address).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            write!(socket, "POST /api/danmaku HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\n{origin}Content-Length: {}\r\n\r\n{value}", value.len()).unwrap();
            let mut response = String::new();
            socket.read_to_string(&mut response).unwrap();
            let (_, body) = response.split_once("\r\n\r\n").unwrap();
            serde_json::from_str::<serde_json::Value>(body).unwrap()
        };
        let comment = r#"{"platform":"抖音","nick":"示例","content":"规格","text":"模板朗读"}"#;
        assert_eq!(send(comment, "")["queued"], true);
        assert_eq!(send(comment, "")["reason"], "duplicate");
        assert_eq!(
            send(comment, "Origin: https://example.invalid\r\n")["reason"],
            "invalid"
        );
        assert_eq!(
            send(r#"{"platform":"抖音","content":"礼物","kind":"gift"}"#, "")["reason"],
            "filtered"
        );
        let now = Instant::now();
        let rows = bridge.list(now).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].content, "规格");
        assert_eq!(
            bridge.take(rows[0].id, now + TTL).err(),
            Some("BRIDGE_COMMENT_STALE")
        );
        assert!(bridge.list(now + TTL).unwrap().is_empty());
    }

    fn event(value: serde_json::Value) -> adapter::Envelope {
        adapter::Envelope::parse(value.to_string().as_bytes()).unwrap()
    }

    fn social_inbox() -> Inbox {
        Inbox {
            allow_social: true,
            show_direct_comments: true,
            ..Inbox::default()
        }
    }

    #[test]
    fn duplicate_settled_gift_id_and_raw_combo_only_thank_once() {
        let now = Instant::now();
        let mut inbox = social_inbox();
        let raw = event(serde_json::json!({
            "v":1,"id":"gift-raw","platform":"抖音","kind":"Gift",
            "room":{"id":"room1","generation":1},"actor":{"nick":"粉丝","uid":"u1"},
            "data":{"item":"火箭","count":1,"diamond":100,"group":"g1"},"settled":false
        }));
        receive_stream_event(&mut inbox, raw, now);
        assert_eq!(
            inbox
                .pending
                .iter()
                .filter(|row| row.gift().is_some())
                .count(),
            0
        );
        assert_eq!(inbox.stats.raw_gifts, 1);

        let settled = |id: &str| {
            event(serde_json::json!({
                "v":1,"id":id,"platform":"抖音","kind":"Gift",
                "room":{"id":"room1","generation":1},"actor":{"nick":"粉丝","uid":"u1"},
                "data":{"item":"火箭","count":2,"value":200,"value_unit":"diamond","group":"g1"},
                "settled":true
            }))
        };
        receive_stream_event(&mut inbox, settled("gift-settled-1"), now);
        assert_eq!(
            inbox
                .pending
                .iter()
                .filter(|row| row.gift().is_some())
                .count(),
            1
        );
        let gift = inbox
            .pending
            .iter()
            .find(|row| row.gift().is_some())
            .unwrap();
        assert_eq!(gift.gift().unwrap().1, "火箭");
        assert_eq!(gift.gift().unwrap().2, 2);
        assert_eq!(gift.uid.as_deref(), Some("u1"));
        // A replayed settled id must not queue a second thanks.
        receive_stream_event(&mut inbox, settled("gift-settled-1"), now);
        assert_eq!(
            inbox
                .pending
                .iter()
                .filter(|row| row.gift().is_some())
                .count(),
            1
        );
        assert_eq!(inbox.stats.duplicate_ids, 1);
        assert_eq!(inbox.stats.settled_gifts, 1);
    }

    #[test]
    fn stale_generation_settled_gift_is_rejected_and_old_thanks_revoked() {
        let now = Instant::now();
        let mut inbox = social_inbox();
        let gift = |id: &str, generation: u32| {
            event(serde_json::json!({
                "v":1,"id":id,"platform":"抖音","kind":"Gift",
                "room":{"id":"room1","generation":generation},"actor":{"nick":"粉丝","uid":"u1"},
                "data":{"item":"火箭","count":1,"value":100,"value_unit":"diamond"},"settled":true
            }))
        };
        receive_stream_event(&mut inbox, gift("gift-gen1", 1), now);
        assert_eq!(
            inbox
                .pending
                .iter()
                .filter(|row| row.gift().is_some())
                .count(),
            1
        );
        receive_stream_event(&mut inbox, gift("gift-gen2", 2), now);
        // New generation revokes the old pending thanks before queueing the new one.
        assert_eq!(
            inbox
                .pending
                .iter()
                .filter(|row| row.gift().is_some())
                .count(),
            1
        );
        receive_stream_event(&mut inbox, gift("gift-gen1-late", 1), now);
        assert_eq!(
            inbox
                .pending
                .iter()
                .filter(|row| row.gift().is_some())
                .count(),
            1
        );
        assert_eq!(inbox.stats.stale_generation, 1);
    }

    #[test]
    fn viewer_social_is_rate_limited_per_session_and_likes_aggregate() {
        let now = Instant::now();
        let mut inbox = social_inbox();
        let follow = |id: &str| {
            event(serde_json::json!({
                "v":1,"id":id,"platform":"抖音","kind":"Follow",
                "actor":{"nick":"观众","uid":"u9"},"data":{}
            }))
        };
        let enter = |id: &str| {
            event(serde_json::json!({
                "v":1,"id":id,"platform":"抖音","kind":"EnterRoom",
                "actor":{"nick":"观众","uid":"u9"},"data":{}
            }))
        };
        receive_stream_event(&mut inbox, follow("f1"), now);
        receive_stream_event(&mut inbox, follow("f2"), now);
        assert_eq!(
            inbox
                .pending
                .iter()
                .filter(|row| row.follow().is_some())
                .count(),
            1
        );
        assert_eq!(inbox.stats.viewer_duplicate, 1);
        receive_stream_event(&mut inbox, enter("e1"), now);
        receive_stream_event(&mut inbox, enter("e2"), now);
        assert_eq!(
            inbox
                .pending
                .iter()
                .filter(|row| row.join().is_some())
                .count(),
            1
        );

        let like = |id: &str, uid: &str, count: u32| {
            event(serde_json::json!({
                "v":1,"id":id,"platform":"抖音","kind":"Like",
                "actor":{"nick":"观众","uid":uid},"data":{"count":count}
            }))
        };
        receive_stream_event(&mut inbox, like("l1", "u1", 3), now);
        receive_stream_event(&mut inbox, like("l2", "u2", 2), now);
        assert_eq!(
            inbox
                .pending
                .iter()
                .filter(|row| row.like().is_some())
                .count(),
            1
        );
        assert_eq!(
            inbox
                .pending
                .iter()
                .filter_map(|row| row.like())
                .sum::<u32>(),
            5
        );
    }

    #[test]
    fn settled_gift_keeps_nai_social_fields_for_memory_and_serialization() {
        let now = Instant::now();
        let mut inbox = social_inbox();
        let gift = event(serde_json::json!({
            "v":1,"id":"gift-fields","platform":"抖音","kind":"Gift",
            "room":{"id":"room1","generation":4},"actor":{"nick":"粉丝","uid":"u7"},
            "data":{"item":"嘉年华","count":1,"value":3000,"value_unit":"diamond","group":"g9"},
            "settled":true
        }));
        receive_stream_event(&mut inbox, gift, now);
        let row = inbox
            .pending
            .iter()
            .find(|row| row.gift().is_some())
            .unwrap();
        let value = serde_json::to_value(row).unwrap();
        assert_eq!(value["kind"], "gift");
        assert_eq!(value["gift_num"], 1);
        assert_eq!(value["gift_value"], 3000);
        assert_eq!(value["gift_group"], "g9");
        assert_eq!(row.uid.as_deref(), Some("u7"));
        let bridge = Bridge {
            stop: Arc::new(AtomicBool::new(false)),
            inbox: Arc::new(Mutex::new(inbox)),
            direct: true,
            connection: None,
        };
        let facts = bridge.gift_memory_facts(0).unwrap();
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].1.len(), 64, "viewer key is a pseudonym hash");
    }

    fn ask(inbox: &mut Inbox, now: Instant, n: usize, content: &str, generation: u32) {
        let envelope = event(serde_json::json!({
            "v":1, "id":format!("ask-{n}"), "platform":"抖音", "kind":"Chat",
            "room":{"id":"demo","generation":generation},
            "actor":{"nick":"测试","uid":format!("viewer-{n}")}, "data":{"content":content}
        }));
        receive_stream_event(inbox, envelope, now);
    }

    #[test]
    fn dense_stream_admits_questions_without_displacing_protected_rows() {
        let now = Instant::now();
        let mut inbox = social_inbox();
        for i in 0..LIMIT {
            ask(&mut inbox, now, i, &format!("闲聊{i}"), 1);
        }
        ask(&mut inbox, now, 20, "手动模式？", 1);
        assert_eq!(inbox.stats.dropped_chat, 1);
        inbox.smart_words = Some(vec!["拦截".into()]);
        inbox.reviewing = Some(inbox.pending[15].id);
        inbox.recent[14].disposition = Some("candidate");
        inbox.recent[13].disposition = Some("queued_review");
        ask(&mut inbox, now, 21, "拦截？", 1);
        ask(&mut inbox, now, 22, "???", 1);
        assert_eq!(inbox.stats.displaced_chat, 0);
        ask(&mut inbox, now, 23, "还有货吗？", 1);
        assert_eq!(inbox.recent[12].disposition, Some("chat_displaced"));
        assert_eq!(
            inbox.review_head(now),
            Some((inbox.pending.back().unwrap().id, 14))
        );
        assert_eq!(inbox.stats.displaced_chat, 1);
        for i in 24..1024 {
            ask(&mut inbox, now, i, "还有货吗?", 1);
        }
        assert_eq!(inbox.stats.grouped_chat, 1000);
        assert_eq!(inbox.stats.displaced_chat, 1);
        assert_eq!(inbox.pending.len(), LIMIT);
        assert_eq!(inbox.recent.len(), 200);
        ask(&mut inbox, now + QUESTION_WINDOW, 1024, "新问题？", 1);
        assert_eq!(inbox.stats.dropped_chat, 4);
        assert_eq!(inbox.stats.displaced_chat, 1);
        assert!(inbox.pending.iter().all(|row| row.expires == now + TTL));
    }

    #[test]
    fn question_grouping_requires_equivalent_pending_text_and_scope() {
        let now = Instant::now();
        let mut inbox = social_inbox();
        inbox.smart_words = Some(Vec::new());
        ask(&mut inbox, now, 1, "型号 10 有货吗？", 1);
        ask(&mut inbox, now, 2, " 型号 10 有货吗 ?? ", 1);
        assert_eq!(inbox.recent[1].disposition, Some("chat_grouped"));
        ask(&mut inbox, now, 3, "型号 11 有货吗？", 1);
        ask(&mut inbox, now, 4, "型号 10 没货吗？", 1);
        ask(&mut inbox, now, 5, "型号 10 有货吗？", 2);
        ask(&mut inbox, now + QUESTION_WINDOW, 6, "型号 10 有货吗？", 2);
        assert_eq!(inbox.pending.len(), 5);
        assert_eq!(inbox.stats.grouped_chat, 1);
        inbox.recent[5].disposition = Some("needs_human");
        ask(&mut inbox, now + QUESTION_WINDOW, 7, "型号 10 有货吗？", 2);
        assert_eq!(inbox.pending.len(), 6);
        assert_eq!(inbox.stats.grouped_chat, 1);
    }

    #[test]
    fn full_question_queue_keeps_social_and_existing_questions() {
        let now = Instant::now();
        let mut inbox = social_inbox();
        inbox.smart_words = Some(Vec::new());
        for i in 0..LIMIT - 1 {
            ask(&mut inbox, now, i, &format!("问题{i}？"), 1);
        }
        receive_stream_event(
            &mut inbox,
            event(serde_json::json!({
                "v":1,"id":"join-1","platform":"抖音","kind":"EnterRoom",
                "room":{"id":"demo","generation":1},"actor":{"nick":"新访客","uid":"other"},"data":{}
            })),
            now,
        );
        assert!(inbox.pending.back().unwrap().social.is_some());
        ask(&mut inbox, now, 100, "后来问题？", 1);
        assert_eq!(inbox.stats.displaced_chat, 0);
        assert_eq!(inbox.stats.dropped_chat, 1);
        assert!(inbox.pending.back().unwrap().social.is_some());
    }

    #[test]
    fn dense_stream_rejects_invalid_probe_but_isolates_later_bad_lines() {
        let inbox = Mutex::new(social_inbox());
        let bad = br#"{"not":"an envelope"}"#;
        assert!(!consume_stream_line(&inbox, bad, true));
        assert!(consume_stream_line(&inbox, bad, false));
        assert_eq!(inbox.lock().unwrap().stats.parse_errors, 1);
    }

    #[test]
    fn dense_stream_loopback_keeps_reading_after_capacity() {
        let _socket_guard = socket_test_guard();
        let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let bridge = Bridge::connect_subscription(server.local_addr().unwrap(), true).unwrap();
        let (mut sender, _) = server.accept().unwrap();
        sender
            .set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut bytes = Vec::new();
        for n in 0..6000 {
            writeln!(
                bytes,
                "{}",
                serde_json::json!({
                    "v":1,"id":format!("burst-{n}"),"platform":"抖音","kind":"Chat",
                    "actor":{"nick":"测试"},"data":{"content":format!("评论 {n}")}
                })
            )
            .unwrap();
        }
        let start = Instant::now();
        sender.write_all(&bytes).unwrap();
        while bridge.stats().parsed < 6000 {
            assert!(start.elapsed() < Duration::from_secs(15));
            std::thread::sleep(Duration::from_millis(5));
        }
        let stats = bridge.stats();
        assert_eq!(stats.parse_errors, 0);
        assert_eq!(stats.dropped_chat, 6000 - LIMIT as u64);
        let now = Instant::now();
        let head = bridge.review_head(now).unwrap().unwrap();
        assert_eq!(head.1, LIMIT);
        bridge.take(head.0, now).unwrap();
        writeln!(
            sender,
            "{}",
            serde_json::json!({
                "v":1,"id":"after-burst","platform":"抖音","kind":"Chat",
                "actor":{"nick":"测试"},"data":{"content":"恢复了吗？"}
            })
        )
        .unwrap();
        while bridge.stats().parsed < 6001 {
            assert!(start.elapsed() < Duration::from_secs(16));
            std::thread::sleep(Duration::from_millis(5));
        }
        let now = Instant::now();
        let pending = bridge.list(now).unwrap();
        assert_eq!(pending.len(), LIMIT);
        assert_eq!(pending.last().unwrap().content, "恢复了吗？");
        assert_eq!(bridge.recent(now).unwrap().len(), 200);
        assert_eq!(bridge.review_head(now).unwrap().unwrap().1, LIMIT);
        eprintln!(
            "loopback lines=6001 dropped={} wall_ms={}",
            stats.dropped_chat,
            start.elapsed().as_millis()
        );
    }

    #[test]
    fn dense_stream_preserves_eligible_rows_and_recovers() {
        let mut inbox = social_inbox();
        let start = Instant::now();
        let mut now = start;
        let cycles = 12;
        for cycle in 0..cycles {
            let chat = |id: usize, content: String| {
                event(serde_json::json!({
                    "v":1,"platform":"抖音","kind":"Chat","id":format!("cycle-{cycle}-{id}"),
                    "actor":{"nick":"观众","uid":"test-user"},"data":{"content":content}
                }))
            };
            let before = inbox.stats;
            for n in 0..1000 {
                let content = if n == 1 {
                    "第二条？".to_owned()
                } else {
                    format!("评论 {n}")
                };
                receive_stream_event(&mut inbox, chat(n, content), now);
                if n == 0 {
                    receive_stream_event(&mut inbox, chat(0, "评论 0".into()), now);
                    receive_stream_event(&mut inbox, chat(1000, "评论 0".into()), now);
                    assert_eq!(
                        inbox.recent.back().unwrap().disposition,
                        Some("chat_repeat")
                    );
                }
            }
            assert_eq!(inbox.stats.lines - before.lines, 1002);
            assert_eq!(inbox.stats.parsed - before.parsed, 1002);
            assert_eq!(inbox.stats.duplicate_ids - before.duplicate_ids, 1);
            assert_eq!(inbox.stats.dropped_chat - before.dropped_chat, 984);
            assert_eq!(inbox.stats.repeated_chat - before.repeated_chat, 1);
            assert_eq!(inbox.recent.back().unwrap().disposition, Some("chat_full"));
            assert_eq!(inbox.pending.len(), LIMIT);
            assert_eq!(inbox.recent.len(), 200);
            assert!(inbox.seen_ids.len() <= SEEN_ID_LIMIT);
            let first = inbox.pending[0].id;
            let question = inbox.pending[1].id;
            assert_eq!(inbox.review_head(now), Some((question, LIMIT)));
            assert_eq!(
                inbox.review_head(now + Duration::from_secs(10)),
                Some((first, LIMIT))
            );
            now += TTL;
            inbox.prune(now);
            assert!(inbox.pending.is_empty());
            assert_eq!(inbox.review_head(now), None);
        }
        eprintln!(
            "dense cycles={cycles} lines={} duplicate_ids={} dropped_chat={} wall_ms={}",
            inbox.stats.lines,
            inbox.stats.duplicate_ids,
            inbox.stats.dropped_chat,
            start.elapsed().as_millis()
        );
    }

    #[test]
    fn queue_overflow_counts_drops_and_reader_state_stays_bounded() {
        let now = Instant::now();
        let mut inbox = social_inbox();
        for index in 0..(LIMIT + 5) {
            let chat = event(serde_json::json!({
                "v":1,"id":format!("chat-{index}"),"platform":"抖音","kind":"Chat",
                "actor":{"nick":"观众"},"data":{"content":format!("问题 {index}")}
            }));
            receive_stream_event(&mut inbox, chat, now);
        }
        assert_eq!(inbox.pending.len(), LIMIT);
        assert!(inbox.stats.dropped >= 5);
        assert!(
            inbox.stats.dropped_chat >= 5,
            "drops are counted per kind class"
        );
        // The reader keeps consuming while the queue is full: LiveStatus does
        // not need queue capacity and still updates room state.
        let status = event(serde_json::json!({
            "v":1,"id":"live-after-flood","platform":"抖音","kind":"LiveStatus",
            "data":{"live":true,"name":"满队直播间"}
        }));
        receive_stream_event(&mut inbox, status, now);
        assert_eq!(inbox.room.live, Some(true));
        assert_eq!(inbox.room.name.as_deref(), Some("满队直播间"));
        assert_eq!(inbox.stats.live_updates, 1);
    }
}
