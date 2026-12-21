## Why

Windows 预览第六轮显示，已验证设备时钟可能在首批帧校验期间过期，导致已准备好的本机音频未能启动。

## What Changes

- 将首批帧整理与音画放行分开，只凭当前有效的认证设备观测放行。
- 在音画预览诊断输出中记录帧校验、时钟等待、窗口转换和合并帧。
- 保持现有取消、时钟租约、音画边界及 V5.6.1 单引擎架构。无新增依赖或接口契约变更，34 ACC 不升级。

## Capabilities

### New Capabilities

- `preview-authenticated-admission`: 工作台音画预览的设备时钟准入与时延证据。

### Modified Capabilities

无。
