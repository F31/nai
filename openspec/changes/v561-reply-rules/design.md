## 决策与取舍

### 规则承载在 ConversationPreferences 扩展，而非新设置对象

互动偏好已有 CAS 持久化与 UI 加载链（`configure_conversation`）。回复规则与其同属
「自动回复怎么说话」一族，扩展字段（`#[serde(default)]` 向后兼容）避免第二份设置的状态同步。
字段与界线上限：`rules ≤480 字符`、`blocked_words ≤64 条且每条 ≤32 字符`、
`max_reply_chars 16..=96`、`refusal ≤96 字符`、`speak_refusal` 开关。

### 三层守门，职责分离

1. 输入预过滤（确定性）：评论命中屏蔽词 → 直接 `skipped`，不消耗模型额度。
2. 生成侧（提示词）：内置合规基线在前且声明不可覆盖；运营者规则以「基线之内补充」语义追加。
3. 输出守门（确定性）：模型 reply 文本超操作员字数上限或命中屏蔽词 → 不播报，记 `needs_human`。
   协议层 96 字硬上限保持不变，操作员上限只能更严。

### 拒答话术复用已确认播报链

`Human` 决策且开启 `speak_refusal` 时，候选答案 = 拒答话术（空则内置默认
「这个话题不方便回应，我们聊点别的。」），按 `conversation=true` 候选入队——避开 FAQ
复核链（话术不是 FAQ 答案），照常经语音槽位播报。clarify 保持静默（现状）。

### 生效时机

规则每次评审前重新读取（`load_conversation_preferences` 已在评审入口调用），改规则即生效，
无需重启互动；persona 变更保持既有的智能审核重置行为。
