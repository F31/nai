# 2026-12-27 V6.1 运行记录逐请求台账入口

## 1. 范围与结论

补齐 [P0 1.1 走查记录](2026-12-27-v61-p8-1-1-walkthrough.md) §2 与 §7 登记的缺口「运行记录页只有会话内操作日志，没有按请求 ID 的逐请求台账入口」。

在「复盘 → 运行记录」（`pages-ops.tsx` 的 `RunsPage`）新增「逐请求台账」卡片：读取既有 `v561_session_evidence` 命令的 `status` 列出当前场次与可追踪请求 ID，点击某个请求或输入请求 ID 后调用 `trace`，按后端真实 `TraceReport` 展示阶段链、终态、设备采样、调用与费用、所属场次。不改 Rust 源码、命令契约、权限清单与 OpenSpec 规格；记录事件、终止场次与脱敏导出仍由「直播复盘 → 复盘证据」（`SessionEvidencePanel`）提供，台账卡片只做只读查询与显式追踪。

## 2. 设计

- `apps/workbench-desktop/ui/night/ledger-model.ts`（纯逻辑，无 React/native 依赖，可单测）：
  - 类型 `TraceReport`/`TraceTerminal`/`TraceCalls`/`LedgerView` 按 `v561_session_evidence.rs` 的 `Serialize` 形状（`stages` 为 kebab-case 阶段数组，`terminal` 以 `kind` 标签区分 `returned`/`failed`/`pending`，`calls` 为 `CallSummary`）。
  - `stageChain(stages)` → `收件 → 决策 → 许可 → 设备采样 → 归位`（空数组显示「无阶段记录」，未知阶段原样显示）。
  - `terminalText(terminal)` → `已归位（本机）` / `失败于许可（OBS）` / `未完成，停留在设备采样`；`terminalTone` 映射 `green`/`amber`/无。
  - `samplesText` 区分 0 与未记录（`0 个` vs `未记录`）；`callsText` 输出 `调用 N（完成 X / 失败 Y）`；`sessionText` 输出 `场次 · 策略版本 · 进行中/终止原因`。
- `apps/workbench-desktop/ui/night/ledger.tsx`：`RequestLedger` 组件。
  - 挂载时在桌面宿主调用 `v561_session_evidence {action:'status'}`；`刷新` 按钮重新读取；浏览器预览（无 `__TAURI__`）不调用，只显示「逐请求台账仅在桌面宿主可用」说明。
  - 空态明示：无场次显示「尚未开始场次台账；在『直播复盘 → 复盘证据』开始场次并记录事件后，逐请求台账会出现在这里。」；有场次无请求显示「当前场次尚无请求记录…」。
  - 列出 `view.request_ids`，每行 `追踪` 按钮；亦可输入请求 ID（≤120 字符，与后端 `validate_request_id` 一致）后点 `追踪请求`。
  - 无场次时前端以 `EVIDENCE_NO_SESSION` 文案直接提示，不发出无意义的追踪；其余追踪失败原样显示后端错误（新增错误文案见 §3）。
  - 追踪结果区 `role="region" aria-label="请求追踪结果"`：请求 ID、阶段链、终态标签、设备采样、调用与费用（直接使用后端 `cost_display`，未知费用保持「费用未知/已知+未知」形态）、场次与策略版本。
- `apps/workbench-desktop/ui/night/pages-ops.tsx`：`RunsPage` 由单列改为 `.cols` 两列：左列保留「自主导演 · 最近 N 条」操作日志，右列嵌入 `<RequestLedger />`；顶栏「直播复盘 / 策略与异常演练」入口不变。
- `apps/workbench-desktop/ui/night/core.tsx`：补充 `EVIDENCE_NO_SESSION`、`EVIDENCE_SESSION_ENDED`、`EVIDENCE_SESSION_ACTIVE`、`EVIDENCE_REQUEST_INVALID`、`EVIDENCE_UNKNOWN_REQUEST`、`EVIDENCE_SALT_REQUIRED` 文案，避免证据命令错误回落到通用兜底文案；不改任何命令或参数。

## 3. 与现有证据面板的关系

| 能力 | 运行记录 · 逐请求台账（本轮新增） | 直播复盘 · 复盘证据（既有 `SessionEvidencePanel`） |
| --- | --- | --- |
| 命令 | `v561_session_evidence`（`status` / `trace`） | 同一命令（`status`/`start-session`/`terminate`/`record-event`/`record-call`/`trace`/`export-redacted`） |
| 用途 | 按请求查看当前场次的追踪结果与终态 | 开始/终止场次、记录阶段事件与调用、脱敏导出 |
| 写入 | 无（只读查询） | 有（记录/导出） |
| 错误文案 | 使用后端错误码映射（`EVIDENCE_*`） | 沿用同一 `message()` 映射，因此本轮新增文案对既有面板同样生效 |

未改 `v561_session_evidence.rs`、`v561_voice_workbench.rs`、`build.rs`、`permissions/` 与任何 OpenSpec 文件；`tests/v561/voice-desktop-boundary.test.cjs` 的闭世界断言（注册命令 ⊆ 构建清单 ∧ ⊆ 权限授予）继续要求零新增命令。

