# 2026-12-31 V6.1 P3 剩余评审项复核与两项宿主缺陷修复

对 [P3 私有彩排与策略试算真机证据](2026-12-28-v61-p3-trial-real.md) §4、[P3 真实文本模型混答真机证据](2026-12-28-v61-p3-llm-real.md) §4 与 [P3 技能权限与人工例外超时真机报告](2026-12-28-v61-p3-permission-real.md) §4 的待评审项做逐项代码复核。前期已关闭：10 分钟欢迎冷却、HTTP 行 `display`、订阅桥送礼记忆与 ACC `/api/events` 措辞（`e12c5ac`）；`begin_program_live` 守卫前置与 `settle` 跟踪命名空间、`mark_unknown` 保持现状（`0ee08be`）；`live_inbox_action` trial 锁按动作收窄（`3817f59`）；`human_fallback` 有声拒答由 `speak_refusal` 显式控制，属有意设计。本轮处理剩余两项可本地回归的宿主缺陷，其余给出分级结论、不擅自改规格语义。未改命令面、权限表、proto、前端、34 ACC 判据与状态。

## 1. 分级清单（基于真实代码）

| 编号 | 级别 | 位置 | 结论 |
| --- | --- | --- | --- |
| CR-001 | 🟠 重要（已修） | `apps/workbench-desktop/src/bin/inbox_runtime.rs::live_inbox_action`（`EnableSmart`/`EnableAutoSpeak`） | `trial.opened` 折叠进 `BRIDGE_DISABLED`，错误码与其余互斥分支不一致 → 拆出 `TRIAL_ACTIVE` |
| CR-002 | 🟠 重要（已修） | `crates/nai-studio/src/trial/mod.rs::Trial::enter` | 新 epoch 未清 `audio`，暴露上一控制器终态帧且可污染新 epoch `voice_memory` → 成功路径 `self.audio = None` |
| CR-003 | 已裁定保持（2026-12-31） | `inbox_runtime.rs::apply_conversation_preferences` / `apply_gift_policy` | trial 内无守卫，彩排期可保存正式策略修订；操作员裁定保持，真机脚本依赖退出后修订保持，见 [方案 A 与 CR-003/004 裁定报告](2026-12-31-v61-p3-plan-a-and-cr003-cr004-adjudication.md) |
| CR-004 | 已裁定保持（2026-12-31） | `commands/runtime.rs::preview_bridge_reply` + `danmaku_bridge::Bridge::take` | 操作员裁定保持一次性消费；避免语义服务恢复后重放 30 s 内过期弹幕，若需失败归还须单独立项，见同报告 |
| CR-005 | 🟡 建议（技术债） | `audition_supervisor.rs::supervise`（`env_clear` + `stderr(Stdio::null())`） | 试听子进程无 `voice-check` 且引擎侧未实现该 trace；需独立为 `audition_control` 增加诊断输出与受控 env/stderr 透传 |
| CR-006 | 未复现 | `stop` 后桥重开（`p3-llm` run3 一次） | 后续多次运行未复现、根因未定位，不宣称已根治 |
| CR-007 | 设计确认 | `inbox_runtime.rs` `speak_refusal` / `human_fallback` | 默认 `true` 播固定拒答话术（非模型文本），`false` 静默；单测 `legacy.speak_refusal` 与 `speak_refusal` 语义断言在案，保持 |

## 2. 本轮修复详情

### CR-001：`EnableSmart`/`EnableAutoSpeak` 在 trial 内报告 `TRIAL_ACTIVE`

- **位置**：`apps/workbench-desktop/src/bin/inbox_runtime.rs:2173-2182`。
- **问题**：原守卫为 `if trial.opened || !inbox.voice_mode || !inbox.bridge... { return Err("BRIDGE_DISABLED") }`，把排练占用折叠成了桥未就绪。
- **影响**：与同文件 `Start*`/`ConfigureAddress`/`EnableAvatar` 在 trial 内返回 `TRIAL_ACTIVE` 的互斥语义冲突；操作员/自动化无法区分「正在彩排」与「桥未启动」。
- **建议/改法**：先判 `trial.opened → TRIAL_ACTIVE`，再判桥条件 → `BRIDGE_DISABLED`。上轮 `3817f59` 已把这两个动作纳入 `needs_trial`，进入分支时 trial 锁已持有，无需新增锁。
- **回归测试**：`live_inbox_tests::enable_smart_reports_trial_active_inside_trial` 在 `trial.enter()` 后断言 `EnableSmart` 与 `EnableAutoSpeak` 均得 `TRIAL_ACTIVE`，且 `Status` 仍可用。
- **反证**：临时移除新拆分守卫后，该单测在 `enable_smart` 处 panic（旧行为返回 `BRIDGE_DISABLED`）；恢复后通过。

