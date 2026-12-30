# 2026-12-28 V6.1 P3 技能权限（授权/撤权）与人工例外超时真机证据

围绕总规格 4.2（人设、技能权限和策略试算，覆盖无 FAQ 聊天、业务缺依据、注入、撤权、迟到回复与人工例外超时）中此前真机脚本尚未覆盖的两项——**技能权限（授权/撤权）** 与 **人工例外超时**：本轮新增 `scripts/check-v561-p3-permission-real.mjs`，沿用上轮真实文本模型脚本的只读驱动方式（默认数据根 `%LOCALAPPDATA%\nai-v561\nai.db` 仅播种 `workbench.text_models` 一条设置，453 B，`agnes-2.5-flash`），经 WebView2 CDP 驱动真实桌面宿主 `nai-v561-voice-workbench.exe`，在回环 TCP v1 事件源（`NAI_DANMAKU_EVENT_PORT_FILE`）与真实本机 TTS（`http://127.0.0.1:8080`，`backend:cuda`）上取得以下真实路径读数：

- **技能权限——未授权拒绝**：隔离根无授权讲述参考时 `v561_live_begin_library` → `NARRATIVE_REFERENCE_UNAVAILABLE`；`add-reference` 不存在路径同码、`authorized_until_ms` 已过期 → `NARRATIVE_AUTHORIZATION_EXPIRED`；`remove-reference` 未知路径 → `NARRATIVE_REFERENCE_NOT_FOUND`，且全部拒绝后目录状态零残留（`references:0, entries:0, checkpoint:null, history:0`）。故事技能未起题：`generate-paragraph`/`revoke-active` → `STORY_NOT_STARTED`、`revoke-branch` → `STORY_NOT_FOUND`、`play-paragraph` → `STORY_STALE_BRANCH`、`set-config`（min>max）→ `STORY_CONFIG_INVALID`、`fallback`（未归类原因）→ `STORY_FAILURE_UNCLASSIFIED`。互动未起桥：`enable_smart`/`enable_auto_speak`/`preview`/`confirm` → `BRIDGE_DISABLED`、`enable_auto_gifts` → `GIFT_AUTO_UNAVAILABLE`。无人值守未开会话：`open-exception`/`tick` → `SAFETY_SESSION_NOT_RUNNING`。
- **技能权限——授权 → 真实讲述 → 运行时撤权**：`add-reference` 授权两文件目录（`a.txt` 3 句、`b.txt` 2 句）→ `references:1, files:2, entries:2, remaining_in_round:2`，重复授权幂等；`v561_live_begin_library` → 真实 TTS 播讲第一句（`voice_mode:true, listening:true, narration:{position:1,total:3,program:{content_id:"1d68…",round:1}}`、`voice:{busy:true, code:"STARTING"}`，`b.txt` 轮 1 首句被选中）；句首播放中 `remove-reference` → 引用/条目归零、`checkpoint` 置 `pending:true`；该句设备完播（`COMPLETED`、`samples=played=14816`）后 `narration.failure` 置为 **`NARRATIVE_UNAUTHORIZED`**（`commit_sentence` 找不到条目）、不再起播后续句（3 s 轮询 `voice.busy` 恒非 true、`position` 保持 1）；`list` → `checkpoint.unknown:true, pending:false`；此后 `v561_live_begin_library` 被 **`NARRATIVE_UNKNOWN_POSITION`** 拒绝；`clear-unknown` 清空 checkpoint 后再 `begin` 仍因无授权引用 → `NARRATIVE_REFERENCE_UNAVAILABLE`；`inbox stop` 清空收件（`listening:false, voice_mode:false, narration:null`）。
- **人工例外超时（A）——真实模型 `human` 决策 + `speak_refusal:false`**：`configure_conversation` revision 1（`speak_refusal:false`、`max_reply_chars:24`、偏好 `rules` 限 6 字内）→ `start_voice`/`start_mixed`/`enable_smart`/`enable_auto_speak` 在线；候选句 `转人工` 首次模型返回 `LLM_ANSWER_TRUNCATED`（行 `invalid_response`，不播），第二条 `我要找人工客服` 返回 `chat=human` → 行终态 **`needs_human`**、`completed=false`、`last_timing=null`、无 `voice` 行（`speak_refusal:false` 下不播固定拒答）；等待 30 s 评论 TTL 后该行 **`expired:true`** 且 `state` 保持 `needs_human`（实测等待 24,437 ms 时首次读到，因轮询起点在终态后）；对过期行 `preview` → `BRIDGE_COMMENT_STALE`、`confirm` → `LIVE_REVIEW_STALE`；再过 6 s 复核无晚到 `chat=`/`completed=` 行、行仍 `needs_human/expired`、无播报（`voice:null, timing:null`）。
- **人工例外超时（B）——无人值守 `open-exception` 真实墙钟超时**：策略校验 `human_exception_timeout_ms:0` → `SAFETY_POLICY_INVALID`；`begin`（`on_timeout:"end"`、`human_exception_timeout_ms:1200`）→ `running/muted, lease_epoch:1, preflight.blocked:[]`；`arm` → `armed, epoch:2, recovery:"clear"`；`open-exception` → `pending{deadline-opened:1200}`，二次发起 → `SAFETY_EXCEPTION_PENDING`，未到期 `tick` 不清待决；越过后 `tick` → `lifecycle:"ended", output:"muted", last_outcome:{trigger:"human-exception-timeout", action:"end"}, silences:[{cause:"no-response-end", latency_ms:183}], recovery:"required"`，再 `tick` → `SAFETY_SESSION_ENDED`；`begin`（`on_timeout:"skip"`、`human_exception_timeout_ms:800`）→ `epoch:3` 清空旧状态，`arm` → `epoch:4`，`open-exception` 越时 `tick` → 保持 `running/armed`、`last_outcome.action:"skip"`、`silences:0`、`recovery:"clear"`。

