# orchestrate-live-interaction 设计

## Context

`advance_auto_social`、`dispatch_review` 与 `advance_smart_review` 目前以 `voice_busy()`、冷却时间戳、`smart_epoch` 与 `spoken_admission_open` 各自判断是否可出声。`v561_live_director.rs` 已提供 `can_grant` / `commit_grant` / `settle` 与五态回执，P1 仅接入逐句讲述。本包完成互动候选侧的接线归一。

## Goals / Non-Goals

- 目标：互动候选统一走导演许可与回执；桥筛选、礼物结算去重与冷却维持单一落点；用虚拟时钟与既有桌面回归验证争用、保护、撤权与归位。
- 非目标：夜航 16 页 UI、内容创作、跨场记忆、平台外发、FlashHead 视频接入；不改协议、数据库版本与 34 ACC。

## Decisions

1. **依赖方向**：宿主 `Live` 将 `LiveDirector` 作为唯一播放仲裁端口；候选选择器调用导演许可，导演不感知桥、模型或设备。
2. **职责切分**：礼物结算、欢迎冷却、回复间隔与规则守门留在 `v561_danmaku_bridge` 与 `v561_reply_rules`；导演只裁决播放器占用、主线保护与撤权，避免一事两处定义。
3. **回执闭环**：候选播放启动成功后 `commit_grant`，设备事件经 `settle_voice` 统一映射 `PlaybackState`；`Complete` 才提交 disposition 与记忆，`Partial` / `Unknown` 只记诊断。
4. **证据边界**：30 分钟真实混合场由操作员同场评论触发；采集链活跃但无约定评论时按空窗记录，保持待验证。

## Risks / Trade-offs

现有自动社交与审核测试直接断言局部队列和冷却状态。接线后需保留这些业务断言，仅在出声申请处增加导演许可判据，不放宽安全或重复检查冷却。

## Migration Plan

不保留兼容层。接线在空闲且无有效许可时生效；回退只需还原候选函数的许可申请调用，不动桥状态、数据库或协议。
