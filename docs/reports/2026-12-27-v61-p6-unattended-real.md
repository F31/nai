# 2026-12-27 V6.1 P6 无人值守安全与复盘证据真机验证与归档

实施包 `add-unattended-safety` 对应总规格 P6 与 [ADR 0210](../adr/0210-v61-night-studio-director.md)；[总规格](../../openspec/changes/implement-v61-night-studio/tasks.md) 7.1/7.2 按整包验收保持未勾，本记录只关闭实施包 2.3 并把可复现证据落到真实宿主。

## 1. 本轮结果

- 新增 `scripts/check-v561-p6-safety-evidence-real.mjs`：起真实 `nai-v561-voice-workbench.exe`（隔离 `--data-root`，`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox`），WebView2 CDP + `window.__TAURI__.core.invoke` 调 `v561_unattended_safety`、`v561_session_evidence` 与 `v561_memory`，用宿主真实墙钟计时，阶段间 `taskkill /PID /T /F` 强杀后重启同数据根。
- 实跑 `[p6] ok 346 checks`（2026-12-27T16:40:05Z→16:40:35Z，约 30 秒，3 次真实启动/强杀；证据目录 `target-windows/tmp/v61-p6-safety-real/`，`result.json` + `data/nai.db` 106496 B）。
- S01：五项预检逐项拒绝且不留下半就绪会话/输出；三类非法会话参数拒绝；五类故障（`clock-stopped`/`model-hung`/`database-locked`/`media-lost`/`no-response`）在真实宿主宽限到期静音并记录延迟（实测 242–265 ms）；硬截止终态不可恢复（439 ms）；媒体租约到期静音（301 ms）、过期心跳不再续租且静音（297 ms）、强杀重启后过期武装租约静音（首轮 4714 ms 含停机、第二轮 2547 ms）；静音后恢复重检（旧 epoch/缺项拒绝、核验通过仍静音不自动出声、显式武装递增 epoch）；人工例外超时 `end`（`no-response-end` 331 ms）与 `skip`（保持运行/武装）、预算耗尽 `fallback`（单次记账）与 `end`（终态静音）、未授权批量与付费重试不耗预算、调用完成/失败/未知费用分别计数。
- S02：场次 `ev-p6-1`（策略版本 7）记录 13 个事件、4 个请求（`req-1`..`req-4`）；`local` 层 received 3/returned 1/failed 1、`simulated` 层 received 1/returned 1，`obs`/`platform`/`audience` 全零，confirmed 仅 `simulated,local`；`req-1` 追踪收到→归位 115200 样本与混合费用，`req-2` 失败于 `sampled`，`req-3` 停在 `decided` 待定，未知请求明确报错；调用 4 笔（完成 2/失败 2，已知 ¥1.450000 + 2 笔未知）且未知费用从不显示为零；加盐脱敏导出替换 UID/昵称/评论（`uid:<16hex>`、`nick:<16hex>`、`[redacted:6chars]`），导出文本不含原始身份与正文，换盐伪名变化、跨重启稳定；终止原因 `operator-stop` 后拒绝新证据。
- 回滚演习：以 `v561_memory rollback` 执行——提交 `base`/`added`/已播事实/`scratch` 后回滚，撤销最近条目而保留已播事实；S01 安全状态与 S02 证据台账不受影响；再追加已播事实并跨真实强杀重启回滚，条目与两条已播事实均不丢失。
- 真机验证命中并修复两个纯单测覆盖不到的宿主缺陷（见 §2.1）；未改协议/权限/34 ACC/前端。

## 2. 真机证据

### 2.1 执行条件与真机缺陷修复

```bash
rm -rf target-windows/tmp/v61-p6-safety-real
NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox \
  node scripts/check-v561-p6-safety-evidence-real.mjs \
  --out target-windows/tmp/v61-p6-safety-real
# [p6] ok 346 checks
```

