# 2026-12-28 V6.1 P3 真实弹幕桥订阅链与实时互动真机证据（本机 TCP v1 事件注入）

围绕 `introduce-live-director` 2.2（自动社交与回复候选接入导演许可）、`orchestrate-live-interaction` 2.2（真实混合场证据）与总规格 4.1/4.2 相关项，本轮在真实桌面宿主上把**真实弹幕桥订阅链、真实筛选与队列、真实致谢策略修订、真实导演许可、真实 TTS/设备回放与真实静音/接管/停止**整条链路跑通并逐项断言。因本机当前**没有运行 danmaku 采集器**（8796 无监听，`E:/projects/danmaku/logs/.event_port` 为 8796 但进程不在），脚本在回环地址自建 **TCP v1 事件源**，通过宿主既有的 `NAI_DANMAKU_EVENT_PORT_FILE` 端口文件契约把 `v561_danmaku_bridge` 的订阅适配器接到该事件源；其余一切均走真实宿主路径。新增 `scripts/check-v561-p3-bridge-real.mjs`，实跑 **`[p3-bridge] ok`（170/170 检查通过，`failed=[]`）**，耗时 64.1 s。

**边界（必须与真实平台场次区分）**：本轮事件全部是脚本写入回环 TCP 的**合成 v1 信封**，不含任何真实观众或真实房间数据；它不是「真实平台评论」，也不构成 30 分钟真实混合场。因此 `orchestrate-live-interaction` 2.2 与总规格 4.3 仍保持未勾、相关实施包保持活动；`introduce-live-director` 2.2 的「真实混合场证据」措辞下同样继续未勾。本轮不改生产代码、契约、命令名、权限、前端、34 ACC 与 `tests/v561/registry.yaml`；所有实施包与总规格任务状态不变。

## 1. 本轮结果

- 新增 `scripts/check-v561-p3-bridge-real.mjs`（只读驱动真实宿主）：隔离 `--data-root` 启动 `nai-v561-voice-workbench.exe`；启动前用 `v561_confirmed_faq_catalog` 的 `save`+`publish` 发布一条已确认问答（桥未运行时才允许发布）；在 `127.0.0.1` 起事件源（端口 58618 与 63503，均在 8796..8806 扫描窗口之外，使端口文件候选保持决定性），写 `<out>/event_port.txt` 并经 `NAI_DANMAKU_EVENT_PORT_FILE` 传给宿主；新连接由事件源立即发送合法 `LiveStatus` 问候帧（首行必须通过 `check()` 才被采纳）。全程经 WebView2 CDP 在页面内以 `window.__TAURI__.core.invoke` 调 `v561_live_inbox`（`start_voice`/`start_mixed`/`preview_*`/`confirm`/`enable_*`/`disable_*`/`configure_gifts`/`configure_conversation`/`status`）、`v561_live_safety`、`v561_live_stop`、`v561_confirmed_faq_catalog`。
- 正式跑：`[p3-bridge] ok checks=170 failed=0`，`startedAt=2026-12-28T03:26:07.775Z`、`finishedAt=03:27:11.915Z`（`elapsedMs=64140`）。脚本前两次试跑暴露 6 处脚本自身的期望值/匹配错误（`parsed`/`live_updates` 基准键缺失、`chat_repeat` 行匹配到原队列行、`repeated_chat` 基准、`disable_auto_*` 循环断言错误、`live_updates` 期望差一、切模式后被清理的候选行状态预期为 `expired` 而实际为 `received`），已修正脚本期望，**宿主实现未改一行**；同理该脚本第三次运行一次 170/170 通过。
- 覆盖分组（170 项断言）：initial 7、faq 4、start 1、bridge 10、matrix 34、queue 7、reconnect 9、manual 12、policy 11、auto 13、generation 5、portshift 6、mute 9、mixed 5、smart 17、takeover 7、displace 7、stop 6。
- 关键读数：桥以端口文件 endpoint 接入（`stream_port=58618`→切端口 `63503`、`connects 1→2→3`、`reconnecting` 已采样、`caps` 全真且 `gift_raw=false`）；事件矩阵 18 行（17 个可解析信封 + 1 个非法 JSON）对应 `lines+17 / parsed+15 / parse_errors+3 / duplicate_ids+1 / viewer_duplicate+2 / raw_gifts+1 / settled_gifts+1 / filtered+1 / repeated_chat+1 / live_updates+1`、13 行入列且展示文案与状态逐一匹配；队列满 16 后第 17 条普通聊天 `chat_full`（`dropped_chat+1`）；断线重连后 `pending` 清空、`seen` 清空（同内容同 UID 新 id 重新入队），旧社交行回落 `received`；手动 `preview_welcome`/`preview_gift`+`confirm` 经导演许可出声并完播归档为 `welcomed`/`thanked`；致谢与会话偏好修订 `0→1` 且 `REQUIRED/STALE/INVALID` 均按码拒绝；自动欢迎/关注/合并礼物/点赞各有窗口保持与完播；房间 `generation 1→2` 撤销旧社交并拒绝旧代次消息；端口文件改写后桥重读并连到新端口；静音与接管各自打断在飞语音（`SOFTWARE_STOPPED`、`playback_stopped`、`completed=false`）并阻断后续许可；智能审核链路真实产出 `answered`（FAQ）与 `model_fallback`（`LLM_NOT_CONFIGURED` 拒答回退）两条带完整 `ReplyTiming` 的导演许可回复；屏蔽词命中 `rule_blocked` 不出声；队列满时问句驱逐最新普通聊天（`chat_displaced`、`displaced_chat+1`）；`v561_live_stop` 关闭桥、清空列表并把导演 epoch `3→4`。