定稿脚本连续三次实跑 **`[p3-perm] ok checks=51 failed=0`**（run1 47,966 ms；run2 48,447 ms；run3 52,126 ms，`2026-12-28T07:39:21.686Z→07:40:13.812Z` 为主读数），宿主实现一行未改。

**边界（必须与真实平台场次、真实混合场与数字人场次区分）**：聊天载荷是脚本向本机回环 TCP 事件端口写入的**合成 v1 JSON 事件**，**不是真实平台评论**，**不是 30 分钟真实混合场**，**不是数字人场次**；撤权测试使用的讲述参考是脚本写入隔离目录的两段合成文本（非真实书稿/授权内容）；文本模型是操作员在默认根配置的真实模型（`agnes-2.5-flash`，每次运行有界调用），`human` 决策在真实推理模型上非确定（脚本按 `--attempts 4` 逐条候选记录）；未改任何 Rust/TS 生产代码、契约、命令名、权限清单、`tests/v561/registry.yaml` 或 34 ACC；总规格 4.2 与各实施包按整包验收**保持未勾、包保持活动**。

**如实记录的宿主行为差异与观测（详见 §4）**：① 运行时撤权后，即便当前句已设备完播（`COMPLETED`、`samples=played=14816`），宿主 `commit_program_receipt` 仍因 `NARRATIVE_UNAUTHORIZED` 把 `narration.failure` 置位并 `mark_unknown()`，导致主线后续 `begin_library` 被 `NARRATIVE_UNKNOWN_POSITION` 永久拒绝，必须操作员 `clear-unknown` 且**重新授权引用**后才能恢复；② `begin_program_live` 先解析候选再进 `narration_available`，故 trial 打开且带授权引用时 `begin_library` 的 `TRIAL_ACTIVE` 守卫仍未被本轮覆盖（无授权时先得 `NARRATIVE_REFERENCE_UNAVAILABLE`）；③ `settle … event=` 调试行仍用导演许可 id（本轮 `library` 首句 `event=1 settle …` 与聊天首行 `event=1` 撞号），`completed=true …` 回执行用评论 id；④ 真实推理模型 `human` 决策耗时 3.4 s–5.6 s（本轮 run3 两条：3,385 ms/5,570 ms；okA 单条 3,357 ms；run1 单条约 10.2 s），且首条候选可能截断（run3 `转人工` → `LLM_ANSWER_TRUNCATED`，第 2 条命中），脚本通过依赖「至少一次 `needs_human` + `human`」；⑤ `v561_live_inbox status` 在轮询下仍偶发瞬时 `BUSY`（脚本短重试，不升级为宿主缺陷）；⑥ 上轮记录的「stop 后桥被重开」异常在本轮三次运行均未复现；本轮 `bridge.log` 的两次 `start→connected` 分别对应 `library` 段 `begin_narration` 的首启与 `stop` 后 chat 段有意 `start_voice`，均有命令时序对应。

## 1. 本轮结果