- **缺陷 1（S01 真实宿主完全不可用）**：首跑 `preflight refusal SAFETY_CLOCK_INVALID` 失败，读取设置行发现 `preflight: null`。根因：`preflight.passed` 以 `authorization` 为键，而存储层 `validate_no_plaintext_secrets`/`is_sensitive_key` 把任何非空 `authorization` 键判为明文密钥并拒绝写入，`save_unattended_safety` 返回 `SAFETY_IO`；错误路径的 `let call_id = result?` 又先于 `save?` 掩盖了该错误，导致真实宿主上任何带预检报告的 `begin`/`arm`/`recover` 写入都失败。修复：`v561_unattended_safety.rs` 的预检键由 `authorization` 改为 `authorized`（`item_passed`/`blocker_code` 同步，阻断码仍为 `SAFETY_AUTHORIZATION_REQUIRED`），不改存储层明文密钥守卫，并留注释说明。修复后预检报告可持久化、阻断码与界面不变。
- **缺陷 2（回滚命令在宿主上恒失败）**：`v561_memory rollback` 返回 `MEMORY_NO_PREVIOUS`。根因：`SevenDomainMemory` 的 `previous` 快照只在内存、`open` 时置 `None`，而宿主每个命令都从 CAS 重新打开，导致回滚不可达；且 `commit` 把提交后的同一快照写入 `previous`，即使单实例回滚也只是无操作。修复：`v561_seven_domain_memory.rs` 的 `Persisted` 增加可选 `previous`（`#[serde(default, skip_serializing_if = "Option::is_none")]`，旧状态兼容），`open` 恢复 `previous`，`commit` 以上一次已持久化快照作为回滚目标并随状态一起保存；已播事实仍只追加。新增单测 `persisted_rollback_restores_previous_commit_and_keeps_facts_across_reopen`（7 域记忆 8/8）。
- 说明：`lease_epoch` 跨会话递增而不重置（安全语义，脚本按各会话实际 epoch 动态断言，未改产品）。

### 2.2 S01 启动前闭世界校验（真实宿主）

| 用例 | 结果 |
| --- | --- |
| 五项预检逐项为假（clock/route/authorization/content/call-cap） | 各自返回 `SAFETY_CLOCK_INVALID`/`SAFETY_ROUTE_UNAVAILABLE`/`SAFETY_AUTHORIZATION_REQUIRED`/`SAFETY_CONTENT_UNAVAILABLE`/`SAFETY_CALL_CAP_EXHAUSTED`；`lifecycle=null`、`output=muted`、`passed` 仅对应项 false、`blocked` 单项；随后 `arm` 返回 `SAFETY_SESSION_NOT_RUNNING` |
| 空/超长会话 ID、零租约/零宽限/零例外超时/零调用上限、非未来硬截止 | 分别 `SAFETY_SESSION_ID_INVALID`/`SAFETY_POLICY_INVALID`/`SAFETY_DEADLINE_INVALID`，会话保持未开始且无静音记录 |
| 五项齐备启动 | `running`、初始 `muted`、五项 `passed` 全真、`blocked=[]`、`lease_epoch=1`、`lease_expires_at_ms=started_at_ms+30000`；再次 `begin` 返回 `SAFETY_SESSION_ACTIVE` |

### 2.3 S01 五类故障注入静音延迟（真实墙钟，`fault_grace_ms=300`）

同一真实宿主会话 `p6-faults`（`media_lease_ms=30000`，会话内五次故障-恢复-重新武装循环；`due_at_ms` 为注入时刻 + 300 ms，`applied_at_ms` 为到期后首次 `tick` 的宿主墙钟）：

| 故障原因 | `due_at_ms` | `applied_at_ms` | `latency_ms` |
| --- | --- | --- | --- |
| `clock-stopped`（设备时钟停止） | 1798389609942 | 1798389610192 | **250** |
| `model-hung`（模型卡死） | 1798389611316 | 1798389611581 | **265** |
| `database-locked`（数据库锁） | 1798389612573 | 1798389612821 | **248** |
| `media-lost`（媒体失联） | 1798389613708 | 1798389613955 | **247** |
| `no-response`（无响应） | 1798389614904 | 1798389615146 | **242** |

- 每类故障：尚未到期时保持 `armed` 且不记账；到期 `tick` 后 `output=muted`、`recovery=required`、`active_fault=null`、静音记录 `latency_ms = applied_at_ms - due_at_ms`、`max_silence_latency_ms` 取最大值；后续空闲 `tick` 不重复记账。
- 静音后 `arm` 返回 `SAFETY_RECOVERY_REQUIRED`；旧 epoch `recover` 返回 `SAFETY_EPOCH_MISMATCH`；缺项 `recover`（`authorized=false`）返回 `SAFETY_AUTHORIZATION_REQUIRED` 且保持静音/`required`；全项通过后 `recovery=verified`、`output=muted`、epoch+1；核验后 `tick` 不自动出声；显式 `arm` 才恢复 `armed` 并再次 epoch+1。会话结束时 `lease_epoch=12`、五条故障静音按序保留。