## 2. 执行条件与命令

- 宿主：`target-windows/build/debug/nai-v561-voice-workbench.exe`（debug，37,844,992 字节，mtime `2026-12-28T00:56:15Z`，SHA-256 `1eab91363735f27e00a5375b4b45efccc2cdb52560cb2150c6c566c347ca37e8`——与 P8 10 分钟基线同一二进制，本轮未改任何 Rust 代码）。
- 构建来源：`gitHead=5591df5440d1d18cd39e0a36de0a6dfc6b166449`，`gitDirty=true`（唯一未跟踪文件为本轮新增的 `scripts/check-v561-p3-bridge-real.mjs`）。`rustc 1.96.0`、Node v22.23.4。
- 环境（同机同 P8 基线）：Windows 11 家庭版 `10.0.26300`、RTX 5090 Laptop GPU（24463 MB，驱动 617.71）、Ultra 9 275HX（24 逻辑核）、32175 MB RAM、WebView2 `Edg/159.0.4402.78`（CDP `/json/version` 采集）。
- TTS：WSL `audiocpp-cosyvoice3.service`，`GET http://127.0.0.1:8080/health` → `{"status":"ok","backend":"cuda","models":1,...}`；纯语音会话配置由宿主在隔离数据根自动生成（`cache/voice-only-tts.json` 指向 `http://127.0.0.1:8080/v1`）。
- 应用设置：隔离数据根初始无 `workbench.text_models`（`trial_semantic_config` 回退 `cache/voice-only-session.json` 无 `llm` 字段）→ 智能问答的真实读数路径为 `LLM_NOT_CONFIGURED`（非模型回复）；桥地址取默认 `{"port":8796}`（订阅模式 `direct=true`）。
- 事件源与端口：`s1` 监听 `58618`（连接 2 次、关闭 2 次、写出 44 行 8,232 B）；`s2` 监听 `63503`（连接 1 次、关闭 1 次、写出 28 行 5,421 B）；端口文件 `<out>/event_port.txt` 先写 `58618`，切端口阶段改写为 `63503`。
- 命令（`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox`）：
  `node scripts/check-v561-p3-bridge-real.mjs --out target-windows/tmp/v61-p3-bridge-real`