- 新增 `scripts/check-v561-p3-permission-real.mjs`（879 行，只读驱动真实宿主，SHA-256 `339d4f5ef9d0525947bcbb492431b5f3dba935d6c79ec7700419ad6b388da86b`）：每次清空重建 `--out`（默认 `target-windows/tmp/v61-p3-permission-real`）并写入 `<out>/library/{a.txt,b.txt}`；`--smoke` 初始化隔离数据根后只播种 `workbench.text_models` 一条设置（默认 `--model-db` `%LOCALAPPDATA%/nai-v561/nai.db`）；启动隔离 `nai-v561-voice-workbench.exe`（`NAI_TRACE_VOICE=1`、`NAI_DANMAKU_EVENT_PORT_FILE`、独立 WebView2 profile），经 CDP 调用 `v561_narrative_library`（list/add-reference/remove-reference/clear-unknown）、`v561_live_begin_library`、`v561_story_skill`（status/generate-paragraph/revoke-active/revoke-branch/play-paragraph/set-config/fallback）、`v561_unattended_safety`（status/begin/arm/open-exception/tick）、`v561_live_inbox`（status/configure_conversation/start_voice/start_mixed/enable_smart/enable_auto_speak/preview/confirm/stop）、`v561_confirmed_faq_catalog`（read/save/publish）与 `v561_semantic_settings`（read）；`taskkill /PID /T /F` 结束。
- 三次运行结果：run1 `ok checks=51 failed=0 elapsed=47966ms`（`07:37:09.870Z→07:37:57.836Z`，eventPort 51466，未归档）；run2 归档 `target-windows/tmp/v61-p3-perm-okA`（`07:38:25.241Z→07:39:13.688Z`，48,447 ms，port 59643）；run3 归档 `target-windows/tmp/v61-p3-permission-real`（主读数）与 `target-windows/tmp/v61-p3-perm-okB`（`07:39:21.686Z→07:40:13.812Z`，52,126 ms，port 57265）。
- 覆盖分组（51 项断言，按前缀）：env 3、initial 4、model 1、library 15、story 2、interact 1、safety 13、chat 2、live 3、human 7。
- 主读数（run3）：`seeded {bytes:453, active:"agnes-2.5-flash"}`；`exports {stderrBytes:355, traceLines:5, completions:1, settles:1, chatDecisions:["event=1 chat=start","event=1 chat=LLM_ANSWER_TRUNCATED","event=2 chat=start","event=2 chat=human"]}`；`library.revoke_fails_commit waitedMs=2989`；`human` 两尝试：`转人工` → `invalid_response`/`LLM_ANSWER_TRUNCATED`（3,385 ms，不播）、`我要找人工客服` → `needs_human`/`human`（5,570 ms，不播，`timing:null, voice:null`）；过期轮询 `waitedMs=24437`；`human.expired_preview_stale` → `BRIDGE_COMMENT_STALE`（2 ms）、`human.expired_confirm_stale` → `LIVE_REVIEW_STALE`（3 ms）；`human.no_late_auto_review`（`lateTrace:[]`，行仍 `needs_human/expired:true`）；safety `timeout_end_silences` latency **183 ms**（okA 192 ms；run1 探针 201 ms）、`skip` 保 `running/armed, silences:0, recovery:"clear"`。
- 本轮之前 P3 llm 报告 §5 写明的「技能权限（授权/撤权）与人工例外超时需新增宿主会话/技能侧脚本」**已由本轮覆盖**；仍缺：真实 LLM 的 `skip`/`clarify` 正向分支、`speak_refusal:true` 下注入静默路径独立断言、授权撤回后的重新授权恢复闭环、trial 打开且带授权引用时的 `begin_library`、真实平台 30 分钟混合场与数字人 2.3。

## 2. 执行条件与命令

- 宿主：`target-windows/build/debug/nai-v561-voice-workbench.exe`（debug，SHA-256 `1eab91363735f27e00a5375b4b45efccc2cdb52560cb2150c6c566c347ca37e8`——与 P8 基线、P3 各脚本同一二进制，本轮未改任何 Rust/TS 代码）。
- 构建来源：`HEAD=6fc25e4`（`docs(reports): backfill CI success for P3 real text-model evidence`），工作树仅未跟踪新增 `scripts/check-v561-p3-permission-real.mjs`。Node v22.23.4（`node:sqlite` ExperimentalWarning）。
- 环境：Windows 11 家庭版 `10.0.26300`、RTX 5090 Laptop GPU、Ultra 9 275HX、32175 MB RAM、WebView2 `Edg/159.0.4402.78`。
- TTS：`http://127.0.0.1:8080/health` → `{"status":"ok","backend":"cuda","models":1,"ui":true,...}`（本机 audiocpp CosyVoice3 CUDA）。
- 文本模型（从默认根仅播种 `workbench.text_models`，453 B ≤ 8192）：`active="agnes-2.5-flash"`，`base_url="https://apihub.agnes-ai.com/v1"`，`model="agnes-2.5-flash"`，`deadline_ms=15000`，`max_answer_chars=0`，`max_output_tokens=null`（凭据 `credential_cipher`，`read` 视图不含 `api_key_ref`/密文）。
- 命令（`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox`）：
  `node scripts/check-v561-p3-permission-real.mjs --out target-windows/tmp/v61-p3-permission-real --attempts 4`
