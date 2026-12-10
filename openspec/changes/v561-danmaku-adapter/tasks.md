## 交付顺序

- [x] 1. adapter：v1 信封解析/校验、展示文本、礼物/点赞/直播字段提取与单元测试。
- [x] 2. 摄取：Chat/进房/关注/点赞入既有管线；settled 礼物走社交队列；raw 只展示；
  幂等 id、generation 撤旧、会话限流；队列满计数。
- [x] 3. 连接：端口文件发现（env）、顺延回退、坏行续读、统计与可选日志；`Bridge::stats/caps/room`。
- [x] 4. bin/UI：礼物开关改读能力表（直连可用）、视图暴露统计与直播间状态、UI 文案与展示。
- [x] 5. 验证：Windows bin 串行 73 项通过；实机 12s 事件流采样为 v1 信封；桌面 bin
  clippy(-D warnings) 通过；前端 typecheck/测试/Windows 侧 UI 构建通过；exe 已重建（22:19）。
- [ ] 6. 账本（plan/report）——已完成；真机点验（真实结算礼物、端口顺延、UI 统计）后归档。