- 证据目录（不入版本库）：`target-windows/tmp/v61-p3-bridge-real/` — `result.json`（450,793 B：170 条检查、21 组快照、桥日志全文、跟踪摘要）、`activity.ndjson`（289 行，逐次调用/等待/断言流水）、`event_port.txt`（`63503`）、`exe.stderr.log`（20 行 `voice-check`）、`data/`（隔离数据根，含 `logs/danmaku-bridge.log`）、`webview2-profile/`。

## 3. 分项读数

### 3.1 桥接入、端口文件与日志

- `start_voice` 后 `listening=true, direct=true, voice_mode=true`；桥在 12 s 内采纳端口文件 endpoint：`stream_connected=true, stream_reconnecting=false, stream_port=58618, connects=1`；问候 `LiveStatus` 已路由：`room_live=true, room_name="夜航测试间", lines=1, parsed=1, live_updates=1`。
- `stream_caps = {chat:true, gift:true, gift_raw:false, enter:true, follow:true, like:true, subscribe:true, super_chat:true}`；初始 `smart_review/auto_speak/auto_*/muted/takeover` 全假；`comments=[]`。
- 启动前须 `read→save(expected 0)→publish(expected 1)` 发布问答（`edit_version 0→1→2`、`published_revision=1`）；桥运行中再 `publish(expected 2)` 被 `FAQ_PUBLISH_ACTIVE` 拒绝。
- 桥日志 `data/logs/danmaku-bridge.log`（7 行，epoch 秒）：

```text
1798428369 start: base_port=8796 port_file=Some("E:\\projects\\nai\\target-windows\\tmp\\v61-p3-bridge-real\\event_port.txt")
1798428369 connected port 58618
1798428369 disconnected port 58618: lines=29 parsed=27 parse_errors=3 duplicate_ids=1 stale_generation=0 raw_gifts=1 settled_gifts=1 dropped=1
1798428370 connected port 58618
1798428410 disconnected port 58618: lines=43 parsed=41 parse_errors=3 duplicate_ids=1 stale_generation=1 raw_gifts=1 settled_gifts=4 dropped=1
1798428411 connected port 63503
1798428430 disconnected port 63503: lines=71 parsed=69 parse_errors=3 duplicate_ids=1 stale_generation=1 raw_gifts=1 settled_gifts=4 dropped=1
```

### 3.2 信封矩阵（18 行，含 1 行非法 JSON）

| 项 | 增量/读数 | 断言要点 |
| --- | --- | --- |
| 计数 | `lines+17, parsed+15, parse_errors+3, duplicate_ids+1, viewer_duplicate+2, raw_gifts+1, settled_gifts+1, filtered+1, repeated_chat+1, live_updates+1, dropped+0` | 非法 JSON 只计 `parse_errors`；未知 `kind` 与 `v=2` 计 `lines+parse_errors`；重复 `id` 计 `duplicate_ids` |
| 入列 | 13 行（2 条 `pending` 聊天 + 4 条待审社交 + 6 条展示行 + 1 条 `chat_repeat`） | `chat-1` 与 `chat-2` 为 `pending`，`display.body/kind/nick/uid` 完整 |
| 聊天 | 抖音聊天入队；快手聊天 `filtered` 仅展示；同内容同 UID 新 id → `chat_repeat` 行；同 id 重复丢弃不入列 | `filtered` 行 `display.platform="快手"` |
| 礼物 | `settled=false` 仅展示（`raw_gifts+1`）；`settled=true` 入社交待审（`settled_gifts+1`，`kind="gift", gift_item="小心心", gift_num=2`），展示文案「送出 小心心 × 2（10 钻）」 | 原始/结算礼物分流 |
| 关注/进房 | 首次 → 社交待审（`follow`/`join`）；同 UID 第二次 → `viewer_duplicate`，仅展示 | 访客去重按 `uid` |
| 点赞 | 首条建 `like` 待审行（`count=5`，展示「点赞 × 5」）；第二条合并入待审行并另出展示行「点赞 × 7」 | 合并行无 `kind`，待审行保留原展示计数 |
| 订阅/直播状态 | `Subscribe` 仅展示「开通 粉丝团 × 1」；`LiveStatus` 不建行、更新 `room_live=false, room_name="下一场预告"` | 隐藏类事件只更新房间状态 |

