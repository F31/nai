# 2026-12-28 V6.1 P3 真实宿主 HTTP 入站与送礼记忆欢迎真机证据（`direct=false` 监听桥 / `remember_gifters`）

围绕总规格 4.1（I01–02 接入真实桥和筛选）中订阅桥脚本未覆盖的两条路径，本轮在真实桌面宿主上经 `configure_address` 把桥切到本机回环非 8796 端口，走 `direct=false`、`caps=null` 的 **HTTP 监听桥**（`POST /api/danmaku`），逐项验证请求级校验、聊天与 nai_v1 社交载荷的过滤/去重/范围/过期/容量（16 总 / 8 社交）、`previous_activity` 聚合、`remember_gifters` 开启→结算礼物→`workbench.chat.viewer_gift_memory`（哈希键）固化→已记住送礼者优先且不合并的欢迎→同 UID 再进房探测→重启后配置/修订/记忆保持与优先欢迎复现。新增 `scripts/check-v561-p3-bridge-http-real.mjs`，实跑 **`[p3-http] ok`（131/131 检查通过，`failed=[]`）**，耗时 34.4 s；宿主实现一行未改。

**边界（必须与真实平台场次区分）**：本轮全部载荷为脚本向本机回环 HTTP 端口写入的**合成 JSON**，不含真实观众、真实房间或真实平台评论；它不是 30 分钟混合场。总规格按整包验收，`introduce-live-director` 2.2、`orchestrate-live-interaction` 2.2 等任务**保持未勾、实施包保持活动**；不改 34 ACC 与 `tests/v561/registry.yaml`、不改任何 Rust/TS 生产代码、契约、命令名、权限或前端。

**三条如实记录的差异（详见 §4）**：① 宿主 HTTP 路由为 `POST /api/danmaku`，**没有** `/api/events`（`/api/events` 返回 400 `invalid`），与 ACC-V561-LIVE-03 的 `command` 文字「向 `/api/events` 发送…」不一致；② 宿主当前**不存在** 10 分钟欢迎冷却——同一 UID 进房被欢迎后 11 s 再次进房仍被接受并可预览欢迎（总规格 I01 场景文字为「同一 UID 默认 10 分钟冷却」）；③ HTTP 入站行不带 `display` 展示字段（`display` 仅由订阅适配器 `finish_display` 生成），HTTP 行只含 `content/nick/kind/gift_*` 原始字段。

## 1. 本轮结果

- 新增 `scripts/check-v561-p3-bridge-http-real.mjs`（只读驱动真实宿主）：隔离 `--data-root` 启动 `nai-v561-voice-workbench.exe`，经 WebView2 CDP 调 `v561_live_inbox`（`configure_address`/`start_voice`/`enable_auto_welcome`/`disable_auto_welcome`/`configure_conversation`/`configure_gifts`/`preview_welcome`/`status`/`stop`）与 `v561_live_stop`；HTTP 侧用 `node:net` 原始 socket 逐字节控制 `POST /api/danmaku` 的请求行/头/体，用 `node:sqlite`（`DatabaseSync` 只读）轮询宿主 settings 表中 `workbench.chat.viewer_gift_memory` 的落库值；两次启动宿主（L1、L2 共享同一隔离数据根），证据采完后由脚本 `taskkill /T /F` 强杀。
- 正式（定稿）跑：`[p3-http] ok checks=131 failed=0`，`startedAt=2026-12-28T04:36:53.101Z`、`finishedAt=04:37:27.508Z`（`elapsedMs=34407`）。此前 4 次试跑暴露的都是**脚本自身的期望/收尾问题**，逐次修正脚本、宿主未改：run1 在 21 项后因 `rawHttp` 对服务端关闭后的 `ECONNRESET` 直接 `reject` 而失败（改为借等 `finish()` 收尾）；run2 130 项中 5 项失败——行形状断言误用了订阅路径才有的 `display` 字段、`kind_like` 用例多带了未知字段 `count` 导致整包 `invalid`；run3 仅 1 项失败——真实 12 KB 超长体在服务端 400 后关连接时 RST 与响应竞争（改为声明 `Content-Length: 20000` 从头部即被拒，不含未读体、无 RST 竞争）；run4 起 `ok`，另修正元数据 `cooldownProbe.observedSecondsAfterFirstWelcome`（误用完成计数作时间基准）后第 5 次定稿跑 131/131。
- 覆盖分组（131 项断言）：initial 4、address 3、start 4、http 1、protocol 11、chat 21、social 30、capacity 24、memory 8、priority 4、cooldown 3、merge 6、stop 1、restart 11。
- 关键读数：`configure_address` 默认 `http://127.0.0.1:8796`、`configure_address('http://0.0.0.0:18080')` → `BRIDGE_ADDRESS_INVALID`、配到 `http://127.0.0.1:51378`（≠8796）后 `start_voice` 得 `listening=true, direct=false, voice_mode=true`，`stream_connected=false, stream_port=null, stream_caps=null`、`stream_stats` 17 个计数全 0、不写 `danmaku-bridge.log`，运行中再配地址 → `BRIDGE_ADDRESS_ACTIVE`；请求级 11 项全部 400 `{"ok":false,"queued":false,"reason":"invalid"}`；7 条合法聊天入列且 `uid` 隐藏、无 `display`；社交 8 条上限、总队列 16 上限、满后问句仍 `full`（HTTP 路径无问句驱逐与 `chat_full`/`chat_displaced` 行）；`remember_gifters=true` 后结算礼物落库为哈希键（值=礼物 `occurred_at_ms`），已记住送礼者与普通观众同帧入场时先行单独欢迎（两次完播），重启后仍优先；普通新访客两人同窗合并为一次欢迎；同 UID 11 s 后再次进房被接受且可预览欢迎（无 10 分钟冷却）。

