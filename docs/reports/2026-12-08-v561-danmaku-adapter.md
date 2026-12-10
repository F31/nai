# 2026-12-08 danmaku v0.4 通用事件流消费适配（v561-danmaku-adapter）

## 背景

danmaku 发布 v0.4.0：事件流改为通用契约（统一信封 `v/id/ts/platform/kind/room/actor/data/settled/body`），
danmaku 侧不再包含任何 NAI 专用协议。NAI 旧直连解析按 `event.Chat` 等旧形状取字段，礼物只认
HTTP nai_v1 结算，且单一 `direct` 布尔同时控制礼物与关注/进房/点赞，无法按事件类型表达能力。

## 实现

OpenSpec change `v561-danmaku-adapter`（validate --strict 通过；真机点验后归档）。

- **适配器模块** `src/bin/v561_danmaku_bridge/adapter.rs`：解析/校验 v1 信封；按 kind 生成展示文本
  （`body` 仅作展示，不反解析业务字段）；提取 Gift（item/count/value/group）、Like（count）、
  LiveStatus（live/name）。字段转换全部在 NAI 侧，未向 danmaku 回写任何结构。
- **摄取**：Chat 进评论队列；`Gift settled=true` 映射为既有社交礼物行（event_id=danmaku `id`、
  room/generation、昵称、uid、礼物名、数量、归一化 diamond 价值、分组）；`settled=false` 只展示不感谢；
  EnterRoom/Follow/Like 进社交行（关注/进房会话内同一用户一次，点赞聚合单行）；Subscribe/SuperChat/
  EndLive 展示；LiveStatus 只更新房间状态；未知 kind 丢弃并计数。
- **幂等与代次**：`id` 去重（512 条 / 120s）；同房间 generation 前进时撤下旧代次待致谢社交行并拒绝
  迟到旧代次结算礼物；连接断开沿用既有清场，旧候选项不可再审核。
- **直连能力**：`StreamCaps`（chat/结算礼物/enter/follow/like 可用，raw gift 恒 false）取代单一布尔
  作为礼物开关门禁；礼物自动感谢在事件流模式放开，仅结算事件可感谢。
- **端口与重连**：每次重连重读 `logs/.event_port`（`NAI_DANMAKU_EVENT_PORT_FILE` 或
  `NAI_DANMAKU_ROOT`），失败回退配置端口起 11 端口的顺延扫描；首行必须是合法信封（拒绝冒名端口）；
  坏行只丢该行并计数；断开后 3 秒退避重连。
- **可观测性**：Inbox 计数（lines/parsed/connects/parse_errors/duplicate_ids/stale_generation/
  viewer_duplicate/raw_gifts/settled_gifts/dropped（按 chat/social 分类）/filtered/live_updates）经视图暴露；
  `<数据根>/logs/danmaku-bridge.log` 只记连接/断开与计数（不含昵称、uid、内容）。
- **UI**：礼物自动感谢开关不再因直连置灰（标注「仅结算」）；显示事件流统计行与直播间开播状态。

## 关键映射

| danmaku v1 | NAI |
| --- | --- |
| `kind=Chat`, `data.content`, `actor.nick/uid` | 评论 `Payload`（仅抖音进回复管线，其他平台仅展示） |
| `kind=Gift`, `settled=true`, `data.item/count/value/group`, `room.id/generation` | 社交礼物行（`event_id=id`，value/group 保留） |
| `kind=Gift`, `settled=false` | 仅展示行（连击过程，不感谢） |
| `kind=EnterRoom/Follow` | `SocialKind::Join/Follow`，会话内同一用户一次 |
| `kind=Like`, `data.count` | 合并入未回应点赞行，计数求和 |
| `kind=Subscribe/SuperChat/EndLive` | 展示行 |
| `kind=LiveStatus`, `data.live/name` | 房间状态（列表不产生用户行） |

## 验证

- Windows 桌面 bin 串行测试 **73 通过 / 0 失败 / 3 ignored**（删除一条被新用例取代的旧昵称去重用例）。新增：信封解析十类 kind、raw+settled
  仅一次致谢、重复 id 去重、旧代次拒绝与撤旧、关注/进房会话限流与点赞聚合、结算字段映射与
  伪名记忆键、坏行续读、端口文件变更后重连新端口、队列满计数且消费不中断。
- 实机事件流采样（12s）：11 行全部为 v1 信封（9 EnterRoom、1 Chat、1 LiveStatus），字段与适配器
  假设一致（只记录结构，未落观众数据）。
- 前端 typecheck、`@nai/workbench-desktop` 测试（2 项）、Windows 侧 UI 构建通过；exe 已重建（22:19）。
- 清理：`apps/workbench-desktop` 关闭 autobins——`src/bin/` 下的模块文件此前被 cargo 误识别为独立 bin
  （`cargo build` 无 `--bin` 时根本无法编译），现只保留显式声明的 `nai-v561-voice-workbench`；
  删除被新用例取代的旧昵称去重用例与旧去重分支（改由会话内 uid/昵称幂等处理）。
- 桌面 bin（含测试目标）`cargo clippy -- -D warnings` 通过；`scripts/danmaku-sample.mjs` 改为 v1 信封结构采样。
- 无契约/Protobuf/数据库设置结构变更；34 项 ACC 与 V5.6.1 注册表不变。

## 未做 / 风险

- 真机点验：真实结算礼物、实时点赞/关注、端口顺延后重连、UI 统计展示——待操作员在房间里确认后归档。
- 事件流为 best-effort（无回放/无 ACK），断线期间可能漏结算礼物；不承诺「礼物感谢零漏」，
  若业务要求零漏需持久化队列或 danmaku 提供重放，超出本契约。
- 非抖音礼物/关注/进房仍只展示不自动致谢（既有能力边界）。
- 旧格式（`event.Chat` 等）不再解析；如仍在使用 v0.3.x danmaku，事件流将全部计入坏行，
  需升级 danmaku 或临时回退旧构建。2026-12-07 的直连字段核对记录仅对旧格式有效。