### 2.4 S01 硬截止、租约与恢复重检（真实宿主）

| 场景 | 读数 |
| --- | --- |
| 硬截止（`p6-hard-deadline`，`hard_deadline_ms` 为启动后 900 ms） | 到期后 `tick`：`lifecycle=hard-deadline`、`output=muted`、`silences=[hard-deadline due=1798389617762 applied=1798389618201 latency=439]`、`last_outcome=hard-deadline/end`；随后 `tick`/`arm`/`recover`/`heartbeat`/`open-exception`/`spend-call` 全部 `SAFETY_HARD_DEADLINE_REACHED`，静音不重复记账 |
| 租约到期（`p6-lease`，`media_lease_ms=400`） | 租约内 `heartbeat` 续期不增 epoch；越过续期后 `tick` 静音 `media-lease-expired latency=301`，到期时刻等于最后续期时刻；`arm` 被 `SAFETY_RECOVERY_REQUIRED` 拒绝；旧 epoch `SAFETY_EPOCH_MISMATCH`、缺路线 `SAFETY_ROUTE_UNAVAILABLE`；核验通过仍静音，显式武装恢复 |
| 过期心跳（同会话重新武装后） | 越过租约后 `heartbeat` 返回 `SAFETY_LEASE_EXPIRED` 且不续租，状态 `muted/required`，新增静音记录 `latency=297` |
| 强杀重启后的过期武装租约 | 会话 `p6-persisted` 以 `running/armed`、已付调用 1 笔被杀；重启后状态原样恢复（含 `lease_epoch`、`lease_expires_at_ms`、`calls`），`lease_expires_at_ms < 重启时刻`；首个 `tick` 静音 `media-lease-expired latency=4714`（到期于停机前，延迟包含停机与重启时间），恢复/武装后 `lease_epoch` 继续递增；第二次强杀重启后再次以 `latency=2547` 静音 |
| 恢复重检（重启后） | 过期租约静音后 `arm` 拒绝、旧 epoch 拒绝、缺授权拒绝；全项通过后 `recovery=verified`、`output=muted`、epoch+1；核验后 `tick` 仍 `muted`；显式 `arm` 才恢复并 epoch+1；重启后再次注入 `model-hung`，宽限 400 ms 实测静音 `latency=249` |

### 2.5 S01 无响应/预算出口与调用记账（真实宿主）

- 人工例外超时 `end`：`open-exception` 后 500 ms 到期，`tick` 记 `outcome=human-exception-timeout/end`、`no-response-end` 静音 `latency=331`、`lifecycle=ended`；重复 `open-exception` 返回 `SAFETY_EXCEPTION_PENDING`；结束后 `tick`/`arm`/`spend-call` 返回 `SAFETY_SESSION_ENDED`。
- 人工例外超时 `skip`：`open-exception` 300 ms 到期后 `tick` 只记 `outcome=human-exception-timeout/skip`，会话保持 `running/armed`、无静音。
- 预算与批量：未授权 `batch` 返回 `SAFETY_BATCH_NOT_AUTHORIZED` 且 `calls_used=0`；付费重试（`retry_of`）返回 `SAFETY_PAID_RETRY_FORBIDDEN` 且不耗预算；上限 2 的单次调用取得 `call_id=1,2` 后第三次返回 `SAFETY_BUDGET_EXHAUSTED`，`fallback` 出口只记录一次（重复调用不追加第二条）；`finish-call` 分别计数完成/失败/未知费用（1 完成已知 120000、1 失败未知），重复完成、未知 `call_id`、`pending` 状态分别返回 `SAFETY_CALL_ALREADY_FINISHED`/`SAFETY_CALL_UNKNOWN`/`SAFETY_CALL_STATUS_INVALID`。
- 授权批量 + 预算 `end`：`batch_authorized=true` 且上限 1 时 `batch` 调用成功占 1，第二次 `SAFETY_BUDGET_EXHAUSTED` 触发 `outcome=budget-exhausted/end`、`budget-exhausted-end` 静音（`latency=0`）、`lifecycle=ended`。
- 最终持久化（三次启动后）：`p6-persisted` `running/armed`、`lease_epoch=30`、`silences=[media-lease-expired 4714, model-hung 249, media-lease-expired 2547]`、`calls_used=2`、`calls_failed=0`、`calls_unknown_cost=1`、`max_silence_latency_ms=4714`。