### 3.3 队列上限与问句驱逐

- 先补 10 条普通聊天至 16 条待审（2 聊天 + 10 填充 + 4 社交），第 17 条普通聊天（`溢出消息`）落为 `chat_full`：`dropped+1, dropped_chat+1`，列表行 23→24，待审仍为 16 条（12 条聊天 + 4 条社交）。
- 智能准入启用后（见 §3.10）补测问句驱逐：`start_voice` 切模式清空待审后，一次写入 16 条普通填充 + 1 条问句 `最后一个问题？`，第 16 条填充行成为 `chat_displaced`、问句以 `pending` 入队，`displaced_chat+1`、`dropped_chat/dropped` 均为 0，16 条填充行全部仍在列表中（仅被移出待审）。

### 3.4 断线重连

- 事件源断开会话：轮询在 3 s 内观测到 `stream_connected=false` 且采样序列含 `stream_reconnecting=true`；约 1 s 退避后自动重连到端口文件端口，`connects 1→2`、`stream_port=58618`、`reconnecting=false`；问候帧计 `lines+1, parsed+1, live_updates+1`。
- 断线清理：`主播晚上好`/`填充消息1`/`观众丙` 礼物行由 `pending`/`received` 回落为 `received`（待审队列与已见集合清空），`chat_full` 行保持 `chat_full`；重发同内容同 UID 的新 id `r-chat-1` 重新入队为 `pending`（`repeated_chat` 保持 1，未误判重复）。

### 3.5 手动社交预览与确认（导演单一许可）

- `preview_welcome(手动观众 join)` → `review.welcome=true, comment_id` 对齐、`answer="欢迎手动观众进入直播间！"`、对应行 `candidate`；立即再次 `preview_welcome` 被 `BUSY` 拒绝。
- `confirm(review.id)` 返回时 `voice.busy=true`、行 `speaking`；等待完播后行 `welcomed`、`voice.completed=true, code="COMPLETED"`。
- `preview_gift(送礼观众 星光棒×1)` → `review.gift=true, answer="谢谢送礼观众送来的星光棒！"`；`confirm` 后 `speaking` → `thanked`、`voice.completed=true`。
- 观察：手动预览/确认的 `review_window` 为空，因此这两次完播后 `last_timing` 仍为 `null`（`last_timing` 只对智能审核候选记录，见 §3.10）。

### 3.6 策略修订与校验

- 初始 `gift_revision=0, conversation_revision=0`，`gift_policy` 与 `conversation_preferences` 与默认结构逐字段一致。
- `configure_gifts`：缺 `expectedRevision` → `POLICY_REVISION_REQUIRED`；`expectedRevision=1` → `POLICY_REVISION_STALE`；模板缺 `{礼物}` → `GIFT_POLICY_INVALID`；`expectedRevision=0` 合法保存 → `gift_revision=1` 且回传策略与提交一致（`merge_secs=1, welcome_secs=1, follow_secs=1, like_min=2, like_secs=2`）；再用旧修订 0 重放 → `POLICY_REVISION_STALE`。
- `configure_conversation`：缺修订 → `POLICY_REVISION_REQUIRED`；旧修订 9 → `POLICY_REVISION_STALE`；`max_reply_chars=10` → `CONVERSATION_PREFS_INVALID`；合法保存（`blocked_words=["广告"]`）→ `conversation_revision=1` 且 `speak_refusal=true` 保留。
- 同值重放 `configure_gifts`（当前策略 + `expectedRevision=1`）不递增修订（`gift_revision` 仍 1），并清空待审社交预览（`review=null`，对应行回 `received`）——用于 §3.9 的清理路径。

