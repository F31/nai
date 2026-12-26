# nai V6.1 夜航工作台与自主直播开发总规格

## Why

[夜航原型](../../../docs/nai-studio-night.html)把节目、导演和弹幕放在同一屏，但示例计时、静态肖像、模拟投票和浏览器存储无法证明实际播出。[V6.1 方案](../../../docs/nai-V6.1-Harness自主直播智能体与数字人平台完整设计方案.md)要求无人发言时能继续讲述、弹幕密集时仍能归位。现有讲述与收件分别推进，缺少统一的时序和播放凭据。

## What Changes

- 用六入口承载准备、直播、复盘三阶段。保留原版 HTML 和夜航版作为独立评审样本。
- 先交付可在 Windows 本机复核的 30 分钟故事电台。选择授权目录、时长和语音路线，随机不重复讲述，句末答疑后续讲，随时可静音。
- 后续加入原创故事与投票、可控记忆、异常收尾、音画同源执行和分级长稳验证。
- 本包定义跨阶段约束和验收顺序。按方案 §16 分包落地，每个实施包先建立独立 OpenSpec 四件套并严格校验，引用本包编号，禁止重复定义同一需求。实施包只写细化增量。

## Capabilities

### New Capabilities
- night-studio-shell — 夜航页面、配置、方案与彩排
- autonomous-live-director — 单一导演、抢占和媒体回执
- studio-program-source — 授权内容、创作与分支
- studio-audience-context — 实时互动、记忆与隔离
- studio-operational-safety — 无人值守、复盘与验证

### Modified Capabilities
- workbench-navigation — 调整工作阶段导航的呈现，保留阶段语义与未保存保护

## Impact

涉及桌面 UI、Rust 宿主、讲述与媒体执行、配置契约和本地存储。详见[设计与页面映射](design.md)、[分阶段任务](tasks.md)。本轮仅提交规格供评审，未切换 [V5.6.1 基线](../../../docs/design.md)，不改变公开输出权限、安装组合和 34 项认证。架构采纳前记录 ADR 并同步基线与 OpenSpec 上下文。