### 2.6 S02 复盘证据（真实宿主，跨三次启动）

- 场次 `ev-p6-1`，`policy_version=7`，`started_at_ms=1798389624616`，`terminated_reason=operator-stop`，`terminated_at_ms=1798389626232`；最终 `event_count=13`、`request_ids=[req-1,req-2,req-3,req-4]`。
- 五层闭世界：`local` received=3 / returned=1 / failed=1，`simulated` received=1 / returned=1，`obs`/`platform`/`audience` 全 0 且未认证；`confirmed_layers=[simulated,local]`——仅本机完播不标记更高层。
- 单条追踪：`req-1` 阶段 `received,decided,permitted,sampled,returned`、终态 `returned/local`、`device_samples=115200`、调用 2 笔（1 完成已知 ¥1.200000 + 1 未知）、显示「已知 ¥1.200000 + 1 笔未知」；`req-2` 阶段 `received,decided,permitted,failed`、终态 `failed at sampled/local`；`req-3` 终态 `pending last_stage=decided`、调用 0 笔显示「未调用」；`req-missing` 返回 `EVIDENCE_UNKNOWN_REQUEST`。
- 调用与费用：4 笔（完成 2 / 失败 2），已知成本 1450000（¥1.450000）+ 2 笔未知；`cost.kind=mixed`，显示「已知 ¥1.450000 + 2 笔未知」，不出现零金额；边界校验（空 request_id、超长 detail/decision、`failed` 缺 `failed_at`、`failed_at=returned`、非失败事件带 `failed_at`）全部返回对应 `EVIDENCE_*` 错误且不污染台账。
- 脱敏导出：`redacted=true`、`redaction.identity=salted-sha256-truncated`、`redaction.comment=length-placeholder`；`req-1` 收件事件 `actor_uid=uid:<16hex>`、`actor_nickname=nick:<16hex>`、`comment=[redacted:6chars]`；导出结构/文本不含 `uid-9001`、`夜航观众甲`、`今晚播什么？`；换盐后伪名变化，重启后同盐伪名稳定；无 `request_id` 时 `trace=null`；无盐/无场次/未知请求分别报 `EVIDENCE_SALT_REQUIRED`/`EVIDENCE_NO_SESSION`/`EVIDENCE_UNKNOWN_REQUEST`。
- 终止与重启：空/空白/超长终止原因被拒；`operator-stop` 后新事件/调用/二次终止均 `EVIDENCE_SESSION_ENDED`；两次强杀重启后场次、计数、费用、五层、伪名导出全部保持。

### 2.7 回滚演习（`v561_memory rollback`，真实宿主）

- 新状态回滚返回 `MEMORY_NO_PREVIOUS`（不静默成功）。
- 提交序列：`base` → `added` → 已播事实「回滚前新增」（`played_fact_count=1`）→ `scratch`，共 3 条目、`prefetch_epoch=3`；`rollback` 后 **2 条目**（`base`/`added`，`scratch` 被撤销）、**`played_fact_count=1` 保留**、`prefetch_epoch=2`（回到提交 `scratch` 前快照）、墓碑 0、临时上下文 0、续讲游标 null。
- 回滚后核对 S01 安全状态（`calls_used=2`、`calls_unknown_cost=1`、2 条静音、`lease_epoch` 不变、`running/armed`）与 S02 证据台账（13 事件、4 请求、4 笔调用、混合费用）均未受影响。
- 再追加已播事实「回滚后追加」（`played_fact_count=2`）后强杀重启：条目 2、已播事实 2、epoch 2 保持；**跨重启回滚**再次成功，条目 2 与两条已播事实均不丢失（`scratch` 未复活）；第二次强杀重启后仍为 2 条目/2 已播事实/epoch 2。

## 3. 归档与文档

- 勾选 `add-unattended-safety` 2.3 并归档为 `openspec/changes/archive/2026-12-28-add-unattended-safety/`（UTC 2026-12-27T16:40Z，本地 2026-12-28）；新增主规格 `openspec/specs/unattended-safety/spec.md`（4 需求）与 `openspec/specs/session-evidence-review/spec.md`（3 需求），归档占位 Purpose 已手写为真实口径。
- 文档同步：`docs/development-plan.md` 顶部条目、`project-engineering-file.md`、`docs/reports/2026-12-27-v61-release-qualification-runbook.md` §4/§8、`docs/reports/2026-12-27-v61-p8-1-1-walkthrough.md` 无人收尾行、`docs/reports/2026-12-26-v61-p6-unattended.md` 勘误、本报告。

