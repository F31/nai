# orchestrate-live-interaction

## Why

P1 已抽出纯 `LiveDirector` 单一播放许可，但 `advance_auto_social` 与 `advance_smart_review` 仍各自维护播放占用、冷却与 epoch 判断，未统一向导演申请许可。持续弹幕与自动社交交错时容易绕过主线保护或与逐句讲述争用播放器，且缺少按设备回执归位的统一证据。按 [ADR 0210](../../../docs/adr/0210-v61-night-studio-director.md) 与 [V6.1 §16 P3](../../../docs/nai-V6.1-Harness自主直播智能体与数字人平台完整设计方案.md)，在真实混合场之前先完成互动候选的许可归一。

## What Changes

- 将自动社交与智能回复候选的出声申请统一接入 `LiveDirector`：申请许可、提交回执、撤权与迟到结果按同一状态机处置。
- 保留桥层原有筛选、冷却、礼物结算去重与规则守门；导演只裁决播放器占用，不重复定义业务冷却。
- 明确首版 30 分钟本机混合场的证据门槛：无真实评论时保持待验证，不以单测或桩冒充。

## Capabilities

### New Capabilities
- live-interaction-orchestration — 互动候选统一许可、回执归位与混合场证据门槛

## Impact

仅改 `apps/workbench-desktop` 的互动候选接线、单测与验收记录；不改协议、数据库版本、34 ACC 与 [V5.6.1 基线](../../../docs/design.md)。跨阶段约束见 `implement-v61-night-studio`，本包只定义 P3 细化增量。
