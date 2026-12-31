//! 会话偏好与运行策略修订：直播前由操作员配置，出口守门与拒绝话术共用同一份口径。

/// 会话模式：业务、闲聊，或默认的「先 FAQ 后有护栏闲聊」混合路由。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationMode {
    Business,
    Chat,
    /// FAQ first, then guarded free chat: open questions are still answered
    /// without a human in the loop, so this is the default.
    #[default]
    Mixed,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConversationPreferences {
    #[serde(default)]
    pub mode: ConversationMode,
    #[serde(default)]
    pub persona: String,
    #[serde(default)]
    pub remember_gifters: bool,
    #[serde(default)]
    pub rules: String,
    #[serde(default)]
    pub blocked_words: Vec<String>,
    #[serde(default)]
    pub max_reply_chars: Option<u32>,
    #[serde(default)]
    pub refusal: String,
    #[serde(default = "default_true")]
    pub speak_refusal: bool,
}

/// Persisted revision counters for the two saved runtime policies. Each
/// explicit save replaces the applied snapshot at the next decision boundary;
/// a save carrying an older expected revision is refused instead of
/// overwriting a newer value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct PolicyRevisions {
    #[serde(default)]
    pub conversation: u32,
    #[serde(default)]
    pub gift: u32,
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

pub fn default_true() -> bool {
    true
}

pub const DEFAULT_REFUSAL: &str = "这个话题不方便回应，我们聊点别的。";
pub const REPLY_CHARS_HARD_LIMIT: u32 = 96;

impl ConversationPreferences {
    pub fn normalize(mut self) -> Result<Self, &'static str> {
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

    pub fn reply_char_limit(&self) -> usize {
        self.max_reply_chars.unwrap_or(REPLY_CHARS_HARD_LIMIT) as usize
    }

    pub fn refusal_text(&self) -> String {
        if self.refusal.is_empty() {
            DEFAULT_REFUSAL.to_owned()
        } else {
            self.refusal.clone()
        }
    }

    pub fn blocks(&self, text: &str) -> bool {
        self.blocked_words.iter().any(|word| text.contains(word))
    }

    /// 出口守门：操作员字数上限 + 屏蔽词；协议层 96 字硬上限在 parse_chat 已执行。
    pub fn reply_permitted(&self, text: &str) -> bool {
        text.chars().count() <= self.reply_char_limit() && !self.blocks(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_mixed_and_auto_fallback() {
        let prefs = ConversationPreferences::default();
        assert!(matches!(prefs.mode, ConversationMode::Mixed));
        assert!(
            prefs.speak_refusal,
            "LLM failures must speak a fallback by default"
        );
        let legacy: ConversationPreferences = serde_json::from_str("{}").unwrap();
        assert!(matches!(legacy.mode, ConversationMode::Mixed));
        assert!(legacy.speak_refusal);
        assert_eq!(
            PolicyRevisions::default(),
            PolicyRevisions {
                conversation: 0,
                gift: 0
            }
        );
    }

    #[test]
    fn normalization_dedups_blocked_words_and_enforces_bounds() {
        let prefs = ConversationPreferences::default();
        assert!(prefs.reply_permitted(&"字".repeat(96)));
        assert!(prefs.reply_permitted("正常回复"));
        assert_eq!(prefs.refusal_text(), DEFAULT_REFUSAL);

        let limited = ConversationPreferences {
            max_reply_chars: Some(16),
            ..Default::default()
        }
        .normalize()
        .unwrap();
        assert_eq!(limited.reply_char_limit(), 16);
        assert!(limited.reply_permitted(&"字".repeat(16)));
        assert!(!limited.reply_permitted(&"字".repeat(17)));

        let blocked = ConversationPreferences {
            blocked_words: vec![" 加微信 ".into(), "加微信".into(), "刷单".into()],
            ..Default::default()
        }
        .normalize()
        .unwrap();
        assert_eq!(
            blocked.blocked_words,
            vec!["加微信".to_owned(), "刷单".to_owned()]
        );
        assert!(!blocked.reply_permitted("请加微信有优惠"));
        assert!(blocked.blocks("私聊加微信"));
        assert!(!blocked.blocks("正常使用"));

        for invalid in [
            ConversationPreferences {
                max_reply_chars: Some(97),
                ..Default::default()
            },
            ConversationPreferences {
                max_reply_chars: Some(15),
                ..Default::default()
            },
            ConversationPreferences {
                rules: "字".repeat(481),
                ..Default::default()
            },
            ConversationPreferences {
                refusal: "字".repeat(97),
                ..Default::default()
            },
            ConversationPreferences {
                blocked_words: vec!["词".repeat(33)],
                ..Default::default()
            },
            ConversationPreferences {
                persona: "字".repeat(241),
                ..Default::default()
            },
            ConversationPreferences {
                persona: "人\u{0007}格".into(),
                ..Default::default()
            },
        ] {
            assert_eq!(
                invalid.normalize().unwrap_err(),
                "CONVERSATION_PREFS_INVALID"
            );
        }
        let custom = ConversationPreferences {
            refusal: "稍后请主播解答。".into(),
            persona: "  温和主播  ".into(),
            ..Default::default()
        }
        .normalize()
        .unwrap();
        assert_eq!(custom.persona, "温和主播");
        assert_eq!(custom.refusal_text(), "稍后请主播解答。");
    }

    #[test]
    fn preferences_round_trip_and_reject_unknown_fields() {
        let prefs = ConversationPreferences {
            mode: ConversationMode::Chat,
            rules: "只用短句".into(),
            blocked_words: vec!["刷单".into()],
            max_reply_chars: Some(24),
            ..Default::default()
        };
        let json = serde_json::to_string(&prefs).unwrap();
        assert_eq!(
            serde_json::from_str::<ConversationPreferences>(&json).unwrap(),
            prefs
        );
        assert!(serde_json::from_str::<ConversationPreferences>(r#"{"unknown":1}"#).is_err());
        assert_eq!(
            serde_json::from_str::<ConversationMode>(r#""business""#).unwrap(),
            ConversationMode::Business
        );
    }
}
