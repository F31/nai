# persist-story-and-viewer-memory 设计

## Context

`v561_narrative_library.rs` 提供授权内容库 `Checkpoint`，`v561_storytelling_skill.rs` 提供版本化故事分支与已播历史，`v561_live_director.rs` 提供单一播放许可与五态回执，`v561_viewer_memory.rs` 仅维护礼物冷却。P5 在这四者之上补齐跨场持久化与提交前崩溃的可判定归位，不把设备 I/O 或模型调用塞进纯逻辑。

## Goals / Non-Goals

- 目标：I03 七域隔离、同名异人/无 UID/跨房、纠错、遗忘、过期与预取失效、跨场续讲；D03 在待合成、合成未播、首采样后、末采样后提交前注入崩溃，检查清退、部分位置、未知处置与去重事务。
- 非目标：多工作区/多用户、跨机同步、平台外发、模型权重下载、真实 GPU 崩溃演练；不改 34 ACC 与数据库版本。

## Decisions

1. **依赖倒置与单一职责**：`v561_seven_domain_memory.rs` 仅依赖 `MemoryStore`（CAS 保存 + 显式回滚）与虚拟时钟；`v561_playback_checkpoint.rs` 为纯状态机，不持有设备、数据库或网络端口。生产适配器接本地设置存储与导演回执，测试用内存实现。
2. **七域闭世界**：`MemoryDomain` 为 `Work | Session | Audience | Program | Story | Operations | Persona` 七个互斥域；每条记录必须携带域、身份、来源、版本、过期时刻与可用范围（`Decision | Summary | Prefetch | Playback`），检索与预取只接受匹配范围且未过期的最高版本。
3. **身份口径**：观众域键为 `(platform, room, uid)` 三元组，严禁按昵称合并；缺 UID 的事件只写入 `Session` 域的临时上下文，有效期有界，不进入观众长期记忆。
4. **事实不可改写**：已播出事实以只追加 `PlayedFact` 独立保存，与记忆条目分离。纠错（新版本 + 旧版本失效）、遗忘（墓碑）、过期（按 `expires_at_ms`）均不改变已播出事实，但递增 `prefetch_epoch` 并使绑定旧 epoch 的预取在出声前失效。
5. **续讲约束**：跨场续讲游标只接受同一 `(program_id, branch_id)` 下由设备 `Complete` 提交的版本；`Partial`/`Unknown` 不推进游标、禁止自动续播。
6. **崩溃点语义**：`PendingSynthesis` 与 `SynthesizedNotPlayed` 重启后清退且零出声；`AfterFirstSample` 只记 `last_played_sample` 并置 `Partial`、取消预取；`AfterLastSampleBeforeCommit` 无法核实则记 `Unknown`、禁止自动重播或推进并要求显式处置；事务按 `(task_id, epoch)` 去重，重复回执不重复提交。

## Risks / Trade-offs

七域记录需保留墓碑与版本历史，存储量随纠错次数增长；按过期时刻与域清理可控制规模。真实设备崩溃难以自动复现，四类崩溃点先在虚拟时钟与注入状态机中判定，真实断电/强杀留待获准场次，不把注入测试升级为真机验收。

## Migration Plan

不保留兼容层。P5 功能在无播放许可时启用；回退只需断开宿主记忆/恢复命令接线，不删除已持久化记忆与已播事实。
