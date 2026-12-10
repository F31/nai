## 交付顺序

- [x] 1. bin：讲稿拆分（标点切句、上限合并）、`Narration` 状态与 `narration_ready` 纯判定、
  `advance_narration` 挂入 tick 末尾（social → smart → narration）、close 清退、三处互斥守卫扩展。
- [x] 2. bin：`v561_live_begin_audio` 命令（讲稿播报 + 弹幕桥/互动模式复用 + 智能审核/自动播报、
  桥失败容忍）、`LiveInboxView.narration` 视图字段、build.rs 与 handler 注册、单元测试。
- [x] 3. UI：按钮更名「一键开播」；oneClick 意图 + 准备失败白名单自动降级与提示；voiceOnly
  分支一键开播入口；弹幕区讲稿播报状态/失败呈现。
- [x] 4. 验证：Windows 桌面 bin 串行 59 项通过、前端 typecheck/测试/构建通过（WSL 主 workspace 未受影响面）。
- [x] 5. 重建 exe；docs/development-plan.md 与 docs/reports/2026-12-08-v561-one-click-audio-live.md 账本。
- [ ] 6. 真机点验（CUDA 失败自动降级、讲稿播报与回复穿插、停止清退）后归档。