### CR-002：第二次 `trial_enter` 首帧残留上一控制器终态

- **位置**：`crates/nai-studio/src/trial/mod.rs::Trial::enter`；消费侧 `apps/workbench-desktop/src/bin/workbench.rs::trial_status`（`trial.audio` 为 `None` 时返回 `Kind::Idle` 的 `version=1` 首帧）。
- **问题**：`enter()` 重置 `epoch`/`context`/`candidate`/`pending`/`voice_memory`，但不清 `audio`；`leave()` 只调 `audio.stop()` 并保留控制器，用来阻止忙时重入。新 epoch 成功后仍从旧 `audio.status()` 取帧。
- **影响**：新彩排首帧暴露上一轮 `CANCELLED/SOFTWARE_STOPPED`（或其它终态）；`observe_audio` 还可能把上一轮 `COMPLETED` 事件重新写入刚清空的 `voice_memory`，造成跨 epoch 状态泄漏。
- **建议/改法**：保留 `enter()` 入口的 `audio.status().busy → BUSY` 互斥保护，仅在成功路径末尾加 `self.audio = None;`。
- **回归测试**：`crates/nai-studio/src/trial/mod.rs::epoch_tests::enter_clears_the_previous_controller` 用临时占位命名文件构造真实 `Controller`（`Controller::new` 仅校验路径与文件名，不启动进程），断言 `leave()` 后 `audio` 仍在、`enter()` 后 `audio.is_none()`。
- **反证**：临时移除 `self.audio = None;` 后，该单测在「new epoch must not expose the previous controller's terminal frame」处 panic；恢复后通过。

## 3. 真机脚本期望同步（未重跑真机）

`scripts/check-p3-trial-real.mjs` 的两处历史期望按修复后的语义同步：

- 互斥矩阵第 480–483 行：`enable_smart`/`enable_auto_speak` 由 `BRIDGE_DISABLED` 改为 `TRIAL_ACTIVE`。
- 第二次进入第 791–795 行：`second.status_after_enter` 由 `CANCELLED/SOFTWARE_STOPPED` 改为等待并断言 `IDLE`、`version=1`。

`node --check scripts/check-p3-trial-real.mjs` 通过。**本轮未重跑 `check-p3-trial-real.mjs` 等真机脚本**，脚本期望与当前宿主一致但尚无新一轮真机读数；下一轮真机执行需以新期望复验，不把本次同步当作真机证据。

## 4. 验证（2026-12-31，本机 Windows）

| 检查 | 结果 |
| --- | --- |
| 桌面单测 `cargo test --bin nai-workbench --locked` | **74 passed / 0 failed / 6 ignored**（新增 `enable_smart_reports_trial_active_inside_trial`） |
| `cargo test -p nai-studio --lib --locked` | **110 passed / 0 failed**（新增 `enter_clears_the_previous_controller`） |
| 注入反证（移除 `TRIAL_ACTIVE` 拆分 / 移除 `self.audio = None`） | 两条新单测分别 panic，恢复后全绿 |
| `node --check scripts/check-p3-trial-real.mjs` | 通过 |
| `node --test tests/acceptance/*.test.{mjs,cjs}`（带 `NAI_*_PYTHON`） | 97 tests / **97 passed / 0 failed / 0 skipped** |
| `node --test tests/contracts/*.test.mjs tests/platform/platform-matrix.test.mjs` | **306 passed / 0 failed** |
| `node scripts/check-workbench-architecture.mjs` | 通过（命令目录 38 条；历史面保留 490 路径） |
| `node scripts/check-acceptance-registry.mjs` | 34 ACC / **3 passed / 1 blocked / 30 pending**（未改 registry） |
| `openspec validate --all --strict --no-interactive` | **207 passed / 0 failed** |
| `cargo xtask check --secrets` | **4,031 文件 0 诊断** |
| `cargo xtask schema --check` | 35 capabilities / 327 protobuf messages，无漂移 |
| CI run `52791615860`（head `db670dbe1cada427bb3fa5446cd2cdbd9fd4102d`） | 双平台 `completed/success`，两个 job 各 24 步 `BAD []`（Ubuntu `16:27:20Z→16:35:28Z`、Windows `16:27:21Z→16:48:50Z`） |

## 5. 边界与未变项

- 34 ACC 判据与状态未改（TTS-02 仍待操作员试听）；4 个活动实施包未动。
- 未改真机脚本的断言口径以外的判据；未改命令面、权限表、proto、前端。
- 已裁定：CR-003 保持允许彩排期修订正式策略、CR-004 保持语义失败不归还评论、CR-005 已由 `voice-check` 诊断追踪闭合，详见 [方案 A 与 CR-003/004 裁定报告](2026-12-31-v61-p3-plan-a-and-cr003-cr004-adjudication.md)。
- 未能定位：CR-006（`stop` 后桥重开偶发异常）。