- 证据目录（不入版本库）：`target-windows/tmp/v61-p3-permission-real/` — `result.json`（21,229 B：51 条检查、11 组快照、`chatDecisions`/`bridgeLog`/`seeded`/`tts`/`exports`）、`activity.ndjson`（277 行）、`exe.stderr.log`（355 B，5 行 `voice-check`）、`library/`、`data/`、`webview2-profile/`；归档 `target-windows/tmp/v61-p3-perm-okA/`、`…-okB/`。
- 运行时配置：FAQ 发布 revision 1 两条（「有什么节目」→「今晚有夜航故事。」；「A款规格」→「A 款容量为 500 毫升。」，`subject:"A款"`、`follow_up:"它能放洗碗机吗"`）；会话偏好 revision 1：`mode:"mixed"`、`persona:"亲切"`、`rules:"回复必须极短，最多 6 个汉字，不要标点以外的符号，不要表情"`、`blocked_words:[]`、`max_reply_chars:24`、`refusal:"这个先不聊，晚点再说。"`、**`speak_refusal:false`**、`remember_gifters:false`；讲述参考目录 `<out>/library/` 两文件（`a.txt`「夜航开始了。今晚风很轻。我们慢慢聊。」3 句、`b.txt`「第二篇开始了。故事继续。」2 句）。

## 3. 分项读数（定稿 run3）

### 3.1 环境、初始态与模型配置（env / initial / model）

- `env.tts_healthy`：`ok/backend=cuda`；`env.smoke_ready`：`WORKBENCH_VOICE_SMOKE_READY: data_root=ok config=ok`；`env.seeded_only_text_model`：`{bytes:453, active:"agnes-2.5-flash", models:["agnes-2.5-flash"]}`。
- `initial.inbox_defaults`：`listening=false, smart=false, rows:0`，`last_timing=null, narration=null, review=null, conversation_revision=0, gift_revision=0`；`initial.library_empty`：`config:{selection:"random_without_replacement", on_exhaustion:"rotate", default_weight:1}, references:[], entries:0, round:1, used_in_round:0, remaining_in_round:0, history:0, checkpoint:null`；`initial.story_empty`：`topic:"", version:0, active_branch:null, branches:[], history_len:0, generator_ready:true, permit_open:true`；`initial.safety_empty`：`lifecycle:null, output:"muted", recovery:"clear", lease_epoch:0, pending_exception:null, outcomes:[], silences:[], preflight:null, policy:null, calls:[]`。
- `model.active_configured`：`active="agnes-2.5-flash"`，模型字段回读同上（本轮不额外做 `test_model`，真实模型调用只在 chat 段）。

### 3.2 未授权/未起题/未起桥/未开会话的拒绝（phase A）

- 讲述库：`v561_live_begin_library` → `NARRATIVE_REFERENCE_UNAVAILABLE`（12 ms）；`add-reference`（不存在的目录）→ `NARRATIVE_REFERENCE_UNAVAILABLE`（5 ms）；`add-reference`（`authorized_until_ms` 已过期）→ `NARRATIVE_AUTHORIZATION_EXPIRED`（6 ms）；`remove-reference`（未登记路径）→ `NARRATIVE_REFERENCE_NOT_FOUND`（5 ms）；`library.no_partial_state`：`list` → `references:0, entries:0, checkpoint:null, history:0`（无部分写入）。
- 故事技能：`generate-paragraph` → `STORY_NOT_STARTED`；`revoke-active` → `STORY_NOT_STARTED`；`revoke-branch` → `STORY_NOT_FOUND`；`play-paragraph` → `STORY_STALE_BRANCH`；`set-config`（`paragraph_min_secs > paragraph_max_secs`）→ `STORY_CONFIG_INVALID`；`fallback`（`reason:"whatever"`）→ `STORY_FAILURE_UNCLASSIFIED`。
- 互动门控：`enable_smart` / `enable_auto_speak` / `preview` / `confirm` → `BRIDGE_DISABLED`；`enable_auto_gifts` → `GIFT_AUTO_UNAVAILABLE`（均未起桥、无 trial）。
- 无人值守安全：`open-exception` / `tick` → `SAFETY_SESSION_NOT_RUNNING`。

### 3.3 授权 → 真实讲述 → 运行时撤权（phase B，15 项）

