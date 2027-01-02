use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    priority_gifts: Vec<String>,
    ordinary: String,
    priority: String,
    #[serde(default = "default_merge_secs")]
    pub merge_secs: u8,
    #[serde(default = "default_merged")]
    merged: String,
    #[serde(default = "default_welcome")]
    welcome: String,
    #[serde(default = "default_merge_secs")]
    pub welcome_secs: u8,
    #[serde(default = "default_follow")]
    follow: String,
    #[serde(default = "default_follow_secs")]
    pub follow_secs: u8,
    #[serde(default = "default_like")]
    like: String,
    #[serde(default = "default_like_min")]
    pub like_min: u32,
    #[serde(default = "default_like_secs")]
    pub like_secs: u8,
}

fn default_merge_secs() -> u8 {
    3
}

fn default_merged() -> String {
    "谢谢大家送来的{礼物}，共{数量}份！".into()
}
fn default_welcome() -> String {
    "欢迎{昵称}进入直播间！".into()
}
fn default_follow() -> String {
    "感谢{昵称}的关注！".into()
}
fn default_follow_secs() -> u8 {
    5
}
fn default_like() -> String {
    "谢谢大家的点赞，已经{数量}个啦，喜欢就点个关注！".into()
}
fn default_like_min() -> u32 {
    20
}
fn default_like_secs() -> u8 {
    20
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            priority_gifts: Vec::new(),
            ordinary: "谢谢{昵称}送来的{礼物}！".into(),
            priority: "{昵称}，谢谢你送来的{礼物}，这份支持我收到了！".into(),
            merge_secs: default_merge_secs(),
            merged: default_merged(),
            welcome: default_welcome(),
            welcome_secs: default_merge_secs(),
            follow: default_follow(),
            follow_secs: default_follow_secs(),
            like: default_like(),
            like_min: default_like_min(),
            like_secs: default_like_secs(),
        }
    }
}

impl Policy {
    pub fn check(&self) -> Result<(), &'static str> {
        // Social rows expire 30 s after the first event; a longer窗口 could
        // never elapse before the row (and its like total) is dropped.
        if self.merge_secs > 10
            || self.welcome_secs > 10
            || self.follow_secs > 25
            || !(1..=25).contains(&self.like_secs)
            || !(1..=100_000).contains(&self.like_min)
            || self.priority_gifts.len() > 16
            || self
                .priority_gifts
                .iter()
                .enumerate()
                .any(|(index, label)| {
                    label.is_empty()
                        || label.trim() != label
                        || label.chars().count() > 32
                        || label.chars().any(char::is_control)
                        || self.priority_gifts[..index].contains(label)
                })
        {
            return Err("GIFT_POLICY_INVALID");
        }
        for template in [&self.ordinary, &self.priority, &self.merged] {
            if template.trim().is_empty()
                || template.chars().count() > 96
                || template.chars().any(char::is_control)
                || !template.contains("{礼物}")
            {
                return Err("GIFT_POLICY_INVALID");
            }
            render(template, "观众", "礼物", "1")?;
        }
        if self.welcome.trim().is_empty()
            || self.welcome.chars().count() > 96
            || self.welcome.chars().any(char::is_control)
            || self.welcome.contains("{礼物}")
        {
            return Err("GIFT_POLICY_INVALID");
        }
        render(&self.welcome, "大家", "", "2")?;
        if self.follow.trim().is_empty()
            || self.follow.chars().count() > 96
            || self.follow.chars().any(char::is_control)
            || self.follow.contains("{礼物}")
        {
            return Err("GIFT_POLICY_INVALID");
        }
        render(&self.follow, "大家", "", "2")?;
        if self.like.trim().is_empty()
            || self.like.chars().count() > 96
            || self.like.chars().any(char::is_control)
            || self.like.contains("{礼物}")
            || !self.like.contains("{数量}")
        {
            return Err("GIFT_POLICY_INVALID");
        }
        render(&self.like, "大家", "", "20")?;
        Ok(())
    }

    pub fn answer(&self, nick: &str, item: &str, units: u32) -> Result<String, &'static str> {
        let template = if self.is_priority(item) {
            &self.priority
        } else {
            &self.ordinary
        };
        render(template, nick, item, &units.to_string())
    }

    pub fn is_priority(&self, item: &str) -> bool {
        self.priority_gifts.iter().any(|name| name == item)
    }

    pub fn group_answer(
        &self,
        events: &[&crate::danmaku_bridge::Comment],
    ) -> Result<String, &'static str> {
        let (nick, item, units) = events
            .first()
            .and_then(|event| event.gift())
            .ok_or("BRIDGE_COMMENT_STALE")?;
        if events.len() == 1 {
            return self.answer(nick, item, units);
        }
        if self.merge_secs == 0 || self.is_priority(item) {
            return Err("LIVE_REVIEW_STALE");
        }
        let mut total = 0u32;
        for event in events {
            let (_, current, quantity) = event.gift().ok_or("BRIDGE_COMMENT_STALE")?;
            if current != item {
                return Err("LIVE_REVIEW_STALE");
            }
            total = total.checked_add(quantity).ok_or("GIFT_POLICY_INVALID")?;
        }
        render(&self.merged, "大家", item, &total.to_string())
    }

    pub fn welcome_answer(
        &self,
        events: &[&crate::danmaku_bridge::Comment],
    ) -> Result<String, &'static str> {
        let first = events
            .first()
            .and_then(|event| event.join())
            .ok_or("BRIDGE_COMMENT_STALE")?;
        if events.iter().any(|event| event.join().is_none()) {
            return Err("LIVE_REVIEW_STALE");
        }
        let nick = if events.len() == 1 { first } else { "大家" };
        render(&self.welcome, nick, "", &events.len().to_string())
    }

    pub fn follow_answer(
        &self,
        events: &[&crate::danmaku_bridge::Comment],
    ) -> Result<String, &'static str> {
        let first = events
            .first()
            .and_then(|event| event.follow())
            .ok_or("BRIDGE_COMMENT_STALE")?;
        if events.iter().any(|event| event.follow().is_none()) {
            return Err("LIVE_REVIEW_STALE");
        }
        let nick = if events.len() == 1 { first } else { "大家" };
        render(&self.follow, nick, "", &events.len().to_string())
    }

    pub fn like_answer(&self, total: u32) -> Result<String, &'static str> {
        render(&self.like, "大家", "", &total.to_string())
    }
}

