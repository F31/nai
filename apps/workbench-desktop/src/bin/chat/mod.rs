use nai_workbench_engine::shell_storage::workbench_store::{DataRoot, WorkbenchSetting};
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
    fn setting(self) -> WorkbenchSetting {
        match self {
            Self::Douyin => WorkbenchSetting::DouyinChat,
            Self::Twitch => WorkbenchSetting::TwitchChat,
            Self::Youtube => WorkbenchSetting::YoutubeChat,
            Self::Kuaishou => WorkbenchSetting::KuaishouChat,
            Self::Wechat => WorkbenchSetting::WechatChat,
            Self::Bilibili => WorkbenchSetting::BilibiliChat,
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

/// 当前平台配置。旧格式 `{platform, application, channel}` 不再识别（项目规则：不向前兼容），
/// 只接受带平台标签的当前结构。
#[derive(Deserialize, Serialize)]
#[serde(tag = "platform", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Draft {
    Douyin {
        room_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        collector_url: Option<String>,
    },
    Bilibili {
        room_id: String,
    },
    Youtube {
        #[serde(skip_serializing_if = "Option::is_none")]
        video_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        channel: Option<String>,
    },
    Wechat {
        cdp_port: u16,
    },
    Kuaishou {
        user_id: String,
    },
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Action {
    Read { platform: Platform },
    Check { draft: Draft },
    Save { draft: Draft },
}

fn stored_state(data: &DataRoot, platform: Platform) -> Result<Option<serde_json::Value>, String> {
    super::setting_state(data, platform.setting(), || {
        let path = super::data_path(data, platform.file())?;
        Draft::load(&path, platform)?
            .map(serde_json::to_value)
            .transpose()
            .map_err(|_| "CHAT_CONFIG_IO".into())
    })
}

pub(super) fn read(data: &DataRoot, platform: Platform) -> Result<Option<Draft>, String> {
    stored_state(data, platform)?
        .map(|value| Draft::from_value(value, platform))
        .transpose()
        .map_err(str::to_owned)
}

pub(super) fn save(data: &DataRoot, draft: Draft) -> Result<Draft, String> {
    draft.check()?;
    let platform = draft.platform();
    // 旧格式文件不参与迁移；它存在且无法解析时，只把「数据库里没有当前设置」作为比较基线，
    // 让一次显式的保存可以写回新格式（比较并交换仍会拒绝覆盖已存在的当前设置）。
    let old = match stored_state(data, platform) {
        Ok(value) => value,
        Err(error) if error == "CHAT_CONFIG_INVALID" => None,
        Err(error) => return Err(error),
    };
    if let Some(value) = old.clone() {
        Draft::from_value(value, platform)?;
    }
    let saved = super::persist_setting_state(data, platform.setting(), old.as_ref(), &draft)?;
    Draft::from_value(saved, platform).map_err(str::to_owned)
}

impl Draft {
    pub(super) fn platform(&self) -> Platform {
        match self {
            Self::Douyin { .. } => Platform::Douyin,
            Self::Bilibili { .. } => Platform::Bilibili,
            Self::Youtube { .. } => Platform::Youtube,
            Self::Wechat { .. } => Platform::Wechat,
            Self::Kuaishou { .. } => Platform::Kuaishou,
        }
    }

    pub fn check(&self) -> Result<(), &'static str> {
        fn identifier(value: &str) -> bool {
            (1..=128).contains(&value.len())
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        }

        let valid = match self {
            Self::Douyin {
                room_id,
                collector_url,
            } => {
                identifier(room_id)
                    && collector_url.as_deref().is_none_or(|value| {
                        value.strip_prefix("ws://127.0.0.1:").is_some_and(|port| {
                            port.len() <= 5
                                && port.bytes().all(|byte| byte.is_ascii_digit())
                                && port.parse::<u16>().is_ok_and(|value| value > 0)
                        })
                    })
            }
            Self::Bilibili { room_id } => identifier(room_id),
            Self::Youtube { video_id, channel } => {
                (video_id.is_some() || channel.is_some())
                    && video_id.as_deref().is_none_or(identifier)
                    && channel
                        .as_deref()
                        .is_none_or(|value| identifier(value.strip_prefix('@').unwrap_or(value)))
            }
            Self::Wechat { cdp_port } => *cdp_port > 0,
            Self::Kuaishou { user_id } => identifier(user_id),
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
    fn platform_drafts_roundtrip_independently() {
        let dir = tempfile::tempdir().unwrap();
        let data = DataRoot::open(dir.path()).unwrap();
        let fixtures = [
            (
                Platform::Douyin,
                r#"{"platform":"douyin","room_id":"123","collector_url":"ws://127.0.0.1:1089"}"#,
            ),
            (
                Platform::Bilibili,
                r#"{"platform":"bilibili","room_id":"456"}"#,
            ),
            (
                Platform::Youtube,
                r#"{"platform":"youtube","video_id":"video-id","channel":"@channel"}"#,
            ),
            (Platform::Wechat, r#"{"platform":"wechat","cdp_port":9223}"#),
            (
                Platform::Kuaishou,
                r#"{"platform":"kuaishou","user_id":"user-id"}"#,
            ),
        ];
        for (_, fixture) in fixtures {
            save(&data, serde_json::from_str(fixture).unwrap()).unwrap();
        }
        let reopened = DataRoot::open(dir.path()).unwrap();
        for (platform, fixture) in fixtures {
            let stored = read(&reopened, platform).unwrap().unwrap();
            assert_eq!(
                serde_json::to_value(stored).unwrap(),
                serde_json::from_str::<serde_json::Value>(fixture).unwrap()
            );
        }
        assert!(read(&reopened, Platform::Twitch).unwrap().is_none());
    }

    #[test]
    fn legacy_flat_platform_draft_is_rejected_not_migrated() {
        let dir = tempfile::tempdir().unwrap();
        let data = DataRoot::open(dir.path()).unwrap();
        let legacy = r#"{"platform":"douyin","application":"old_app","channel":"123"}"#;
        let path = data.resolve(Platform::Douyin.file()).unwrap();
        std::fs::write(&path, legacy).unwrap();
        assert_eq!(
            read(&data, Platform::Douyin).err().as_deref(),
            Some("CHAT_CONFIG_INVALID")
        );
        // 旧文件不会被改写或导入；新格式保存仍可正常写回。
        save(
            &data,
            serde_json::from_str(r#"{"platform":"douyin","room_id":"123"}"#).unwrap(),
        )
        .unwrap();
        let reopened = DataRoot::open(dir.path()).unwrap();
        assert_eq!(
            serde_json::to_value(read(&reopened, Platform::Douyin).unwrap().unwrap()).unwrap(),
            serde_json::json!({"platform":"douyin","room_id":"123"})
        );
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
            assert!(
                serde_json::from_str::<Draft>(fixture).map_or(true, |draft| draft.check().is_err())
            );
        }
    }
}