## 2. 执行条件与命令

- 宿主：`target-windows/build/debug/nai-v561-voice-workbench.exe`（debug，37,844,992 字节，mtime `2026-12-28T08:56:15+08:00`，SHA-256 `1eab91363735f27e00a5375b4b45efccc2cdb52560cb2150c6c566c347ca37e8`——与 P8 基线、P3 订阅脚本同一二进制，本轮未改任何 Rust 代码）。
- 构建来源：`HEAD=d8b50275719c246587575aa039dfb021e7117bfc`，`gitDirty=true`（唯一未跟踪文件为本轮新增的 `scripts/check-v561-p3-bridge-http-real.mjs`）。Node v22.23.4，`rustc 1.96.0`。
- 环境（同机同前两轮）：Windows 11 家庭版 `10.0.26300`、RTX 5090 Laptop GPU、Ultra 9 275HX、32175 MB RAM、WebView2 `Edg/159.0.4402.78`（CDP `/json/version` 采集）。
- TTS：WSL `audiocpp-cosyvoice3.service`，`GET http://127.0.0.1:8080/health` → `{"status":"ok","backend":"cuda","models":1,...}`。
- 命令（`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox`）：
  `node scripts/check-v561-p3-bridge-http-real.mjs --out target-windows/tmp/v61-p3-bridge-http-real`
- 证据目录（不入版本库）：`target-windows/tmp/v61-p3-bridge-http-real/` — `result.json`（74,107 B：131 条检查、11 组快照、跟踪摘要）、`activity.ndjson`（184 行，调用/等待/断言时间线）、`exe.l1.stderr.log`（6 行）、`exe.l2.stderr.log`（4 行）、`data/`（隔离数据根，含 `settings` sqlite）、`webview2-profile-l1/`、`webview2-profile-l2/`。
- 运行时端口与配置：`httpUrl=http://127.0.0.1:51378`；开启 `remember_gifters=true`（`conversation_revision=1`）与填充模板策略（`merge_secs=1, welcome_secs=1, follow_secs=1, like_min=2, like_secs=2`，`gift_revision=1`）；两轮均开启 `auto_welcome`（`auto_gifts=false`）。

## 3. 分项读数

### 3.1 地址、监听桥形态与日志

- 初始：`address=http://127.0.0.1:8796`、`listening=false, direct=false, stream_caps=null`、默认会话偏好与策略、`conversation_revision=0, gift_revision=0`。
- `configure_address`：`http://0.0.0.0:18080` → `BRIDGE_ADDRESS_INVALID`；`http://127.0.0.1:51378` 保存成功（`listening=false, direct=false`）。
- `start_voice`：`listening=true, direct=false, voice_mode=true`；`stream_connected=false, stream_reconnecting=false, stream_port=null, stream_caps=null, last_stream_event_ms=null, room_live=null, room_name=null`；`stream_stats` 的 `lines/parsed/connects/parse_errors/duplicate_ids/stale_generation/viewer_duplicate/raw_gifts/settled_gifts/dropped/dropped_chat/repeated_chat/grouped_chat/displaced_chat/dropped_social/filtered/live_updates` 全为 0；无行、无 `review`、无 `voice`。
- 运行中再 `configure_address` → `BRIDGE_ADDRESS_ACTIVE`；`data/logs/danmaku-bridge.log` 不存在（HTTP 监听路径不写桥日志）。

