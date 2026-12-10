# live-console-workflow Specification

## Purpose
TBD - created by archiving change v60-live-console-workflow. Update Purpose after archive.

## Requirements

### Requirement: 按场次组织工作台
工作台 SHALL 提供备播、直播、复盘和设置入口，按当前场次和运行模式显示独立的依赖状态。肖像 SHALL 由直播页管理，通用模型和素材 SHALL 由设置页管理。

#### Scenario: 未配置视频时进入语音彩排
- **WHEN** 本机语音已可用且视频、OBS 或平台房间尚未就绪
- **THEN** 工作台 SHALL 独立显示各状态，保留语音彩排入口，并只在操作员显式开始后创建私有会话。

#### Scenario: 修复依赖并返回备播
- **WHEN** 操作员从缺失项进入对应设置后返回
- **THEN** 工作台 SHALL 恢复同一备播草稿，并重新读取实际依赖状态。

### Requirement: 私有彩排候选和接管
首轮工作台 SHALL 显示人工或演练输入的来源、候选及其依据。只有操作员明确确认当前有效候选时才可请求本机播报。直播页 SHALL 始终提供打断、静音和结束入口，按实际回执显示交付状态。

#### Scenario: 确认本场有效 FAQ
- **WHEN** 操作员确认符合当前场次、代次和期限的已确认 FAQ 候选
- **THEN** 工作台 SHALL 显示本机播报及其结果，只有取得实际设备完播回执才显示已播完。

#### Scenario: 播放中打断或结束
- **WHEN** 操作员打断播报或结束彩排，随后收到取消前请求的迟到回执
- **THEN** 宿主 SHALL 使用既有优先控制撤销当前输出和待处理候选，并拒绝迟到回执推进新会话或恢复已撤销的播报。

### Requirement: 同一请求的阶段观测
工作台 SHALL 对应当前请求显示输入、决策、可观测的 TTS 及视频阶段、设备首样本和终结状态，并区分实测、未知和不适用。

#### Scenario: 视频关闭且设备尚未确认播放
- **WHEN** 语音彩排收到 TTS 首 PCM 但没有配对的设备首样本或完播回执
- **THEN** 视频阶段 SHALL 显示不适用，设备阶段 SHALL 保持未确认，报告仅为已观测阶段计算耗时。
