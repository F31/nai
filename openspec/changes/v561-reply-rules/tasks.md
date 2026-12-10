## 交付顺序

- [x] 1. `ConversationPreferences` 扩展（rules/blocked_words/max_reply_chars/refusal/speak_refusal）
  与 normalize 校验；语义层合规基线常量 + `chat_system_prompt` 纯函数 + `chat()` 接线；单元测试。
- [x] 2. bin：输出守门（字数/屏蔽词）、输入预过滤（命中即 skipped）、human→拒答话术候选；
  单元测试。
- [x] 3. UI：弹幕卡右上「回复规则」按钮 + 抽屉弹窗（基线只读 + 规则表单），保存/校验反馈；
  CSS 头部行。
- [x] 4. 验证：Windows 桌面 bin 串行 61 项通过、前端 typecheck/测试/构建；exe 已重建。
- [x] 5. 账本：docs/reports/2026-12-08-v561-reply-rules.md 与 development-plan 已更新；
  真机点验（屏蔽词跳过、守门拒播、拒答话术、抽屉保存）后归档。