### 3.2 请求级校验（`POST /api/danmaku`，11 项全 400 `invalid`）

| 用例 | 发送 | 读数 |
| --- | --- | --- |
| Origin 被拒 | `Origin: https://example.invalid` | 400 `invalid` |
| `/api/events` 被拒 | 请求行 `POST /api/events` | 400 `invalid`（路由仅 `/api/danmaku`） |
| 查询串被拒 | `POST /api/danmaku?x=1` | 400 `invalid` |
| GET 被拒 | `GET /api/danmaku` | 400 `invalid` |
| 类型错被拒 | `Content-Type: text/plain` | 400 `invalid` |
| 缺类型被拒 | 不带 `Content-Type` | 400 `invalid` |
| 分块被拒 | `Transfer-Encoding: chunked`（无 `Content-Length`） | 400 `invalid` |
| 畸形 JSON | 截断的 `{"platform":"抖音","content":` | 400 `invalid` |
| 空体 | `Content-Length: 0` | 400 `invalid` |
| 声明超长体 | 仅头部 `Content-Length: 20000`（>8192） | 400 `invalid` |
| 字段类型错 | `generation:"one"` | 400 `invalid` |

说明：失败响应统一 `400 Bad Request` + `{"ok":false,"queued":false,"reason":"invalid"}`；成功响应为 `200 OK` + `{"ok":true,"queued":<reason=="queued">,"reason":...}`，写毕即关连接（非 keep-alive）。

### 3.3 聊天过滤、去重与范围（21 项，7 条入列）

- 入列 7 条：`HTTP 你好`（网络观众/`h-1`）、`HTTP 你好`（同内容异 UID `h-1b`）、`显式聊天类型`（`kind:"chat"`）、`评论类型`（`kind:"comment"`）、`限×256`、`带房间聊天`（`roomA/generation 1`）、`无房间聊天`。
- 不入列 10 次请求：同 payload 重放 → `duplicate`；`kind:"gift"` → `filtered`；纯空白内容 → `filtered`；257 字 → `filtered`；控制字符（`\u0001`）→ `filtered`；65 字昵称 → `filtered`；仅 `room` 无 `generation` → `filtered`；`generation:0` → `filtered`；房间名带空格 → `filtered`；`roomB` 跨房（与已建立的 `social_scope=roomA/1` 不一致）→ `scope_mismatch`。
- 首行形状：`{"id":1,"content":"HTTP 你好","nick":"网络观众","received_at_ms":…,"expired":false,"state":"pending"}`；`uid` 不出现；7 行均无 `display` 字段（`displays:0`）；`stream_stats` 在 HTTP 入站全程保持全 0（未被订阅计数污染）。

### 3.4 社交载荷（nai_v1）过滤、过期、范围、聚合与容量

