# introduce-live-director 设计

## Context

`apps/workbench-desktop/src/bin/v561_voice_workbench.rs` 的 `narration_ready` 以 `queued_reviews.is_empty()` 等条件阻塞讲述，`advance_auto_social`、`dispatch_review`、`pump_ready_voice`、`advance_smart_review` 各自重复判断播放占用。按 [ADR 0210](../../../docs/adr/0210-v61-night-studio-director.md)，本包只重构调度仲裁，不动 UI 与外部协议。

## Goals / Non-Goals

- 目标：纯 Rust 导演状态机 + 归一化策略与回执；单一许可接入现有逐句讲述与自动社交；虚拟时钟覆盖让位、过载、超时与取消。
- 非目标：夜航 16 页 UI、内容库、创作、记忆、平台外发、FlashHead 视频接入；不更改 34 ACC、schemas 与数据库版本。

## Decisions

1. **模块边界**：新增 `apps/workbench-desktop/src/bin/v561_live_director.rs`，由主 bin 以 `mod` 声明，与 `v561_gift_thanks.rs`、`v561_viewer_memory.rs` 同构。`LiveDirector` 仅持有纯数据与单调 `Duration` 时钟，不引用 Tauri、设备句柄或模型客户端。
2. **端口与适配器**：导演输出 `DirectorDecision`（动作、许可 ID、截止、原因）；宿主 `Live` 负责装配 `nai_workbench_host::v561_live` 许可、`v561_audition::Controller` 与 `v561_narration`。依赖方向为宿主 → 导演，导演不反向依赖宿主。
3. **归一化策略**：`DirectorPolicy` 单源定义输入上限 256、待审 8、待播 4、预取 1、回复间隔 10s、连续互动 3 次或 60s、主线保护 30s、评论/欢迎过期 45s/30s、社交合并 6s。替换散落的局部常量。
4. **回执状态**：`PlaybackState` 归一为 `Submitted / Playing / Partial / Complete / Unknown`；仅 `Complete` 推进内容游标与去重记录，`Partial` 记录 `last_played_sample`，`Unknown` 禁止自动推进。
5. **接线范围**：`narration_ready` 改为查询导演是否可向主线发放许可（取消对 `queued_reviews.is_empty()` 的永久依赖，改由连续互动保护窗口约束）；`advance_narration` 在启动与结算时申报许可与回执；自动社交候选同样经导演仲裁。

## Risks / Trade-offs

现有 `narration_waits_for_replies_audit_and_device` 断言排队评论非空即永久阻塞主线，与新判据冲突；按新规格改为「保护期内排队阻断、窗口耗尽后主线可推进」，这是收紧饥饿边界而非放宽安全约束。所有既有设备取消、epoch、租约与公共输出守门保持不变。

## Migration Plan

不保留兼容层。导演作为独立模块编译进当前桌面 bin，切换在空闲且无有效许可时生效；回退只需还原 `narration_ready`/`advance_narration` 的接线，不触碰数据库或协议。