### 3.7 自动社交（时钟驱动 + 合并窗口）

- 四个开关一次开启后 `auto_gifts/auto_welcome/auto_follow/auto_like` 全真；四类各完成一次真实出声并回写状态，全部 `voice.completed=true`：

| 类型 | 提交 | 窗口保持（+350 ms 采样） | 完播后状态 |
| --- | --- | --- | --- |
| 欢迎 | `EnterRoom 自动观众 u-301` | 行 `received`、`voice` 未忙 | `welcomed` |
| 关注 | `Follow 关注观众 u-302` | （`follow_secs=1`） | `thanked` |
| 合并礼物 | 同帧 `Gift 送礼甲 小心心×2` + `Gift 送礼乙 小心心×1` | 两行均 `received`、`voice` 未忙 | 两行同时 `thanked`，`settled_gifts+2` |
| 点赞 | `Like 点赞甲×1` + `Like 点赞乙×1` | （`like_min=2, like_secs=2`） | 合并行 `thanked` |

- 注：自动路径下候选在 `advance_auto_social` 内同步完成「预览→确认」，系统不暴露中间 `review` 对象，故本轮的合并/模板文案由同一 `social_group_answer` 的**手动**路径（§3.5）与策略持久化回读（§3.6）共同佐证；合并行为由「两行同时 `thanked` + 一次完播」佐证（日志中两次 `Gift` 合并为一次 `thanked` 完播）。
- 关闭四开关后逐项回读均为假。

### 3.8 房间代次切换

- `EnterRoom 跨代观众 u-401`（gen 1）成待审社交；随后 `LiveStatus`（`roomA/generation=2`, `name="第二代直播间"`）被采纳：旧社交待审行立即 `expired`（撤销，不再可致谢），`room_name` 更新、`live_updates+1`。
- 同房旧代次聊天 `旧代消息`（gen 1）被丢弃：`stale_generation+1` 且无入列行；新代次聊天 `新房代消息`（gen 2）正常 `pending` 入队。

### 3.9 端口顺延（改写端口文件）

- 改写 `event_port.txt` 为 `63503` 并断开当前连接：采样到 `reconnecting=true`；桥重读端口文件后连到 `63503`（`stream_port=63503`、`connects 2→3`、事件源 `s2.connections=1`），日志新增 `connected port 63503`；问候帧计 `lines+1, parsed+1`。
- 断线清理生效：`新房代消息` 回落 `received`；经新端口发送 `换端口成功` 正常 `pending` 入队。

### 3.10 静音、混合模式与安全标志

- `preview_welcome(静音测试)` + `confirm`（`voice.busy=true`）后在飞中调用 `v561_live_safety {action:'mute'}` → 回执 `{muted:true, takeover:false, epoch:3}`；该语音被停止：行 `playback_stopped`、`voice={busy:false, completed:false, code:"SOFTWARE_STOPPED"}`（stderr 跟踪 `event=37 completed=false ... SOFTWARE_STOPPED`）。
- 静音下 `preview_welcome(静音拦截)` → 行 `candidate`，`confirm` 被 `BUSY` 拒绝（导演 `can_grant` 拒绝并映射为 `BUSY`），行保持 `candidate`；随后同值 `configure_gifts` 清理待审预览，行回 `received`、修订不变。
- `start_mixed` 切到混合模式：桥保持同一连接（`connects` 仍 3、`stream_port=63503`），`voice_mode/conversation/mixed=true`，待审聊天行 `换端口成功` 变为 `expired`；安全标志跨模式保留（`muted=true, takeover=false`）。
- `enable_smart` 清除安全标志（`muted=false, takeover=false`，`smart_review=true, auto_speak=false`），随后 `enable_auto_speak` 置 `auto_speak=true`。

### 3.11 智能审核：导演许可下的 FAQ 回复与拒答回退

