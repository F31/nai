# 2026-12-26 V6.1 P6 无人值守安全与证据复盘

## 1. 范围与架构决策

实施包 `add-unattended-safety` 对应总规格 P6 与 [ADR 0210](../adr/0210-v61-night-studio-director.md)，只写细化增量；[V6.1 总规格](../../openspec/changes/implement-v61-night-studio/tasks.md) 的跨阶段约束不变。

- **两项独立能力**：S01 无人值守边界（`unattended-safety`）与 S02 证据复盘（`session-evidence-review`）各落一个纯 Rust 状态机，分别位于 `v561_unattended_safety.rs` 与 `v561_session_evidence.rs`，不持有设备、数据库或模型端口。
- **启动前闭世界校验**：`PREFLIGHT_ITEMS` 固定五项「时间、路线、授权、可用内容、调用上限」，`PreflightInput` 与之一一对应；任一项失败返回稳定阻断码（`SAFETY_CLOCK_INVALID` 等），会话不进入运行态、输出保持静音且无法武装。
- **独立硬截止与租约**：会话开始即固定绝对硬截止与媒体租约；`tick(now)` 仅依赖注入时钟，按「硬截止 → 租约到期 → 故障到期 → 人工例外到期」固定顺序处理。心跳只能在租约未到期时续期，迟到心跳触发 `SAFETY_LEASE_EXPIRED` 且不能推后硬截止；硬截止为终态，`recover`、`arm`、`heartbeat` 均返回 `SAFETY_HARD_DEADLINE_REACHED`。
- **故障注入与静音延迟**：`FaultKind` 覆盖设备时钟停止、模型卡死、数据库锁、媒体失联与无响应五类；注入后到期（宽限）即产生一条 `SilenceRecord`（原因、到期时刻、执行时刻、延迟毫秒），重复故障不重复记账，更早到期的故障优先；输出已静音时故障仍会阻断后续武装，直到重新核验。
- **恢复重检与不自动恢复公开输出**：静音后恢复状态置 `Required`；`recover` 必须同时通过 epoch 匹配与全部五项重检，核验通过仅置 `Verified`、递增 epoch，输出仍保持静音，且后续 `tick` 不会自动出声；必须显式调用 `arm_public_output` 并再次通过重检才恢复 `Armed`。
- **无响应与预算出口**：`SafetyPolicy` 在会话开始时固定人工例外超时、调用上限、超时出口与预算耗尽出口（跳过、备用或结束）。超时即按预设记录并清空待决例外；预算耗尽按预设记录出口，结束出口会静音并终止会话；批量调用须本场 `batch_authorized`；`retry_of` 标记的付费重试一律拒绝且不消耗预算；调用结果分别累计完成/失败与未知费用。
- **证据链与五层边界**：`SessionEvidence` 把场次、策略版本、请求、事件、决策、设备回执与终止原因关联到同一台账；`EvidenceLayer` 闭世界五层（模拟、本机、OBS、平台、观众端）全覆盖列出；某层被 `certified` 仅依据该层自己的 `Returned` 事件，本机完播不会标记更高层。
- **追踪、计数与脱敏**：`trace(request_id)` 按时间排序返回收件、判断、许可、采样、归位或失败点及设备采样数；未知请求返回 `EVIDENCE_UNKNOWN_REQUEST`；调用与失败分别计数，`CostFigure` 区分未调用、已知、仅未知与混合形态，存在未知费用时显示「费用未知」或「已知 + N 笔未知」，不出现零金额；`export_redacted` 对 UID 与昵称做加盐 SHA-256 截断伪名，评论正文替换为长度占位，并附可选的请求追踪。
- **宿主与界面**：新增 `V561WorkbenchSetting::UnattendedSafety` / `SessionEvidence` CAS 设置与 `v561_unattended_safety`、`v561_session_evidence` 命令面；UI04 增加「无人值守」与「复盘证据」分区，展示生命周期、输出/恢复状态、静音延迟、出口记录、调用计数、五层状态、追踪与脱敏导出。

## 2. 真实验证读数