- `library.authorize`：`add-reference`（`<out>/library`，`authorized_until_ms:null`）→ `references:[{path:"\\\\?\\E:\\…\\v61-p3-permission-real\\library", authorized_until_ms:null, status:null, files:2}], entries:2, remaining_in_round:2, history:0, checkpoint:null`；`library.authorize_idempotent`：再次 `add-reference` 仍 `references:1, entries:2, remaining_in_round:2`。
- `library.narration_started`：`v561_live_begin_library` → `ok`；轮询 `status` 取到 `voice_mode:true, listening:true, narration:{position:1,total:3,failure:null,story:false,program:{content_id:"1d68f178c19c85f2e28db7cbfba2842d",round:1}}, voice:{busy:true,completed:false,code:"STARTING"}`（`b.txt` 轮 1 首句；okA 另选中 `a.txt` `075f117218731a4767b41f0d7166fb54`、`total:2`——随机种子按 `now ^ round` 决定）。
- `library.revoke_removes`：播放中 `remove-reference` → `ok`；`list` → `references:0, entries:0, remaining_in_round:0, used_in_round:0, history:0, checkpoint:{content_id:"1d68…", version:"54-1798443561677-1d68f178c19c85f2", round:1, sentence_index:0, pending:true, unknown:false}`。
- `library.revoke_fails_commit`：等待 2,989 ms 后 `narration.failure === "NARRATIVE_UNAUTHORIZED"`、`position:1, total:3, program.content_id` 不变、`voice:{busy:false, completed:true, code:"COMPLETED"}`（该句设备完播）；`library.revoke_no_further_speech`：随后 3 s 每 300 ms 轮询 `voice.busy` 恒非 true、`position` 恒 1、`failure` 不变（无后续句起播）。
- `library.checkpoint_unknown`：`list` → `references:0, entries:0, checkpoint:{…, sentence_index:0, pending:false, unknown:true}`；`library.unknown_blocks_restart`：`v561_live_begin_library` → `NARRATIVE_UNKNOWN_POSITION`（69 ms）；`library.clear_unknown_denied`：`clear-unknown` → `checkpoint:null`，再 `begin_library` → `NARRATIVE_REFERENCE_UNAVAILABLE`。
- `library.stop_clears_inbox`：`inbox stop` → `listening:false, voice_mode:false, narration:null, comments:[], last_timing:null, voice` 非 busy。

### 3.4 真实模型 `human` 决策与 30 s 评论过期（phase C，12 项）

- `chat.faq_published`：revision 1、`entries:2`；`chat.prefs_speak_refusal_false`：`conversation_revision:1`，偏好逐字段回读（`mode:"mixed"`, `persona:"亲切"`, `rules` 同配置, `blocked_words:[]`, `max_reply_chars:24`, `refusal:"这个先不聊，晚点再说。"`, `speak_refusal:false`, `remember_gifters:false`）。
- `live.start_voice_connected`：`direct:true, stream_port:57265, eventPort:57265`；`live.start_mixed`：`voice_mode:true, conversation:true, mixed:true`；`live.enable_smart_auto_speak`：`smart:true, auto:true`。
- 逐候选写入合成 v1 事件（`perm-human-1/2`，uid `u-71`/`u-72`，抖音/roomA gen 1）：
  - `转人工`：trace `event=1 chat=start` → `event=1 chat=LLM_ANSWER_TRUNCATED` → 行 `{id:1, state:"invalid_response", expired:false}`，`completed:false, timing:null, voice:null`（elapsed 3,385 ms）。
  - `我要找人工客服`：trace `event=2 chat=start` → `event=2 chat=human` → 行 `{id:2, state:"needs_human", expired:false}`，`completed:false, timing:null, voice:null`（elapsed 5,570 ms；`speak_refusal:false` 不播固定拒答、无 `completed=` 行）。
- 断言：`human.needs_human_marked`（至少一次 `needs_human` + `human`）、`human.human_no_speech`（`completed=false`、`timing=null`、终态非 `human_fallback/model_answered/answered`）、`human.speak_refusal_false_branch`（回读偏好 `speak_refusal:false` 且该分支未播报）。
- `human.exception_timed_out`：每 200 ms 轮询到行 `{id:2, state:"needs_human", expired:true}`（`waitedMs=24437`，区间 [5000, 45000]）；此时 `comments` 中 `{id:1, state:"invalid_response", expired:true}`、`{id:2, state:"needs_human", expired:true}`，`voice:null, last_timing:null, listening:true`。
- `human.expired_preview_stale`：`preview id=2` → `BRIDGE_COMMENT_STALE`（2 ms）；`human.expired_confirm_stale`：`confirm id=2` → `LIVE_REVIEW_STALE`（3 ms）。
- `human.no_late_auto_review`：随后 6 s 复核该行无新增 trace 行（`lateTrace:[]`）、行仍 `needs_human/expired`、`voice:null`、`last_timing:null`。