- 合法 `join`（`roomA/gen1/event_id=b-join-1`）→ `queued`；同 `event_id` 重放 → `duplicate`。
- 14 项 `filtered`：`version:2`、`source:"other"`、`platform:"快手"`、`room:"room A"`、`event_id:"bad id"`、`generation:0`、`nick:"   "`、`kind:"follow"`、`kind:"like"`、gift `settled:false`、gift 缺 `settled`、缺 `gift_item`、缺 `gift_num`、`gift_num:0`。
- 3 项 `stale`：`occurred_at_ms=now-31000`（≥30 s TTL）、`now+60000`（未来时刻下溢）、`0`（不在 `1..=9e15`）。
- 未知字段 `extra:1` 附加在合法 join 上 → 整包 400 `invalid`（`SocialPayload` 的 `deny_unknown_fields`，回退 `Comment` 也失败）；跨房 `roomB` 社交 → `scope_mismatch`；跨房聊天 → `scope_mismatch`。
- 结算礼物 `b-gift-1`（小心心×2，`gift_value:10, settled:true`，UID `s-1` 与先前 join 同人）→ `queued`；同行 `previous_activity={"comments":0,"joins":1,"gifts":0,"gift_units":0}`；行 `gift_item="小心心", gift_num=2, gift_value=10`，`state="received"`、无 `display`。
- 随后同 UID 的带房间聊天 `带历史聊天` → `queued`，`previous_activity={"comments":0,"joins":1,"gifts":1,"gift_units":2}`；行中 `uid` 不出现。
- `gift_value` 越界：星光棒×99、`gift_value:999999999`（>1 亿）→ `queued`，行 `gift_value` 被丢弃为 `undefined`，`gift_item="星光棒", gift_num=99`、无 `display`。
- 队列容量（`stop`→200 ms→`start_voice` 新桥）：8 条 join 全 `queued`，第 9 条 join → `full`；此时聊天仍 `queued`，再 7 条聊天与先前 1 条共 8 条全 `queued`（8 聊天 + 8 社交 = 16 待审）；第 17 条聊天 → `full`，满队 join → `full`，满队问句「满队问句？」→ `full`（无 `chat_displaced` 驱逐）；`capacity_full` 快照 16 行（8 行社交 `received` + 8 行聊天 `pending`），无 `chat_full`/`chat_displaced` 行，`stream_stats` 仍全 0。

### 3.5 `remember_gifters` 持久化与优先欢迎

- `configure_conversation`（`remember_gifters:true`，`expectedRevision=0`）→ `conversation_revision=1`，回读偏好 `mode="mixed", remember_gifters=true, speak_refusal=true` 保留；`configure_gifts`（填充策略，`expectedRevision=0`）→ `gift_revision=1`。
- 开启前 settings 表无 `workbench.chat.viewer_gift_memory` 行；`start_voice` + `enable_auto_welcome` 后发 `m-gift-r`（gift 小心心×1、`gift_value:5`、`settled:true`、UID `u-remember`、昵称「送礼常客」、`occurred_at_ms=giftAt=1798432616368`）→ `queued`；等待落库后读得单键 `9bbf427cb692f961f4f81f305469a5bd9219670ad7a77b670caa2ab628a45960`（= `SHA-256("nai:viewer-gift:v1\0douyin\0roomA\0u-remember")` 实算核对）→ 值 `1798432616368`（= `occurred_at_ms`，`settings.updated_at=1798432616839`）；`value_json` 原文只含该 64 位十六进制键，不含 `u-remember`/`roomA`/`送礼常客`。
- **优先对**（同帧发 `m-join-r` 送礼常客 `u-remember` 与 `m-join-s` 普通观众 `u-other`，两者均 `queued`）：采样序列 `[received, received, false] → [speaking, received, true] → [welcomed, received, false]`——已记住送礼者**单独先被欢迎**，普通观众此刻未被欢迎；随后两者均 `welcomed`，期间新增完播 2 次（stderr 事件 29、30，`played==samples`），礼物行保持 `received`（欢迎不改写礼物行处置）。
- **冷却探测**：`disable_auto_welcome` 后同 UID `u-remember` 发 `m-join-r2`（距首次入场 11 s）→ `queued`（`cooldownProbe={repeatEventId:"m-join-r2", sameUid:true, queued:true, previewable:true, observedSecondsAfterFirstWelcome:11}`），对新 join 行 `preview_welcome` 成功返回 `review.welcome=true, answer="欢迎送礼常客进入直播间！"`；随后同值 `configure_gifts`（`expectedRevision=1`）清空预览（`review=null`）、`gift_revision` 仍 1。

### 3.6 普通新访客合并欢迎（对照）

- `stop`→200 ms→`start_voice` + `enable_auto_welcome`；同帧发普通甲 `u-plain-1`、普通乙 `u-plain-2` 两条 join 均 `queued`；窗口保持采样（+350 ms 后两行仍 `received` 且 `voice=null`，`welcome_secs=1` 内不出声）；随后一次完播（事件 32）使两行同时 `welcomed`（`[received,received] → [speaking,speaking] → [welcomed,welcomed]`），始终不存在「一个 welcomed 另一个未 welcomed」的时刻；新增完播 1 次。
- `v561_live_stop`：`listening=false, rows=0`（行清空）。

### 3.7 重启（L2）后保持

