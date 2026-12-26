# introduce-live-director

## Why

现有 `narration_ready` 把审核与在途请求全部视为播放阻塞，持续来件时逐句讲述拿不到播放器。播放许可与时限阈值散落在桌面工作台多个函数，难以用虚拟时钟验证让位、过载、超时与取消。按 [ADR 0210](../../../docs/adr/0210-v61-night-studio-director.md) 和 [V6.1 §16 P1](../../../docs/nai-V6.1-Harness自主直播智能体与数字人平台完整设计方案.md)，先抽出纯导演与单一许可，不改变界面与执行基线。

## What Changes

- 新增独立导演模块：归一化策略参数、播放许可、单调时钟仲裁与回执状态，不依赖 Tauri、WebView、设备或模型。
- 将「是否有待审内容」与「谁可占用播放器」拆开；连续互动达上限后保护主线，安全控制始终可抢占。
- 桌面讲述与互动入口改为向导演申请许可并回报回执，重复请求幂等、旧 epoch 零出声、迟到结果只记诊断。

## Capabilities

### New Capabilities
- live-director — 单一播放许可、有界插播与回执断点

## Impact

仅改 `apps/workbench-desktop` 的调度与回执接线，以及新增纯 Rust 导演模块与测试；不改协议、数据库、34 ACC 与 [V5.6.1 基线](../../../docs/design.md)。跨阶段约束见 `implement-v61-night-studio`，本包只定义 P1 细化增量。