### 3.5 无人值守人工例外超时（phase D，13 项，真实墙钟）

- `safety.policy_invalid`：`begin`（`human_exception_timeout_ms:0`）→ `SAFETY_POLICY_INVALID`（34 ms）。
- `on_timeout:"end"`：`safety.begin_end_session`：`session_id:"p3-perm-end"`、`hard_deadline_ms: now+600000`、`media_lease_ms:30000`、`fault_grace_ms:1000`、`human_exception_timeout_ms:1200`、`call_cap:5`、预检全过 → `lifecycle:"running", output:"muted", lease_epoch:1, policy.on_timeout:"end", policy.human_exception_timeout_ms:1200, pending_exception:null, outcomes:[], blocked:[]`；`safety.arm_end_session` → `output:"armed", lease_epoch:2, recovery:"clear", lifecycle:"running"`。
- `safety.exception_pending_deadline`：`open-exception` → `pending_exception:{opened_at_ms:1798443610213, deadline_at_ms:1798443611413}`（差 1,200 ms）、`outcomes:[]`；`safety.second_exception_rejected`：再次 `open-exception` → `SAFETY_EXCEPTION_PENDING`（35 ms）；`safety.tick_before_deadline`：到期前 `tick` → `pending_exception` 保持、`outcomes:[]`、`last_outcome:null`。
- `safety.timeout_end_silences`：`sleep(deadline-now+180)` 后 `tick` → `lifecycle:"ended", output:"muted", pending_exception:null, last_outcome:{trigger:"human-exception-timeout", action:"end", at_ms:1798443611596}, silences:[{cause:"no-response-end", due_at_ms:1798443611413, applied_at_ms:1798443611596, latency_ms:183}], max_silence_latency_ms:183, outcomes` 1 条、`recovery:"required", lease_expires_at_ms:null`。
- `safety.ended_rejects_tick`：再 `tick` → `SAFETY_SESSION_ENDED`（23 ms）。
- `on_timeout:"skip"`：`safety.begin_skip_clears_state`：`session_id:"p3-perm-skip"`、`human_exception_timeout_ms:800`、`on_timeout:"skip"` → `lifecycle:"running", output:"muted", lease_epoch:3, pending_exception:null, outcomes:[], silences:[], session_id` 一致（旧会话状态清空）；`safety.arm_skip_session` → `output:"armed", lease_epoch:4, recovery:"clear"`；`safety.exception_pending_skip`：`open-exception` → `{opened_at_ms:1798443611693, deadline_at_ms:1798443612493}`（差 800 ms）；`safety.timeout_skip_keeps_running`：`sleep` 越过 deadline+150 ms 后 `tick` → `pending_exception:null, lifecycle:"running", output:"armed", last_outcome:{trigger:"human-exception-timeout", action:"skip", at_ms:1798443612652}, outcomes` 1 条、`silences:[]`、`recovery:"clear"`（无静音、不掉电）。

### 3.6 宿主调试跟踪与桥日志

- `exe.stderr.log` 355 B / 5 行，全部 `voice-check`：`1798443566491 event=1 settle busy=false completed=true code=COMPLETED kind=4 samples=Some(14816) played=Some(14816) state=Complete settled=Complete`（讲述首句完播；`event=1` 为许可 id）、`1798443570841 event=1 chat=start`、`1798443573572 event=1 chat=LLM_ANSWER_TRUNCATED`、`1798443576584 event=2 chat=start`、`1798443579092 event=2 chat=human`；无 panic。
- `bridgeLog`：`1798443563 start: base_port=8796 … connected port 57265` → `1798443570 disconnected … lines=1 parsed=1`（`stop` 后）→ `1798443570 start … connected port 57265`（chat 段重新 `start_voice`）→ `1798443610 disconnected … lines=3 parsed=3 parse_errors=0 duplicate_ids=0 stale_generation=0 raw_gifts=0 settled_gifts=0 dropped=0`；与命令时序一致，无额外重开。

## 4. 与实施包/总规格的对应与差异

