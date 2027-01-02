//! Consumer-side adapter for the danmaku v1 event-stream contract.
//!
//! Danmaku is generic: it publishes one newline-delimited JSON envelope per
//! event and contains no NAI-specific fields. Everything NAI-specific (gift
//! settlement policy, platform gating, display text) lives here.

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize)]
pub struct Envelope {
    pub v: u8,
    pub id: String,
    #[serde(default)]
    pub ts: f64,
    pub platform: String,
    pub kind: String,
    #[serde(default)]
    pub room: Option<RoomRef>,
    #[serde(default)]
    pub actor: Option<Actor>,
    #[serde(default)]
    pub data: Value,
    #[serde(default)]
    pub settled: Option<bool>,
    #[serde(default)]
    pub body: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RoomRef {
    pub id: String,
    #[serde(default)]
    pub generation: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct Actor {
    pub nick: String,
    #[serde(default)]
    pub uid: Option<String>,
}

pub struct GiftData {
    pub item: String,
    pub count: u32,
    pub value: Option<u64>,
    pub group: Option<String>,
}

pub struct LiveStatus {
    pub live: Option<bool>,
    pub name: Option<String>,
}

pub const KNOWN_KINDS: [&str; 9] = [
    "Chat",
    "Gift",
    "EnterRoom",
    "Follow",
    "Like",
    "Subscribe",
    "SuperChat",
    "EndLive",
    "LiveStatus",
];

impl Envelope {
    pub fn parse(line: &[u8]) -> Result<Self, &'static str> {
        serde_json::from_slice(line).map_err(|_| "ENVELOPE_INVALID")
    }

    /// Contract-level validation; anything rejected is dropped with a counter.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.v != 1
            || !super::token(&self.id)
            || self.platform.is_empty()
            || self.platform.chars().count() > 64
            || self.platform.chars().any(char::is_control)
            || !KNOWN_KINDS.contains(&self.kind.as_str())
        {
            return Err("ENVELOPE_INVALID");
        }
        if let Some(room) = &self.room
            && !super::token(&room.id)
        {
            return Err("ENVELOPE_INVALID");
        }
        if let Some(actor) = &self.actor {
            let nick = actor.nick.trim();
            if nick.is_empty()
                || nick.chars().count() > 64
                || nick.chars().any(char::is_control)
                || actor.uid.as_deref().is_some_and(|uid| !super::token(uid))
            {
                return Err("ENVELOPE_INVALID");
            }
        }
        Ok(())
    }

    pub fn is_douyin(&self) -> bool {
        self.platform == "抖音"
    }

    pub fn nick(&self) -> Option<String> {
        self.actor
            .as_ref()
            .map(|actor| actor.nick.trim().to_owned())
    }

    pub fn uid(&self) -> Option<String> {
        self.actor.as_ref().and_then(|actor| actor.uid.clone())
    }

    /// Chat content comes from `data.content`; `body` is display text only.
    pub fn chat_content(&self) -> Option<String> {
        self.data_str(&["content"])
            .filter(|content| content.chars().count() <= 256)
    }

    /// Room scope usable for generation checks and for the NAI settled-gift
    /// path (which requires a room id and a nonzero generation).
    pub fn room_scope(&self) -> Option<(&str, u32)> {
        let room = self.room.as_ref()?;
        let generation = room.generation.filter(|generation| *generation > 0)?;
        Some((room.id.as_str(), generation))
    }

    /// Unix milliseconds from the wire timestamp; falls back to `now_ms`.
    pub fn ts_ms(&self, now_ms: u64) -> u64 {
        if self.ts.is_finite() && self.ts > 0.0 && self.ts <= 253_402_300_799.0 {
            (self.ts * 1000.0) as u64
        } else {
            now_ms
        }
    }

    pub fn display(&self) -> String {
        let body = self
            .body
            .as_deref()
            .map(str::trim)
            .filter(|body| !body.is_empty());
        let text = match self.kind.as_str() {
            "Chat" => self
                .data_str(&["content"])
                .or_else(|| body.map(str::to_owned)),
            "Gift" => self
                .gift()
                .map(|gift| {
                    let mut text = format!("送出 {} × {}", gift.item, gift.count);
                    if let Some(value) = gift.value {
                        text.push_str(&format!("（{value} 钻）"));
                    }
                    text
                })
                .or_else(|| body.map(str::to_owned)),
            "EnterRoom" => Some("进入直播间".into()),
            "Follow" => Some("关注了主播".into()),
            "Like" => Some(match self.like_count() {
                1 => "点赞".to_owned(),
                count => format!("点赞 × {count}"),
            }),
            "Subscribe" => self
                .data_str(&["item"])
                .map(|item| match self.data_u32(&["count"]) {
                    Some(count) => format!("开通 {item} × {count}"),
                    None => format!("开通 {item}"),
                }),
            "SuperChat" => {
                self.data_str(&["content"])
                    .map(|content| match self.data_f64(&["price"]) {
                        Some(price) => format!("付费留言 ¥{price:.1}：{content}"),
                        None => format!("付费留言：{content}"),
                    })
            }
            "EndLive" => Some("主播下播".into()),
            "LiveStatus" => body.map(str::to_owned),
            _ => None,
        };
        text.map(|text| text.chars().take(2048).collect())
            .unwrap_or_default()
    }