| 检查 | 结果 |
| --- | --- |
| `cargo clippy --offline -j 1 --bin nai-v561-voice-workbench -- -D warnings`（含 `--tests`） | 通过 |
| 桌面工作台串行测试 | **148 passed / 0 failed / 6 ignored**（原 132 + P6 新增 16） |
| `cargo build --offline -j 1` + `--smoke --data-root <隔离根>` | 构建通过；`WORKBENCH_VOICE_SMOKE_READY: data_root=ok config=ok`，退出码 0 |
| `node scripts/workbench-frontend.mjs` | 130 模块构建通过 |
| `vite build --config apps/workbench-desktop/vite.v561-voice.config.mjs` | 50 模块构建通过，产出 `target-windows/v561-voice-ui`；随后重建桌面二进制使内嵌 UI 生效 |
| `cargo xtask schema --check` | 无漂移（35 capabilities / 327 protobuf messages） |
| `cargo xtask check --secrets` | 通过，0 诊断产物 |
| `openspec validate --all --strict --no-interactive` | **203 passed / 0 failed**（新增 `add-unattended-safety` 两能力规格） |
| `node scripts/check-v561-registry.mjs` | 34 ACC：2 passed / 1 blocked / 31 pending，未改动 |
| 新增文件 `rustfmt --edition 2024 --check` 与 `git diff --check` | CLEAN |

本机 `cargo xtask check --profile workbench` 仍停在 symlink `os error 1314`（Windows 无特权、CI unix 分支已通过），断言未放宽。首次门控 `cargo test` 链接阶段遇到瞬时 `LNK1104`（无增量锁错误），原命令重试后通过。

## 3. 新增单测（虚拟时钟 / 纯状态机）

### 无人值守安全（9 项）

1. `preflight_rejects_each_missing_prerequisite_and_never_partially_starts`：五类缺项逐一返回阻断码且不留下运行态；非法截止与零租约策略被拒；齐备后五项通过单据完整。
2. `hard_deadline_silences_and_is_terminal_without_any_external_port`：硬截止后静音并记录延迟；终态下恢复、武装、心跳均被拒且不新增静音记录；可显式开启新场次。
3. `media_lease_expiry_silences_and_recovery_never_auto_resumes_public_output`：租约内可续期、到期按时刻静音；静音后直接武装被拒；旧 epoch 与缺项恢复被拒；恢复通过仍静音且 `tick` 不自动出声，显式武装后才恢复并推新租约。
4. `injected_faults_silence_at_grace_deadline_and_record_latency`：五类故障在宽限前后边界正确静音且延迟为零；迟到执行不重复记账；更早到期故障优先。
5. `fault_while_muted_still_blocks_arming_until_recovered`：未武装时故障同样置恢复要求并阻断武装。
6. `human_exception_timeout_applies_preset_and_never_waits_forever`：例外未到期保持待决、到期按跳过出口记录且会话继续；结束出口静音并终止，后续推进返回 `SAFETY_SESSION_ENDED`。
7. `budget_exhaustion_batch_authorization_and_paid_retry_rules`：未授权批量与付费重试被拒且不消耗预算；达上限按备用出口只记一条；调用结果分别累计失败与未知费用；重复归集与未知调用被拒。
8. `authorized_batch_and_budget_end_preset_behave_as_declared`：本场授权批量可消耗预算；耗尽且出口为结束时静音并终止。
9. `state_roundtrip_rejects_unknown_version_and_clock_regression`：持久化回读一致、未知版本拒绝、时钟回退拒绝。

### 证据与复盘（7 项）

1. `local_completion_never_certifies_obs_platform_or_audience`：仅本机五阶段归位时只确认本机层，其余四层为零且未确认。
2. `trace_pinpoints_failed_stage_and_rejects_unknown_request`：许可阶段失败返回失败点；未知请求、缺失败阶段与非法失败阶段均被拒。
3. `pending_trace_orders_events_and_reports_last_stage`：乱序时间戳按时间排序，进行中追踪报告最后阶段且费用为未调用。
4. `calls_and_failures_counted_separately_and_unknown_cost_never_displays_zero`：完成/失败分别计数；混合费用含已知与未知笔数且不显示零金额；仅未知费用不显示金额；纯已知费用正确格式化。
5. `redacted_export_masks_identity_and_comment_text`：导出不含原始 UID、昵称与评论正文，伪名稳定且随盐变化，评论替换为长度占位，空盐被拒。
6. `termination_reason_and_policy_version_are_linked_to_session_and_events`：终止原因、时间与策略版本写入场次并关联到事件与导出；终止后写入被拒；新场次清理旧台账。
7. `state_roundtrip_rejects_unknown_version_and_requires_session`：无场次时操作被拒；持久化回读与追踪一致；未知版本拒绝；活动场次不可覆盖。