## 4. 门控读数

| 门控 | 读数 |
| --- | --- |
| 桌面串行 Rust 单测（`--bin nai-v561-voice-workbench -- --test-threads=1`） | **170 passed / 0 failed / 6 ignored**（22.02s；新增 `persisted_rollback_restores_previous_commit_and_keeps_facts_across_reopen`） |
| 桌面 clippy（`--manifest-path apps/workbench-desktop/Cargo.toml --all-targets -- -D warnings`） | 通过（16.04s） |
| host `cargo test --offline -p nai-workbench-host --lib` | **21 passed / 0 failed**（0.67s） |
| `node --test tests/v561/*.test.cjs` | **54 / 54**（4.81s） |
| `cargo xtask schema --check` | 35 capabilities（3 frozen, 32 draft）/ 327 protobuf messages，无漂移 |
| `cargo xtask check --secrets` | 4075 文件、0 诊断产物 |
| `openspec validate --all --strict --no-interactive` | 归档与 Purpose 补写后 **206 passed / 0 failed** |
| `node scripts/check-v561-registry.mjs` | 34 ACC，2 passed / 1 blocked / 31 pending（未改） |
| `git diff --check` | CLEAN |
| 界面走查/视口 | 未改前端与命令契约，沿用 2026-12-27 双宿主 32/32 clean、视口 36/36（90/90 断言） |

## 5. 边界与未闭环

- S01/S02 仍是宿主命令面后的纯状态机，**未接入真实声卡、真实模型、真实数据库锁或真实直播管道**；五类故障由 S01 契约定义的 `fault` 注入入口触发，`v561_session_evidence` 的调用/事件亦由命令面写入（未自动埋点），本报告不宣称已观测真实设备/模型/数据库故障或真实 LLM 调用。
- 静音延迟为宿主真实墙钟下「到期时刻 → 下一次 `tick` 调用」的差值（真实宿主无独立后台计时线程；重启后的过期租约延迟包含停机与启动时间），不是声卡硬件静音的物理延迟。
- 回滚演习使用宿主唯一显式回滚入口 `v561_memory rollback` 与真实强杀重启回读；未执行数据库版本迁移/回退（当前宿主无 V6.1 设置迁移执行器），不宣称完成了数据库版本回滚。
- 总规格 7.1/7.2 任务按整包验收保持未勾（`implement-v61-night-studio/tasks.md` 0 项已勾）；其余 5 个实施包（`introduce-live-director`、`orchestrate-live-interaction`、`add-storytelling-skill`、`bind-director-to-avatar`、`qualify-autonomous-live`）继续活动未归档；34 ACC 仍为 2/1/31。

## 6. 提交与 CI

- 提交 `e54dc00`（`chore(openspec): archive add-unattended-safety after real-host evidence`，16 文件 +1471 −20，含 4 项 R100 + 1 项 R050 rename：归档 5 个文件、新增两个主规格、2 处宿主缺陷修复、真机脚本、报告与文档同步）已推送 `7bd5234..e54dc00`（40 位 `e54dc0057896cf50f6ec20b5e3153a4df72756a4`）。
- CI run `52139994537`（`head_sha=e54dc0057896cf50f6ec20b5e3153a4df72756a4`）双平台 `completed/success`：Ubuntu `16:47:01Z→16:56:10Z`、Windows `16:47:03Z→17:15:58Z`，两 job 各 22 步全绿（`BAD []`），step 12「Workbench engineering scope」双平台 `success`（Ubuntu `16:48:19Z→16:54:59Z`、Windows `16:49:01Z→17:05:44Z`）；run `created_at=2026-12-27T16:46:58Z`、`updated_at=2026-12-27T17:15:59Z`。
- 稀疏观测：16:47:02Z 首次查询读到 `in_progress`（run 52139994537），随后每 4 分钟轮询一次，观测窗口 `16:47:02Z→17:16:29Z`；16:52/16:56/17:00/17:04/17:08/17:12 六次读到 `in_progress`，17:16:27Z 读到 `completed/success` 并直查 jobs 核对步骤，全程无匿名 API 配额提示；上游请求带 `cb=` 与 `Cache-Control: no-cache`。
