## ADDED Requirements

### Requirement: 消费 danmaku v1 通用事件流

适配器 SHALL 消费 danmaku 的本地 TCP JSON Lines 事件流：按行解析统一信封
`v/id/ts/platform/kind/room/actor/data/settled/body`，只接受 `v=1` 与已知 kind；
单行解析失败或校验失败 SHALL 只丢弃该行并计数，不得终止读循环。
适配器 SHALL NOT 修改 danmaku 仓库，也不要求其增加 NAI 专用字段、端口或协议。

#### Scenario: 坏行不影响后续事件

- **WHEN** 事件流中出现一行非法 JSON 或非法信封
- **THEN** 该行被丢弃并计入坏行统计，后续合法事件仍照常处理。

#### Scenario: 展示字段

- **WHEN** 收到 Chat / EnterRoom / Follow / Like / Subscribe / SuperChat / Gift
- **THEN** 列表展示文本 SHALL 由适配器从 `data` 生成或使用 `body`，不反向解析 `body` 取得业务字段。

### Requirement: 礼物只在结算事件致谢

`Gift` 且 `settled=true` 的事件 SHALL 映射到既有社交礼物队列并最多致谢一次；
`Gift` 且 `settled=false` 的连击过程事件 SHALL 只更新展示，不进入待致谢队列。
适配器 SHALL NOT 自行实现连击合并。`data.value` SHALL 按 diamond 等价单位保留，不假设人民币。

#### Scenario: 连击后再结算

- **WHEN** 先收到同一分组的 `settled=false` 礼物，再收到 `settled=true` 聚合事件
- **THEN** 只有聚合事件生成待致谢行，且只感谢一次。

#### Scenario: 结算字段映射

- **WHEN** 收到抖音结算礼物
- **THEN** 待致谢行 SHALL 保留 danmaku `id` 作为 event_id、房间与 generation、昵称、uid、
  礼物名、数量、归一化价值与分组（有则保留）。

### Requirement: 幂等与房间代次

适配器 SHALL 以信封 `id` 去重（有界、带 TTL），重复 id 整条忽略。
房间 generation 前进时 SHALL 撤下旧代次待致谢社交行并拒绝旧代次迟到事件；
generation 缺失（非抖音）时不做代次判定。

#### Scenario: 重复结算事件

- **WHEN** 同一 `id` 的结算礼物被重复投递
- **THEN** 只生成一次待致谢行。

#### Scenario: 旧代次迟到

- **WHEN** 当前 generation 已前进，又收到旧 generation 的结算礼物
- **THEN** 该事件被计数丢弃，不产生致谢。

### Requirement: 直连能力按事件类型

直连能力 SHALL 按 kind 表达：chat、结算礼物、进房、关注、点赞可消费；原始礼物致谢恒不可用；
Subscribe/SuperChat 仅展示；LiveStatus 只更新房间状态，不走致谢。
关注/进房 SHALL 会话内同一用户一次；点赞 SHALL 聚合为单行输出「感谢 N 个赞」，不逐条致谢。

#### Scenario: 礼物开关门禁

- **WHEN** 事件流模式且能力表允许结算礼物
- **THEN** 礼物自动感谢开关可用；原始礼物事件仍不会触发致谢。

### Requirement: 端口发现与重连

重连 SHALL 重新读取 danmaku 的 `logs/.event_port`（`NAI_DANMAKU_EVENT_PORT_FILE` 或
`NAI_DANMAKU_ROOT`），失败回退配置端口起的顺延窗口；读线程不得阻塞语音、HTTP 或 UI 主循环。

#### Scenario: 端口顺延

- **WHEN** danmaku 因端口占用顺延并更新端口文件
- **THEN** 断开后适配器重连到新端口，事件继续入表。

### Requirement: 可观测性

适配器 SHALL 维护并可查询：连接/断开、解析行数、坏行、重复 id、旧代次、原始/结算礼物、
队列丢弃与重连计数；可选追加日志不得包含昵称、uid 或弹幕内容。

#### Scenario: 统计可见

- **WHEN** 事件流处理过重复 id、旧代次与坏行
- **THEN** 统计接口 SHALL 返回对应计数，日志只包含端口与计数。
