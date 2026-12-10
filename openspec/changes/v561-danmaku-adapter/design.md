## 决策

### 适配器独立成模块，事件流客户端只读、解析、分发

`adapter.rs` 只做纯函数映射（信封 → 校验/展示文本/礼物/点赞/直播字段）；`mod.rs` 负责连接、重连、
幂等、代次与分发。读线程不做同步 HTTP，不做语音调用，锁只覆盖 inbox 入队。

### 礼物：settled 才致谢，raw 只展示，不自己合并连击

契约明确 raw(`settled=false`) 是连击过程，`settled=true` 是最终聚合且 `id` 稳定。NAI 直接按 id 去重，
不再实现抖音连击合并（既有 `merge_secs` 仅保留给 HTTP nai_v1 的结算行合并，二者不叠加）。
`data.value` 视为 diamond 等价，不换算货币；`group` 缺失不影响 id 去重。

### 直连能力按 kind 表，而不是全局布尔

`StreamCaps { chat, gift, gift_raw:false, enter, follow, like, subscribe, super_chat }`。
礼物开关门禁读 `caps.gift`（HTTP 模式 caps=None 视为允许）；`gift_raw=false` 由摄取路径保证——
raw 礼物根本不进入待致谢队列，避免「实现方便」重新引入原始致谢。

### 幂等与代次

- `seen_ids`：512 条 / 120s TTL，覆盖重连窗口；重复 id 整条忽略（展示也不重复）。
- `stream_scope=(room, generation)`：generation 前进时撤下旧代次待致谢社交行并标记列表行 `expired`；
  迟到旧代次事件计数后丢弃（`stale_generation`）。非抖音无 generation 时不做代次判定。
- 关注/进房：`seen_viewers` 以 `kind|room/generation|uid(或昵称)` 为键，会话内一次；
  点赞：合并入单一未回应行，计数求和，播放侧窗口/阈值不变。

### 端口发现与重连

每次重连尝试都重读端口文件：`NAI_DANMAKU_EVENT_PORT_FILE`，或 `NAI_DANMAKU_ROOT/logs/.event_port`；
读不到/无效则回退配置端口起 11 个端口的顺延扫描。连接超时 250ms/次、失败固定 3 秒重试；
首行必须是合法 v1 信封（拒绝冒名端口），坏行只丢该行并计数。

### 观测与日志

Inbox 内计数（lines/parsed/connects/parse_errors/duplicate_ids/stale_generation/viewer_duplicate/
raw_gifts/settled_gifts/dropped/filtered/live_updates）经 `Bridge::stats()` 暴露给 UI；
`danmaku-bridge.log` 只追加连接/断开与计数快照，不含昵称、uid、内容。

## 备选与否决

- 复用旧解析兼容两代格式：否决。danmaku v0.4 已删除旧字段，双解析只会掩盖契约偏差。
- 在 NAI 内做连击合并再致谢：否决。与 danmaku 结算不一致，且会重复感谢。
- 引入持久化礼物队列保证不漏：超出本次范围（best-effort 契约），记为风险。

## 迁移

无数据迁移。`inbox.direct` 语义保留为「是否走事件流传输」，致谢门禁改读 `caps`。