## 4. 验证

- **单元测试**：新增 `tests/v561/request-ledger-ui.test.cjs` 2 项：纯函数（阶段链、三种终态与未知终态、色调、采样 0 与未记录、调用摘要、场次进行中/终止/无场次）；静态接线（`RunsPage` 导入并渲染 `RequestLedger` 且为两列、`ledger.tsx` 只调用 `v561_session_evidence` 且 action 仅 `status`/`trace`、错误码文案已登记、后端仍注册 `v561_session_evidence` 且有 `Trace { request_id }`）。按既有口径 `NAI_CONTRACT_PYTHON=… CARGO_TARGET_DIR=target-windows/build node --test tests/v561/*.test.cjs` → **20 passed / 0 failed**（上一轮 18 项 + 本轮 2 项）。
- **双宿主 16 页走查**：`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-pages.mjs --host both --out target-windows/tmp/v61-pages-ledger3` → **32/32 clean**（browser 16/16 + webview2 16/16，溢出/遮挡/异常 0；运行记录页 2 张卡片；browser 断言离线说明「逐请求台账仅在桌面宿主可用」，WebView2 干净数据根断言空态说明「尚未开始场次台账」）。
- **真实 WebView2 台账场景**（`runLedgerScenario`，`ledger.ok:true`）：空数据根进入运行记录 → 空态说明出现；输入请求在无场次时追踪 → 显示「尚未开始场次台账；请先到直播复盘开始场次。」；切到直播复盘 → 开始场次 `night-ledger-1`（策略版本 1）→ 记录 `req-ledger-1` 的 `received` 与 `returned` 阶段事件 → 回到运行记录 → 列表出现 `req-ledger-1` 并点击「追踪」→ 结果区显示「收件 → 归位 / 已归位（本机）/ 设备采样未记录 / 调用 0（完成 0 / 失败 0）· 未调用 / night-ledger-1 · 策略版本 1」；再追踪不存在的 `req-missing` → 显示「当前场次没有这个请求 ID；请核对后重试。」。追踪结果截图 `target-windows/tmp/v61-pages-ledger3/ledger-trace.png`。
- **守卫回归**：同一轮 WebView2 `runGuardScenario` 仍 `guard.ok:true`（未受影响）；双宿主视口复测 **36/36**（browser 18 + webview2 18，`target-windows/tmp/v61-night-ui-both5/`，溢出/越界/遮挡/异常 0）。
- **构建与门控**：`node scripts/build-v561-voice.mjs` → **64 模块**（上轮 62 + `ledger.tsx`/`ledger-model.ts`），重编 `nai-v561-voice-workbench.exe`（19.68s，内嵌新前端后 WebView2 才读到）；`node scripts/workbench-frontend.mjs` 通过；`cargo clippy --bin nai-v561-voice-workbench --tests -- -D warnings` 通过（12.50s）；桌面串行 **165 passed / 0 failed / 6 ignored**；`cargo xtask schema --check` **35 capabilities / 327 messages 无漂移**（需将 `target-windows/tool-cache/windows-tools/protoc-21.12-win64/bin` 加入 `PATH`，否则 `install protoc 3.21.12: program not found`）；`cargo xtask check --secrets` **4041 文件 0 诊断**；OpenSpec `validate --all --strict` **205 passed / 0 failed**；`check-v561-registry.mjs` **34 ACC 2/1/31**（未改 registry）；`git diff --check` CLEAN。本机 `cargo xtask check --profile workbench` 仍停在已知 symlink 特权用例，以 CI 同参为准（本轮未改）。

## 5. 边界

- 台账展示的是复盘证据存储中已记录的阶段/调用数据，不生成真实设备回执；设备时钟停止、模型卡死等真机故障注入证据（`add-unattended-safety` 2.3）仍待操作员。
- 台账不展示评论正文或身份字段；脱敏导出仍在直播复盘页执行。
- 运行记录页的操作日志（`s.logs`）仍为会话内内存记录（最多 150 条），与逐请求台账是两套数据，未合并。

## 6. 提交与 CI

- 提交 `7a138ba`（`feat(v61): add request-level ledger entry to runs page`，10 文件 +414 −20：`ledger-model.ts`、`ledger.tsx`、`pages-ops.tsx`、`core.tsx`、`scripts/check-v561-pages.mjs`、`tests/v561/request-ledger-ui.test.cjs`、本报告、走查记录、runbook、计划顶部）已推送 `5d1b717..7a138ba`，远端 `main` 与本地一致（`7a138bac14977f5aab18cfc0c19d84113ac6a47f`）。
- CI run `52037665430` 双平台 `completed/success`（head `7a138bac…`）：Ubuntu `01:24:11Z→01:31:22Z`、Windows `01:24:11Z→01:58:41Z`，各 22 步 `BAD []`；step 12「Workbench engineering scope」双平台 success（Ubuntu `01:25:09Z→01:30:29Z`、Windows `01:26:22Z→01:46:44Z`）。观测窗口 `01:24:15Z→02:01:29Z`，期间无匿名配额缺失。