- **总规格 4.2**：本轮补齐**技能权限（授权/撤权）**与**人工例外超时**的真实宿主路径读数：讲述技能从「未授权拒播 → 授权 → 真实 TTS 讲述 → 播放中撤权 → 提交被 `NARRATIVE_UNAUTHORIZED` 拒绝 → 检查点未知 → 重启被拒 → 清未知仍缺授权」；故事/互动/安全门控；真实模型 `human` 行 `needs_human` 不播报 + 30 s 过期 + 过期后 `preview`/`confirm` 拒绝 + 无晚到自动处置；无人值守 `open-exception` 真实墙钟 `end`（静音并结束）/`skip`（保持运行）。**仍缺**：真实平台评论与 30 分钟混合场、真实 LLM 的 `skip`/`clarify` 分支、`speak_refusal:true` 下注入静默独立断言、授权撤回后重新授权恢复、trial 打开且带授权引用时 `begin_library`、数字人 2.3；总规格 4.2 任务按整包验收**保持未勾**。
- **`add-storytelling-skill` 2.3/2.4 / `introduce-live-director` 2.2 / `orchestrate-live-interaction` 2.2 / `bind-director-to-avatar` 2.3**：本轮只取到讲述/故事技能的权限与门控读数，无故事生成真实模型段落、无真实混合场、无数字人插播/归位，**保持未勾、实施包保持活动**。
- **如实记录的宿主行为与观测（本轮记录，未改实现）**：
  1. **运行时撤权使主线进入未知检查点**：`remove-reference` 撤权后，当前句已在设备上完播（`voice:{completed:true, code:"COMPLETED"}`、`settle … samples=Some(14816) played=Some(14816) state=Complete`），但 `commit_program_receipt` 因 `entries` 已空使 `commit_sentence` 返回 `NARRATIVE_UNAUTHORIZED`，宿主随即 `mark_unknown()` 并置 `narration.failure`；此后的 `v561_live_begin_library` 被 `NARRATIVE_UNKNOWN_POSITION` 永久拒绝，`clear-unknown` 后因无引用得 `NARRATIVE_REFERENCE_UNAVAILABLE`。即**撤权后必须重新授权引用并显式清未知**，否则主线无法恢复；这是否期望留待评审（若期望撤权即停且可由重新授权 + `clear-unknown` 恢复，当前行为需要操作员两步；`mark_unknown` 对「已完播但条目被撤」的句是否应置未知亦需确认）。
  2. **`begin_program_live` 候选解析先于 trial 守卫**：无授权引用时 `begin_library` 在 trial 外/内都先返 `NARRATIVE_REFERENCE_UNAVAILABLE`，因此 trial 打开且带授权引用时 `narration_available` 的 `TRIAL_ACTIVE` 仍未被本轮脚本覆盖（上轮 trial 报告已记该差异，本轮只增加「无授权」侧确认）。
  3. **`settle` trace 用许可 id 与聊天行号撞号**：本轮 `settle … event=1`（讲述许可 id 1）与 chat 段 `event=1 chat=start`/`event=1 chat=LLM_ANSWER_TRUNCATED` 行号相同；脚本按 `chat=` 行与 `completed=` 行解析不受影响，但该差异与上轮一致，仍属评审项（是否改为评论 id）。
  4. **真实推理模型 `human` 耗时与截断**：`agnes-2.5-flash` 对「转人工」类短句的 `human` 决策耗时 3.4–5.6 s（run3 3.4 s/5.6 s；okA 3.4 s；run1 约 10.2 s），且首条候选可因 256 输出上限截断（run3 `转人工` → `LLM_ANSWER_TRUNCATED` → `invalid_response`）；脚本接受「至少一次 `needs_human`+`human`」口径（`--attempts 4`）。
  5. **`status` 并发瞬时 `BUSY`**：轮询中仍偶发 `BUSY`（run1 一次），脚本对 `status` 短重试，与上轮一致留待评审锁粒度。
  6. **上轮 stop 后桥重开异常**：本轮三次运行 `bridge.log` 仅见两次 `start→connected`（讲述段首启、`stop` 后有意重开 chat 段），均无「自动重开」，未复现上轮异常。
  7. **无人值守 `end` 静音延迟**：实测 `tick` 越过 `deadline_at_ms` 后应用静音 `latency_ms` 为 183 ms（okA 192 ms、run1 探针 201 ms），来源为脚本 `sleep(deadline-now+150|180)` 的调度粒度，非宿主内部计时偏差；`silences` 记录 `due_at_ms=deadline`、`applied_at_ms=tick 时刻` 与实际一致。

## 5. 下一步

