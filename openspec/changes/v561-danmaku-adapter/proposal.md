## Why

danmaku 已发布 v0.4.0：事件流改为通用契约（统一信封 `v/id/ts/platform/kind/room/actor/data/settled/body`），
danmaku 侧不再包含任何 NAI 专用协议。NAI 现有直连消费仍按旧形状解析（`event.Chat` / `event.Gift`），
礼物只认 HTTP nai_v1 结算，且用一个全局 `direct` 布尔同时控制礼物与关注/进房/点赞，无法按事件类型表达能力。

## What Changes

- 新增消费端适配器模块 `v561_danmaku_bridge::adapter`：解析 v1 信封、按 kind 校验、生成展示文本、
  提取礼物/点赞/直播状态字段；字段转换全部在 NAI 侧，不向 danmaku 回写任何结构。
- 事件流摄取重写：Chat/EnterRoom/Follow/Like 进入既有 inbox 管线；`Gift settled=true` 映射为既有
  社交礼物行（event_id=danmaku id、room/generation/nick/uid/gift_item/gift_num/gift_value/gift_group）；
  `Gift settled=false` 只做展示，永不致谢；Subscribe/SuperChat/EndLive 展示；LiveStatus 只更新房间状态。
- 幂等与代次：以 `id` 去重（有界 LRU + TTL）；同房间 generation 前进时撤下旧代次待致谢社交行并拒绝
  迟到旧代次事件；关注/进房按「会话内同一用户一次」限流，点赞聚合入单行。
- 直连能力按 kind 表达（`StreamCaps`：gift(settled)/chat/enter/follow/like 可用，raw gift 恒不可用），
  取代单一 `direct` 布尔作为致谢门禁；礼物自动感谢在直连下放开（仅结算事件）。
- 端口发现：重连时重读 danmaku 的 `logs/.event_port`（`NAI_DANMAKU_EVENT_PORT_FILE` 或
  `NAI_DANMAKU_ROOT`），失败回退配置端口起的 11 端口窗口；连接 3 秒退避、坏行只丢该行。
- 可观测性：事件流统计（解析/坏行/去重/旧代次/原始与结算礼物/丢弃/重连），可选追加日志
  `danmaku-bridge.log`（只记计数与端口，不记昵称/uid）。
- UI：礼物自动感谢开关不再因直连置灰；显示事件流统计与直播间开播状态。

## Impact

- 不修改 danmaku 仓库、不新增 NAI 专用字段/端口/协议；不改 Protobuf/OpenAPI/数据库设置结构。
- 新增环境变量：`NAI_DANMAKU_EVENT_PORT_FILE`、`NAI_DANMAKU_ROOT`（可选，用于端口文件发现）。
- 影响面：`v561_danmaku_bridge`（新增 adapter.rs、摄取/连接/统计重写）、桌面 bin（开关门禁/视图）、UI。
- 风险：事件流 best-effort，断线期间可能漏掉结算礼物；不承诺「礼物感谢零漏」。