- 强杀 L1 后以同一隔离数据根重启 L2：`status` 得 `address=http://127.0.0.1:51378`、`listening=false, direct=false`、`remember_gifters=true, conversation_revision=1`、`gift_revision=1` 且策略与填充模板逐字段一致、`gift_revision=1`；settings 表 `viewer_gift_memory` 仍含原键且值不变（1 个键）。
- `start_voice` → `listening=true, direct=false, address` 保持；`enable_auto_welcome` 后发 `r2-join-r`（`u-remember`/送礼常客）与 `r2-join-s`（`u-other-2`/重启陌生观众）：采样 `[received, received, false] → [speaking, received, true] → [welcomed, received, false]`，两者最终 `welcomed`，2 次完播（事件 1、2）；记忆 `value_json` 仍为 1 键且值不变；`stop` 后 `listening=false, rows=0`。

### 3.8 宿主调试跟踪（`NAI_TRACE_VOICE=1`）

- L1 `exe.l1.stderr.log` 6 行、3 次完播：`event=1/29`（`samples=54265`）、`event=2/30`（`67321`）、`event=3/32`（`34025`），合计 155,611 样本 ≈ 6.48 s @24 kHz，全部 `completed=true code=COMPLETED state=Complete settled=Complete`、`played==samples`。
- L2 `exe.l2.stderr.log` 4 行、2 次完播：`event=1`（`54265`）、`event=2`（`61988`），合计 116,253 样本 ≈ 4.84 s，全 `completed=true`、`played==samples`。
- 无 `stages=ReplyTiming`（本脚本走自动欢迎，不经智能审核）、无 `NAI_STREAM_*`、无 panic。

## 4. 与实施包/总规格的对应与差异

- **总规格 4.1 I01「欢迎排序」已取读数部分**：记住历史礼物（哈希键落库）、同窗优先且不合并（已记住送礼者单独先出声）、普通新访客合并问候、重启后保持均已在真实宿主取得读数。**未覆盖/差异**：① 同一 UID「默认 10 分钟冷却」在宿主中不存在可观测实现——同 UID 被欢迎后 11 s 再次进房仍入队且可预览欢迎（`remember_gifters` 的 `GiftMemory` 是 30 天保留+256 位上限的记忆，而非冷却）；② `remember_gifters` 的 `refresh_gift_memory` 仅对 `direct=false` 的 HTTP 桥生效（`bridge.filter(|b| b.running() && !b.direct())`），订阅桥（`direct=true`）不受该设置影响，订阅路径下尚无送礼记忆/优先欢迎读数；③ 总规格「不公开消费历史」在存储层满足（哈希键、行内无 `uid`、文案不提及历史），但行对象内仍向宿主 UI 暴露 `previous_activity` 聚合（数值计数，不含历史文本）。以上均如实记录，未改实现、未改 ACC。
- **总规格 4.1 I02「接入真实桥和筛选」**：HTTP 入站路径的真实请求级校验、聊天/社交过滤去重、30 s TTL 过期、房间+代次范围一致（`social_scope`）、16/8 容量上限、`previous_activity` 聚合已覆盖；**未覆盖**真实平台房间与真实评论。`POST /api/events` 在宿主不存在（仅 `/api/danmaku`），ACC-V561-LIVE-03 的 `command` 文字与实际实现不一致，保持 `pending/simulated` 未改 `tests/v561/registry.yaml`，待评审是否为澄清 ACC 文字（本次未擅改）。
- **`introduce-live-director` 2.2 / `orchestrate-live-interaction` 2.2**：本轮仍无真实混合场（无讲述主线、无真实评论、非 30 分钟），**保持未勾、实施包保持活动**。
- **HTTP 桥与订阅桥的能力差异（既有实现，非本轮引入）**：HTTP 桥 `caps=null`、`stream_stats` 全 0、不写桥日志、`smart_admission` 为 no-op（无问句分组/驱逐）、`suppress` 路径不适用；同时 `enable_auto_welcome`/`enable_auto_gifts` 等仍可用（门控仅拒绝订阅桥 `caps.gift=false` 的情形）。本轮按此真实行为断言。
- **`display` 缺失**：HTTP 入站行无 `display`（平台/展示文案/展示昵称），仅订阅适配器 `finish_display` 写入；本轮 `chat.http_rows_have_no_display` 断言 7/7 行 `display===undefined`，并据此校正了 `chat.row_shape`/`social.join_row`/`social.gift_row`/`social.gift_value_over_cap_dropped` 的期望。对工作台列表展示的影响需评审，未改实现。
- **总规格 4.2 / 4.3 / 5.x / 8.x / 9.x**：未做；34 ACC 保持 2 passed / 1 blocked / 31 pending。