## 4. P6 提交与 CI 观测

- P6 提交 `c5f27e1781737ce414bbfa2d5bf8278a94a83d48`（`feat(v61): add unattended safety and session evidence ledger`，12 文件 / +3223）已推送。
- CI run `51946547010` 双平台 `completed/success`：12:48:16Z 起多次读到完成态（含 13:18:51Z、13:22:15Z，满足完成态 ≥2 次且窗口 ≥35 分钟）；40 位 `head_sha=c5f27e1781737ce414bbfa2d5bf8278a94a83d48` 与本地一致。
- 按名字核对 22 步：Windows `12:17:46Z→12:46:02Z`（step 12/14/15/16/17/18 成功，step 8/13 按平台跳过）、Ubuntu `12:17:47Z→12:28:48Z`（step 8/12/13/17/18 成功，step 14/15/16 按平台跳过）。

## 5. 未闭环与边界

- `add-unattended-safety` 已勾 1.1/1.2/1.3/1.4/2.1/2.2；**2.3（获准本机 S01 真实故障场次与静音延迟记录、S02 真实调用/费用/脱敏复盘与回滚演习）未勾，实施包保持活动、未归档**。五类故障与四类崩溃点当前由纯状态机与虚拟时钟判定，不把注入测试升级为真机验收。
- `persist-story-and-viewer-memory` 2.3、`add-storytelling-skill` 2.3/2.4、`orchestrate-live-interaction` 2.2、`introduce-live-director` 2.2/2.3、`add-narrative-library` 3.1 仍待真实场次与操作员同场证据。
- 34 ACC 仍 2 passed / 1 blocked / 31 pending；真机 A–H 点验与资源前提未变。

## 勘误 / 回填（2026-12-27 真机验证与归档）

- `add-unattended-safety` 2.3 已于 2026-12-27 在本机真实桌面宿主验证并勾选，实施包归档为 `openspec/changes/archive/2026-12-28-add-unattended-safety/`（UTC 2026-12-27T16:40Z，本地 2026-12-28）；主规格 `openspec/specs/unattended-safety/spec.md`（4 需求）与 `openspec/specs/session-evidence-review/spec.md`（3 需求）。§5「2.3 未勾、实施包保持活动」失效，以归档为准；真机证据（`[p6] ok 346 checks`，3 次真实强杀/重启，S01 五类故障/硬截止/租约/恢复重检/例外与预算出口、S02 台账/追踪/脱敏/费用/回滚演习跨重启）见 [P6 真机无人值守与复盘证据](2026-12-27-v61-p6-unattended-real.md)。
- 真机验证修复两处纯单测覆盖不到的宿主缺陷：S01 预检键 `authorization` 被存储明文密钥守卫 `is_sensitive_key` 拒绝致真实宿主写入返回 `SAFETY_IO`（且被错误处理掩盖）→ 预检键改为 `authorized`（阻断码仍 `SAFETY_AUTHORIZATION_REQUIRED`，未改存储守卫）；七域记忆 `previous` 仅内存而宿主每命令重开实例致 `v561_memory rollback` 恒 `MEMORY_NO_PREVIOUS` → `Persisted.previous` 持久化并以提交前快照为回滚目标，新增单测 `persisted_rollback_restores_previous_commit_and_keeps_facts_across_reopen`。
- S01/S02 仍未接入真实声卡、真实模型、真实数据库锁或真实直播管道；五类故障由契约 `fault` 注入，静音延迟为宿主真实墙钟下「到期时刻 → 下一次 `tick`」的差值，不升级为真实设备/模型故障验收；总规格 7.1/7.2 按整包验收保持未勾，34 ACC 仍 2/1/31 未改。