- 同窗两次同问 `有什么节目？`：第一条入队，第二条 `chat_grouped`（`grouped_chat=1`）；智能审核取第一条，FAQ 精确命中 `今晚有夜航故事。`（已发布 revision 1），`dispatch_review` 自动 `confirm` 经导演 `Reply` 许可出声，完播后行 `answered`。
- `ReplyTiming`（stderr `stages=ReplyTiming` 与 `status.last_timing` 一致）：`event_id=39, pending_ms=761, review_ms=0, queue_ms=1, tts_pcm_ms=523, device_ms=1092, terminal_ms=2818`；跟踪 `event=39 completed=true`、`event=39 stages=ReplyTiming ...`。
- 非 FAQ 聊天 `今天天气怎么样`：隔离根未配置文本模型 → `LLM_NOT_CONFIGURED` → 宿主不改判人工，而是按 `speak_refusal=true` 生成 `ModelFallback` 拒答候选并由导演许可播出（默认拒答语 `这个话题不方便回应，我们聊点别的。`），完播后行 `model_fallback`。`event_id=41, pending_ms=1782, review_ms=8, queue_ms=5034, tts_pcm_ms=587, device_ms=1511, terminal_ms=4296`——`queue_ms≈5 s` 正是上一轮 `Reply` 间隔（10 s 保护）与回复间隔门控的真实等待，`event=41 completed=true`、`stages=ReplyTiming` 均已落盘。
- 屏蔽词 `加微信看广告`：智能路径命中 `blocked_words=["广告"]` → 行 `rule_blocked`，`last_timing` 仍为 `event_id=41`，未产生新语音。

### 3.12 接管、抑制自动播报与停止

- `preview_welcome(接管测试)` + `confirm`（`voice.busy=true`）后在飞中调用 `v561_live_safety {action:'takeover'}` → 回执 `{muted:false, takeover:true, epoch:3}`；行 `playback_stopped`、`voice={busy:false, completed:false, code:"SOFTWARE_STOPPED"}`（跟踪 `event=43 completed=false`），`auto_speak=false`、`muted=false`。
- 接管下再 `confirm` 仍 `BUSY`（行回 `received` 后清理）；新聊天 `还能回复吗` 只被智能审核暂存为候选（`queued_review/candidate`），1.2 s 后复核 `voice` 未忙且 `last_timing` 仍为 `event_id=41`（接管未解除前不自动出声）。
- `start_voice` 切回纯语音：待审队列清空（上一步被暂存的候选行回落 `received`，列表中无 `pending/candidate/queued_review` 残留），`enable_smart` 清除接管标志并重新武装准入（`auto_speak=false`），随后完成 §3.3 的问句驱逐验证。
- `v561_live_stop`：700 ms 后回读 `listening=false, direct=false, stream_connected=false, stream_reconnecting=false, stream_port=null, comments=0, review=null, narration=null, voice_mode=false`，`smart_review/auto_speak/auto_*` 全假；事件源观测到对端关闭（`s2.closed=1`）；桥日志新增 `disconnected port 63503: lines=71 parsed=69 ...`；停后再调 `v561_live_safety{mute}` 得 `epoch=4`（停前接管回执为 3），确认停止使导演 epoch +1、旧许可全部失效。

### 3.13 宿主调试跟踪（`NAI_TRACE_VOICE=1`，`exe.stderr.log` 共 20 行）

- 8 次完播（每句 2 行：`settle busy=false completed=true code=COMPLETED kind=4 ... state=Complete settled=Complete` + `completed=true ... code=COMPLETED`，`played==samples`）：样本量 58,297 / 108,236 / 50,662 / 119,661 / 49,760 / 172,966 / 41,163 / 66,613，合计 **667,358 样本 ≈ 27.81 s @24 kHz**；`settle` 行事件号为许可号（1,2,3,4,5,6,8,9），`completed`/`stages` 行事件为评论行号（26,27,28,29,30,32,39,41）。
- 2 次被撤权打断：`event=37 completed=false ... SOFTWARE_STOPPED`（静音）、`event=43 completed=false ... SOFTWARE_STOPPED`（接管）。
- 2 条 `stages=ReplyTiming`（事件 39、41，明细见 §3.11）。
- 无 `NAI_STREAM_*`、无 panic、无其他 stderr 行；`activity.ndjson` 记录全部调用/等待/断言时间线。

