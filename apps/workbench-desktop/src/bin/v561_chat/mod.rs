use nai_foundation_sqlite::v561::{V561DataRoot, V561WorkbenchSetting};
use serde::{Deserialize, Serialize};
use std::{fs::File, io::Read, path::Path};

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Platform {
    Douyin,
    Twitch,
    Bilibili,
    Wechat,
    Kuaishou,
    Youtube,
}

impl Platform {
    fn setting(self) -> V561WorkbenchSetting {
        match self {
            Self::Douyin => V561WorkbenchSetting::DouyinChat,
            Self::Twitch => V561WorkbenchSetting::TwitchChat,
            Self::Youtube => V561WorkbenchSetting::YoutubeChat,
            Self::Kuaishou => V561WorkbenchSetting::KuaishouChat,
            Self::Wechat => V561WorkbenchSetting::WechatChat,
            Self::Bilibili => V561WorkbenchSetting::BilibiliChat,
        }
    }

    fn file(self) -> &'static str {
        match self {
            Self::Douyin => "chat-douyin.json",
            Self::Twitch => "chat-twitch.json",
            Self::Youtube => "chat-youtube.json",
            Self::Kuaishou => "chat-kuaishou.json",
            Self::Wechat => "chat-wechat.json",
            Self::Bilibili => "chat-bilibili.json",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Legacy {
    platform: Platform,
    application: String,
    channel: String,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "platform", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Current {
    Douyin {
        room_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        collector_url: Option<String>,
    },
    Bilibili { room_id: String },
    Youtube {
        #[serde(skip_serializing_if = "Option::is_none")]
        video_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        channel: Option<String>,
    },
    Wechat { cdp_port: u16 },
    Kuaishou { user_id: String },
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
pub(super) enum Draft {
    Current(Current),
    Legacy(Legacy),
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Action {
    Read { platform: Platform },
    Check { draft: Draft },
    Save { draft: Draft },
}

fn stored_state(
    data: &V561DataRoot,
    platform: Platform,
) -> Result<Option<serde_json::Value>, String> {
    super::setting_state(data, platform.setting(), || {
        let path = super::data_path(data, platform.file())?;
        Draft::load(&path, platform)?
            .map(serde_json::to_value)
            .transpose()
            .map_err(|_| "CHAT_CONFIG_IO".into())
    })
}

pub(super) fn read(data: &V561DataRoot, platform: Platform) -> Result<Option<Draft>, String> {
    stored_state(data, platform)?
        .map(|value| Draft::from_value(value, platform))
        .transpose()
        .map_err(str::to_owned)
}

pub(super) fn save(data: &V561DataRoot, draft: Draft) -> Result<Draft, String> {
    draft.check()?;
    let platform = draft.platform();
    let old = stored_state(data, platform)?;
    if let Some(value) = old.clone() {
        Draft::from_value(value, platform)?;
    }
    let saved = super::persist_setting_state(data, platform.setting(), old.as_ref(), &draft)?;
    Draft::from_value(saved, platform).map_err(str::to_owned)
}

impl Draft {
    pub(super) fn platform(&self) -> Platform {
        match self {
            Self::Legacy(draft) => draft.platform,
            Self::Current(Current::Douyin { .. }) => Platform::Douyin,
            Self::Current(Current::Bilibili { .. }) => Platform::Bilibili,
            Self::Current(Current::Youtube { .. }) => Platform::Youtube,
            Self::Current(Current::Wechat { .. }) => Platform::Wechat,
            Self::Current(Current::Kuaishou { .. }) => Platform::Kuaishou,
        }
    }

    pub fn check(&self) -> Result<(), &'static str> {
        fn identifier(value: &str) -> bool {
            (1..=128).contains(&value.len())
                && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        }

        let valid = match self {
            Self::Legacy(draft) => matches!(draft.platform, Platform::Douyin | Platform::Twitch | Platform::Youtube)
                && identifier(&draft.application) && identifier(&draft.channel),
            Self::Current(Current::Douyin { room_id, collector_url }) => identifier(room_id)
                && collector_url.as_deref().is_none_or(|value| {
                    value.strip_prefix("ws://127.0.0.1:").is_some_and(|port| {
                        port.len() <= 5 && port.bytes().all(|byte| byte.is_ascii_digit())
                            && port.parse::<u16>().is_ok_and(|value| value > 0)
                    })
                }),
            Self::Current(Current::Bilibili { room_id }) => identifier(room_id),
            Self::Current(Current::Youtube { video_id, channel }) => (video_id.is_some() || channel.is_some())
                && video_id.as_deref().is_none_or(identifier)
                && channel.as_deref().is_none_or(|value| identifier(value.strip_prefix('@').unwrap_or(value))),
            Self::Current(Current::Wechat { cdp_port }) => *cdp_port > 0,
            Self::Current(Current::Kuaishou { user_id }) => identifier(user_id),
        };
        valid.then_some(()).ok_or("CHAT_CONFIG_INVALID")
    }

    fn from_value(value: serde_json::Value, platform: Platform) -> Result<Self, &'static str> {
        let draft: Self = serde_json::from_value(value).map_err(|_| "CHAT_CONFIG_INVALID")?;
        draft.check()?;
        if draft.platform() != platform {
            return Err("CHAT_CONFIG_INVALID");
        }
        Ok(draft)
    }

    pub fn load(path: &Path, platform: Platform) -> Result<Option<Self>, &'static str> {
        let file = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("CHAT_CONFIG_IO"),
        };
        let mut bytes = Vec::new();
        file.take(1025)
            .read_to_end(&mut bytes)
            .map_err(|_| "CHAT_CONFIG_IO")?;
        if bytes.len() > 1024 {
            return Err("CHAT_CONFIG_INVALID");
        }
        let value = serde_json::from_slice(&bytes).map_err(|_| "CHAT_CONFIG_INVALID")?;
        Self::from_value(value, platform).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_drafts_roundtrip_independently_and_import_existing_douyin() {
        let dir = tempfile::tempdir().unwrap();
        let data = V561DataRoot::open(dir.path()).unwrap();
        let legacy = r#"{"platform":"douyin","application":"old_app","channel":"123"}"#;
        std::fs::write(data.resolve(Platform::Douyin.file()).unwrap(), legacy).unwrap();
        assert!(matches!(read(&data, Platform::Douyin).unwrap(), Some(Draft::Legacy(_))));

        let fixtures = [
            (Platform::Douyin, r#"{"platform":"douyin","room_id":"123","collector_url":"ws://127.0.0.1:1089"}"#),
            (Platform::Bilibili, r#"{"platform":"bilibili","room_id":"456"}"#),
            (Platform::Youtube, r#"{"platform":"youtube","video_id":"video-id","channel":"@channel"}"#),
            (Platform::Wechat, r#"{"platform":"wechat","cdp_port":9223}"#),
            (Platform::Kuaishou, r#"{"platform":"kuaishou","user_id":"user-id"}"#),
        ];
        for (_, fixture) in fixtures {
            save(&data, serde_json::from_str(fixture).unwrap()).unwrap();
        }
        let reopened = V561DataRoot::open(dir.path()).unwrap();
        for (platform, fixture) in fixtures {
            let stored = read(&reopened, platform).unwrap().unwrap();
            assert_eq!(serde_json::to_value(stored).unwrap(), serde_json::from_str::<serde_json::Value>(fixture).unwrap());
        }
        assert!(read(&reopened, Platform::Twitch).unwrap().is_none());
    }

    #[test]
    fn platform_configuration_rejects_secrets_and_invalid_targets() {
        for fixture in [
            r#"{"platform":"kuaishou","user_id":"foo","cookie":"secret"}"#,
            r#"{"platform":"wechat","cdp_port":0}"#,
            r#"{"platform":"youtube"}"#,
            r#"{"platform":"bilibili","room_id":"https://example.invalid"}"#,
            r#"{"platform":"douyin","room_id":"123","collector_url":"ws://example.invalid:1089"}"#,
        ] {
            assert!(serde_json::from_str::<Draft>(fixture).map_or(true, |draft| draft.check().is_err()));
        }
    }
}