## 5. 下一步

- 真实平台场次（30 分钟混合）仍需：① 本机启动 `E:/projects/danmaku` 采集器（或获准数据源）使 8796 有真实订阅流；② 授权可用文本模型；③ 与讲述主线同场记录句末插播/归位/复盘。
- 待用户决定的评审项：是否把「10 分钟欢迎冷却」「ACC-V561-LIVE-03 的 `/api/events` 措辞」「HTTP 行 `display` 缺失」「`remember_gifters` 仅 HTTP 桥生效」列为实现/规格修订需求；本轮不擅自修改。
- 可选扩展证据：订阅桥下 `remember_gifters` 路径（当前被 `!direct()` 屏蔽，无可观测行为）、智能审核在 HTTP 路径下的行为（`smart_admission` no-op）、多房间切换时 HTTP 社交 `social_scope` 的再建立（当前仅覆盖 `scope_mismatch`）。

## 6. 验证门控读数

| 检查 | 结果 |
| --- | --- |
| 桌面串行 Rust 单测（`--bin nai-v561-voice-workbench -- --test-threads=1`） | **171 passed / 0 failed / 6 ignored**（20.59s） |
| 桌面 clippy（`--all-targets -- -D warnings`） | 通过（`Finished dev` 2.42s） |
| host `cargo test -p nai-workbench-host --lib` | **21 passed / 0 failed**（0.66s） |
| `node --test tests/v561/*.test.cjs` | **54 passed / 0 failed**（12.61s） |
| `cargo xtask schema --check` | 无漂移（35 capabilities：3 frozen / 32 draft；327 protobuf messages） |
| `cargo xtask check --secrets` | **4085 文件 0 诊断**（较上轮 4084 +1，为本轮新增脚本） |
| `./node_modules/.bin/openspec validate --all --strict --no-interactive` | **206 passed / 0 failed** |
| `node scripts/check-v561-registry.mjs` | 34 ACC，2 passed / 1 blocked / 31 pending（未改） |
| `git diff --check` | CLEAN |
| 双宿主走查 / 视口 | 本轮未改前端，沿用 **32/32 clean**、**36/36 场景 90/90 断言**（上轮读数） |

- 本轮仅新增 JS 脚本与 Markdown 报告，未改任何 Rust/TS 生产代码、契约、权限或 34 ACC；门控为提交前复跑核对（批量脚本注入 `RUSTUP_HOME` 与 rustup 工具链 `PATH` 后一次通过，无上轮 `rustfmt` 环境问题）。

## 7. 提交与 CI

- 功能+证据提交 `ed08c91`（`test(v61): add P3 HTTP-ingress and gift-memory real-host evidence`，6 文件 +1023 −13，含新增 `scripts/check-v561-p3-bridge-http-real.mjs`、本报告及开发计划/runbook/工程档案/订阅报告勘误）已推送 `d8b5027..ed08c91`（40 位 `ed08c912cc0749f535aa0e72d30aa85e302f004f`）。
- CI run `52226093712`（workflow `V4.3 foundation and preparation drafts`，attempt 1）**`completed/success`**：Ubuntu `04:42:20Z→04:51:32Z`、Windows `04:42:21Z→05:06:08Z`（run `created_at=04:42:17Z`、`updated_at=05:06:09Z`），两个 job 各 22 步且 `BAD []`；step 12「Workbench engineering scope」双平台 success（Ubuntu `04:43:50Z→04:50:21Z` / Windows `04:43:49Z→04:58:29Z`）。稀疏观测：`04:42:34Z` 查询遇匿名 API 配额提示（不判态），`04:46:48Z` 首见 run `52226093712` 为 `in_progress`，`04:50:51/04:58:58/05:03:02` 均 `in_progress`，`04:54:55Z` 一次配额提示不判态，`05:07:06Z` 读到 `completed/success`（`updated_at=05:06:09Z`），`05:07:18Z` 核对 jobs 与步骤。
- 本回填为 docs-only 提交，与功能/证据提交分开陈述；回填提交的 CI 观测见提交后的单次查询记录（不宣称完成态）。