## 4. 与实施包/总规格的对应与仍缺项

- **`introduce-live-director` 2.2**：自动社交与回复候选经单一导演许可、设备回执 `Complete` 归位、撤权（静音/接管/停止）与旧 epoch 拒绝均已在真实宿主上取得读数（§3.5、§3.7、§3.10–§3.12）。但任务文本要求「真实混合场证据」且该场需与真实讲述主线同场（句末插播、归位），本轮无讲述主线与真实评论，**保持未勾**。
- **`orchestrate-live-interaction` 2.2**：30 分钟真实混合场（随机讲述、真实评论、句末插播、设备完播、准确归位、停止与复盘）未做；本轮事件为合成注入，**保持未勾、包保持活动**（规格明示「无真实评论时保持待验证，不勾选归档」）。
- **`bind-director-to-avatar` 2.3**：本轮未启用数字人（`avatar_auto=false`），未覆盖真实插播/归位/静音/画面丢失的帧序列与时钟；**保持未勾**。
- **总规格 4.1（I01–02 接入真实桥和筛选）**：本轮在真实桥订阅路径覆盖了端口文件接入、端口顺延/切端口、断线重连、切房（`generation` 变化撤销旧社交）、礼物结算去重（raw 仅展示 / settled 才能致谢）、欢迎/关注/点赞合并窗口、冷场队列上限 16、问句驱逐与屏蔽词/重放去重。**未覆盖**：真实平台房间。~~`remember_gifters` 的 10 分钟欢迎冷却持久化（`refresh_gift_memory` 仅对 `direct=false` 的 HTTP 入站桥生效，订阅路径直接返回）、HTTP 入站 `/api/events` 路径（ACC-V561-LIVE-03 的 `simulated` 环境）~~ → **勘误（2026-12-28 后续）**：HTTP 入站（`POST /api/danmaku`，`direct=false`）与 `remember_gifters` 哈希记忆及优先欢迎已在 [P3 HTTP 入站与送礼记忆欢迎真机证据](2026-12-28-v61-p3-bridge-http-real.md) 覆盖（`[p3-http] ok 131`）；但实测宿主**不存在 10 分钟欢迎冷却**（同 UID 11 s 后再进房仍被接受并可预览欢迎），且路由仅 `/api/danmaku`（`/api/events` 返回 400，ACC-V561-LIVE-03 文字待评审），`remember_gifters` 对订阅路径仍不生效。总规格按整包验收，任务保持未勾。
- **总规格 4.2**：已取得「无 FAQ 聊天→`LLM_NOT_CONFIGURED`→拒答回退出声」「屏蔽词拦截」「静音/接管撤权」的真实读数；未覆盖业务缺依据、人工例外超时、迟到回复、撤权恢复后的权限重排与试算台路径。任务保持未勾。
- **总规格 4.3 / 5.x / 8.x / 9.x**：未做；本轮不改 34 ACC（仍 2 passed / 1 blocked / 31 pending）与 `tests/v561/registry.yaml`。

## 5. 下一步