    pub fn gift(&self) -> Option<GiftData> {
        if self.kind != "Gift" {
            return None;
        }
        let item = self.data_str(&["item"])?;
        if item.chars().count() > 64 || item.chars().any(char::is_control) {
            return None;
        }
        let count = self
            .data_u32(&["count"])
            .filter(|count| (1..=1_000_000).contains(count))?;
        let value = self.data_u64(&["value"]);
        let group = self
            .data_str(&["group"])
            .filter(|group| super::token(group));
        Some(GiftData {
            item,
            count,
            value,
            group,
        })
    }

    pub fn settled(&self) -> bool {
        self.kind == "Gift" && self.settled == Some(true)
    }

    pub fn like_count(&self) -> u32 {
        self.data_u32(&["count"])
            .filter(|count| *count > 0)
            .unwrap_or(1)
    }

    pub fn live_status(&self) -> LiveStatus {
        LiveStatus {
            live: self.data.get("live").and_then(Value::as_bool),
            name: self.data_str(&["name"]),
        }
    }

    fn data_str(&self, keys: &[&str]) -> Option<String> {
        keys.iter()
            .find_map(|key| self.data.get(*key))
            .and_then(|value| match value {
                Value::String(text) => {
                    let text = text.trim();
                    (!text.is_empty()).then(|| text.chars().take(2048).collect())
                }
                _ => None,
            })
    }

    fn data_u64(&self, keys: &[&str]) -> Option<u64> {
        keys.iter()
            .find_map(|key| self.data.get(*key))
            .and_then(Value::as_u64)
    }

    fn data_u32(&self, keys: &[&str]) -> Option<u32> {
        self.data_u64(keys)
            .and_then(|value| u32::try_from(value).ok())
            .or_else(|| {
                keys.iter()
                    .find_map(|key| self.data.get(*key))
                    .and_then(Value::as_str)
                    .and_then(|text| text.parse().ok())
            })
    }

    fn data_f64(&self, keys: &[&str]) -> Option<f64> {
        keys.iter()
            .find_map(|key| self.data.get(*key))
            .and_then(Value::as_f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope(value: serde_json::Value) -> Envelope {
        Envelope::parse(value.to_string().as_bytes()).unwrap()
    }

    #[test]
    fn parses_chat_and_gift_variants_and_builds_display_text() {
        let chat = envelope(serde_json::json!({
            "v": 1, "id": "chat-1", "ts": 1.5, "platform": "抖音", "kind": "Chat",
            "room": {"id": "12345", "generation": 3},
            "actor": {"nick": "A", "uid": "sec_uid"},
            "data": {"content": "你好"}
        }));
        chat.check().unwrap();
        assert!(chat.is_douyin());
        assert_eq!(chat.nick().as_deref(), Some("A"));
        assert_eq!(chat.room_scope(), Some(("12345", 3)));
        assert_eq!(chat.display(), "你好");
        assert_eq!(chat.ts_ms(0), 1500);

        let gift = envelope(serde_json::json!({
            "v": 1, "id": "gift-1", "platform": "抖音", "kind": "Gift",
            "actor": {"nick": "A", "uid": "uid-1"},
            "data": {"item": "火箭", "count": 2, "diamond": 100, "group": "g-1"}
        }));
        gift.check().unwrap();
        assert_eq!(gift.gift().unwrap().count, 2);
        assert_eq!(gift.gift().unwrap().group.as_deref(), Some("g-1"));
        assert!(!gift.settled());
        assert_eq!(gift.display(), "送出 火箭 × 2");

        let settled = envelope(serde_json::json!({
            "v": 1, "id": "gift-2", "platform": "抖音", "kind": "Gift",
            "actor": {"nick": "A"},
            "data": {"item": "火箭", "count": 3, "value": 300, "value_unit": "diamond", "group": null},
            "settled": true
        }));
        settled.check().unwrap();
        assert!(settled.settled());
        assert!(settled.gift().unwrap().group.is_none());
        assert_eq!(settled.display(), "送出 火箭 × 3（300 钻）");
    }

    #[test]
    fn rejects_unknown_kind_and_bad_actor() {
        let unknown = envelope(serde_json::json!({
            "v": 1, "id": "x-1", "platform": "抖音", "kind": "Mystery", "data": {}
        }));
        assert_eq!(unknown.check().err(), Some("ENVELOPE_INVALID"));
        let bad_uid = envelope(serde_json::json!({
            "v": 1, "id": "x-2", "platform": "抖音", "kind": "Chat",
            "actor": {"nick": "A", "uid": "has space"}, "data": {}
        }));
        assert_eq!(bad_uid.check().err(), Some("ENVELOPE_INVALID"));
        let no_generation = envelope(serde_json::json!({
            "v": 1, "id": "x-3", "platform": "bilibili", "kind": "Chat",
            "room": {"id": "room"}, "data": {"content": "hi"}
        }));
        no_generation.check().unwrap();
        assert!(no_generation.room_scope().is_none());
    }

    #[test]
    fn like_and_live_status_read_typed_fields() {
        let like = envelope(serde_json::json!({
            "v": 1, "id": "like-1", "platform": "抖音", "kind": "Like",
            "actor": {"nick": "A"}, "data": {"count": 5}
        }));
        like.check().unwrap();
        assert_eq!(like.like_count(), 5);
        assert_eq!(like.display(), "点赞 × 5");

        let status = envelope(serde_json::json!({
            "v": 1, "id": "live-1", "platform": "抖音", "kind": "LiveStatus",
            "data": {"live": true, "name": "测试直播间"}
        }));
        status.check().unwrap();
        status.live_status();
        assert_eq!(status.live_status().live, Some(true));
        assert_eq!(status.live_status().name.as_deref(), Some("测试直播间"));
    }
}