- 真实平台 30 分钟混合场（总规格 4.3 / 9.2）仍需：① 本机启动 `E:/projects/danmaku` 采集器（或获准数据源）使 8796 有真实订阅流；② 在授权下以同一文本模型跑完整 30 分钟混答并记录句末插播/归位/复盘。
- 总规格 4.2 剩余可在不改宿主下扩展：真实 LLM 的 `skip`/`clarify` 候选句；`speak_refusal:true` 下注入静默独立断言（上轮已见 `human_fallback` 有声拒答，需按宿主语义单独断言）；撤权后**重新授权 + `clear-unknown`** 的恢复闭环；trial 打开且带授权引用时 `begin_library` 的守卫读数。
- 评审项（待用户决定）：① 上轮 P3 差异（10 分钟欢迎冷却、ACC `/api/events` 措辞、HTTP 行 `display`、`remember_gifters` 订阅路径、`EnableSmart` 在 trial 的 `BRIDGE_DISABLED`、trial 内可改偏好/礼物修订、`bridge_preview` 失败已消费、第二次进入保留旧终态帧、试听路径无 `voice-check`）；② 上轮模型项（`human_fallback` 有声拒答语义、`status` 锁粒度、stop 后桥重开、`settle` trace 许可 id）；③ **本轮新增**：撤权后 `commit_sentence` 虽 `COMPLETED` 仍 `NARRATIVE_UNAUTHORIZED` 触发 `mark_unknown` 的期望语义（是否应允许重新授权后直接续播、或至少提供一步恢复）、`begin_program_live` 候选解析先于 trial 守卫是否应调整顺序。
- 数字人 2.3（`bind-director-to-avatar`）仍需肖像库授权与 GPU/OBS 帧序列采集；其余未勾项（2.x/3.x/4.1/5.x/6.x/7.x/8.2/9.2/9.3）按操作员清单推进。

## 6. 验证门控读数

| 检查 | 结果 |
| --- | --- |
| 桌面串行 Rust 单测（`--bin nai-v561-voice-workbench -- --test-threads=1`） | **171 passed / 0 failed / 6 ignored**（20.00s） |
| 桌面 clippy（`--all-targets -- -D warnings`） | 通过（`Finished dev` 0.97s） |
| host `cargo test -p nai-workbench-host --lib` | **21 passed / 0 failed**（0.67s） |
| `node --test tests/v561/*.test.cjs` | **54 passed / 0 failed**（10.90s） |
| `cargo xtask schema --check` | 无漂移（35 capabilities：3 frozen / 32 draft；327 protobuf messages；21 源生成一致） |
| `cargo xtask check --secrets` | **4092 文件 0 诊断**（较上轮 4090 +2：新脚本 + 本报告；文档编辑不计新增文件） |
| `./node_modules/.bin/openspec validate --all --strict --no-interactive` | **206 passed / 0 failed** |
| `node scripts/check-v561-registry.mjs` | 34 ACC，2 passed / 1 blocked / 31 pending（未改） |
| `git diff --check` | CLEAN |
| 双宿主走查 / 视口 | 本轮未改前端，沿用 **32/32 clean**、**36/36 场景 90/90 断言**（上轮读数） |

- 本轮仅新增 JS 脚本与 Markdown 报告（及文档同步），未改任何 Rust/TS 生产代码、契约、权限或 34 ACC；门控为提交前复跑核对（2026-12-28 07:43:07Z→07:44:22Z，沿用注入 `RUSTUP_HOME` 与 rustup 工具链 `PATH` 的批量脚本 `target-windows/tmp/p3-perm-gates.sh`）。

## 7. 提交与 CI

- 功能/证据提交 `a7db327`（`test(v61): add P3 skill-permission and human-exception evidence`，7 文件 +1036 −13，含新增 `scripts/check-v561-p3-permission-real.mjs`、本报告、development-plan/runbook/工程档案与 P3 llm/trial 报告勘误）已推送 `6fc25e4..a7db327`（40 位 `a7db3270ec63227bb121f4706a9a3e9c2aef1f09`）。
- CI run `52250671543`（workflow `V4.3 foundation and preparation drafts`，attempt 1）**`completed/success`**：Ubuntu `07:46:36Z→07:57:30Z`、Windows `07:46:36Z→08:16:11Z`（run `created_at=07:46:32Z`、`updated_at=08:16:12Z`），两个 job 各 22 步且 `BAD []`（仅平台不适用步骤 skipped）；step 12「Workbench engineering scope」双平台 success（Ubuntu `07:47:57Z→07:56:04Z` / Windows `07:48:24Z→08:05:53Z`）。稀疏观测（`p3-perm-ci-poll.sh`，每 240 s）：`07:51:15Z` 首见 run `52250671543` 为 `in_progress`，`07:55:21/07:59:26/08:03:30/08:07:34/08:11:39/08:15:42` 均 `in_progress`，`08:19:45Z` 读到 `completed/success`（`updated_at=08:16:12Z`），`08:19Z` 核对 jobs 与步骤。
- 本次回填（docs-only 提交，含本报告两处措辞修订）与功能/证据提交分开陈述；回填提交后的 CI 仅单次观测，不宣称完成态。