- 真实平台场次（30 分钟混合）仍需：① 本机启动 `E:/projects/danmaku` 采集器（或获准的数据源）使 8796 有真实订阅流；② 授权可用文本模型（P4 记录的推理模型 `agnes-2.5-flash` 1024 输出上限截断问题仍在，或改配非推理模型）；③ 与讲述主线同场，记录句末插播/归位/复盘。
- 若需补 4.1 的欢迎冷却与 HTTP 入站项，需要另做一次 `configure_address` 指向本机 HTTP 端口、以 `/api/events` 入站驱动的真机脚本（`direct=false` 路径），并核对 `remember_gifters` 持久化与 10 分钟冷却。→ **勘误（2026-12-28 后续）**：该脚本已落地为 `scripts/check-v561-p3-bridge-http-real.mjs` 并实跑 `[p3-http] ok 131`（真实路由为 `POST /api/danmaku`，`/api/events` 不存在，故以 `/api/danmaku` 驱动），已完成 `remember_gifters` 持久化与优先/合并欢迎验证；**10 分钟冷却在宿主中不存在，同 UID 11 s 后再进房仍被接受并欢迎**，是否新增冷却需评审实现，见 [P3 HTTP 入站与送礼记忆欢迎真机证据](2026-12-28-v61-p3-bridge-http-real.md)。

## 6. 验证门控读数

| 检查 | 结果 |
| --- | --- |
| 桌面串行 Rust 单测（`--bin nai-v561-voice-workbench -- --test-threads=1`） | **171 passed / 0 failed / 6 ignored**（20.73s） |
| 桌面 clippy（`--all-targets -- -D warnings`） | 通过（`Finished dev` 2.42s） |
| host `cargo test -p nai-workbench-host --lib` | **21 passed / 0 failed**（0.66s） |
| `node --test tests/v561/*.test.cjs` | **54 passed / 0 failed**（13.85s） |
| `cargo xtask schema --check` | 无漂移（35 capabilities：3 frozen / 32 draft；327 protobuf messages） |
| `cargo xtask check --secrets` | **4084 文件 0 诊断** |
| `./node_modules/.bin/openspec validate --all --strict --no-interactive` | **206 passed / 0 failed** |
| `node scripts/check-v561-registry.mjs` | 34 ACC，2 passed / 1 blocked / 31 pending（未改） |
| `git diff --check` | CLEAN |
| 双宿主走查 / 视口 | 本轮未改前端，沿用 **32/32 clean**、**36/36 场景 90/90 断言**（上轮读数） |

- 本轮仅新增 JS 脚本与 Markdown 报告，未改任何 Rust/TS 生产代码、契约、权限或 34 ACC；门控为提交前复跑核对。
- 说明：批量门控脚本首次执行 schema 项时未注入 rustup 工具链 PATH 与 `RUSTUP_HOME`，`rustfmt` 代理不可用导致 `CosyVoice DTO rustfmt failed`；补齐 `PATH` 与 `RUSTUP_HOME` 后原样复跑 `cargo xtask schema --check` 通过（35/327 无漂移），确认非仓库漂移。

## 7. 提交与 CI

- 功能+证据提交 `79ad1c7`（`test(v61): add P3 real-host danmaku-bridge subscription and interaction evidence`，2 文件 +1264 −0，含新增 `scripts/check-v561-p3-bridge-real.mjs` 与本报告）已推送 `5591df5..79ad1c7`（40 位 `79ad1c73cb4c6eab2e9e57a59fc23a171db08820`）。
- CI run `52217717471`（workflow `V4.3 foundation and preparation drafts`，attempt 1）**`completed/success`**：Ubuntu `03:33:29Z→03:44:30Z`、Windows `03:33:29Z→04:07:00Z`，两个 job 各 22 步且 `BAD []`；step 12「Workbench engineering scope」双平台 success（Ubuntu `03:34:55Z→03:43:03Z` / Windows `03:35:30Z→03:55:26Z`）。稀疏观测：`03:33:32Z` 首见 run 为 `in_progress`，`03:35:24/03:39:27/03:43:30/03:51:38/03:59:45/04:03:49` 均 `in_progress`，`03:47:34/03:55:41` 两次匿名 GitHub API 配额提示（不判态），`04:07:53Z` 读到 `completed/success`（`updated_at=04:07:01Z`），`04:08:21Z` 核对 jobs 与步骤。
- 本回填为 docs-only 提交，与功能/证据提交分开陈述；回填提交的 CI 观测见提交后的单次查询记录（不宣称完成态）。
