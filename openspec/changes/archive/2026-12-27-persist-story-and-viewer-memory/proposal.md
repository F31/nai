# persist-story-and-viewer-memory

## Why

P2 已建立授权内容库断点，P3 已归一互动播放许可，P4 已建立版本化故事技能与点题投票，但 [V6.1 I03](../../implement-v61-night-studio/specs/studio-audience-context/spec.md) 的七域记忆与 [V6.1 D03](../../implement-v61-night-studio/specs/autonomous-live-director/spec.md) 的提交前崩溃处置尚无实现。缺身份隔离会按昵称合并同名观众；记忆纠错或遗忘后旧预取仍可能被播出；最后采样后提交前崩溃时若自动重播会制造双播或把未知当成完播。按 [ADR 0210](../../../../docs/adr/0210-v61-night-studio-director.md) 与总规格 P5，先建立纯逻辑七域记忆与崩溃断点状态机，再接入宿主与 UI04。

## What Changes

- 新增纯 Rust 七域记忆模块：严格隔离工作、会话、观众、节目、剧情、运营、人设七域，记录来源、版本、期限与可用范围，CAS 持久化与显式回滚。
- 观众按 `(platform, room, uid)` 隔离；无 UID 事件只进入临时上下文，禁止昵称合并；跨场续讲仅从已提交 `Complete` 的游标恢复。
- 纠错以新版本生效、遗忘与过期使后续检索/摘要/预取不再引用失效内容并递增 `prefetch_epoch`；已发生播出事实只追加、不改写。
- 新增纯 Rust 播放断点与崩溃注入状态机：覆盖待合成、合成未播、首采样后、末采样后提交前四类崩溃点，清退、部分位置、未知处置留痕与按任务去重事务。
- UI04 增加「记忆」面板，展示七域条目、跨场游标、预取失效与崩溃恢复状态；未授权/未知项显式禁用自动续播。

## Capabilities

### New Capabilities
- seven-domain-memory — 七域隔离、身份与可用范围、跨场续讲、纠错遗忘与预取失效
- playback-checkpoint-recovery — D03 崩溃点注入、五态归位、部分位置与去重事务

## Impact

仅改 `apps/workbench-desktop` 的记忆与断点模块、宿主命令与设置、UI04 面板及验收记录；不改协议、数据库版本、34 ACC 与 [V5.6.1 基线](../../../../docs/design.md)。跨阶段约束见 `implement-v61-night-studio`，本包只定义 P5 细化增量。