fn render(template: &str, nick: &str, item: &str, units: &str) -> Result<String, &'static str> {
    let mut output = String::new();
    let mut remaining = template;
    while let Some((literal, after)) = remaining.split_once('{') {
        if literal.contains('}') {
            return Err("GIFT_POLICY_INVALID");
        }
        output.push_str(literal);
        let (field, tail) = after.split_once('}').ok_or("GIFT_POLICY_INVALID")?;
        output.push_str(match field {
            "昵称" => nick,
            "礼物" => item,
            "数量" => units,
            _ => return Err("GIFT_POLICY_INVALID"),
        });
        remaining = tail;
    }
    if remaining.contains('}') {
        return Err("GIFT_POLICY_INVALID");
    }
    output.push_str(remaining);
    if output.chars().count() > 256 {
        return Err("GIFT_POLICY_INVALID");
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_priority_template_without_reinterpreting_event_text() {
        let mut policy = Policy {
            priority_gifts: vec!["鲜花".into()],
            ordinary: "谢谢{礼物}".into(),
            priority: "{昵称}，谢谢{数量}份{礼物}".into(),
            ..Policy::default()
        };
        policy.check().unwrap();
        assert_eq!(
            policy.answer("{数量}", "鲜花", 2).unwrap(),
            "{数量}，谢谢2份鲜花"
        );
        assert_eq!(policy.answer("观众", "星星", 1).unwrap(), "谢谢星星");
        policy.priority = "{未知}{礼物}".into();
        assert!(policy.check().is_err());
    }

    #[test]
    fn follow_and_like_templates_are_validated_and_rendered() {
        let mut policy = Policy::default();
        policy.check().unwrap();
        assert_eq!(policy.follow_secs, 5);
        assert_eq!(policy.like_min, 20);
        assert_eq!(policy.like_secs, 20);
        assert_eq!(
            policy.like_answer(66).unwrap(),
            "谢谢大家的点赞，已经66个啦，喜欢就点个关注！"
        );
        policy.follow = "感谢{礼物}".into();
        assert!(policy.check().is_err());
        policy.follow = "感谢{昵称}".into();
        assert!(policy.check().is_ok());
        policy.like = "谢谢大家".into();
        assert!(policy.check().is_err(), "点赞话术必须包含数量占位");
        policy.like = "已{数量}个赞".into();
        assert!(policy.check().is_ok());
        policy.like_min = 0;
        assert!(policy.check().is_err());
        policy.like_min = 20;
        policy.follow_secs = 26;
        assert!(policy.check().is_err());
        policy.follow_secs = 5;
        policy.like_secs = 26;
        assert!(policy.check().is_err());
        policy.like_secs = 0;
        assert!(policy.check().is_err());
        let legacy: Policy = serde_json::from_str(
            r#"{"priority_gifts":[],"ordinary":"谢谢{礼物}","priority":"感谢{礼物}"}"#,
        )
        .unwrap();
        legacy.check().unwrap();
    }
}
