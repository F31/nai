# 2026-12-29 V6.1 工作台轻量、性能与脚本复用（阶段 6）

## 1. 目标与边界

按 [去版本化与架构重构规划](../architecture/studio-deversioning-and-modularity-plan.md) 阶段 6 执行收口：集中运行时标识常量、修复只读 `status` 命令的写库副作用、抽出 12 个巡检/真机脚本共用的 `scripts/lib/workbench-harness.mjs`。命令面（38 条）、契约、权限、DOM 与 34 ACC 不变。

## 2. 提交

| 提交 | 内容 |
| --- | --- |
| `67def2c` | 新增 `crates/nai-contracts/src/identifiers.rs`（6 个可执行名、3 个可执行 stem、管道前缀、数据根目录名、默认端口与默认桥地址、capability/窗口/环境变量名）；桌面/宿主/引擎/`nai-studio` 的进程名、管道前缀、默认端口与数据根字面量改引用常量；前端 `DEFAULT_BRIDGE_ADDRESS` 收口、`workbench.html` 标题改为 `nai · 夜航工作台` |
| `e30d886` | 修复读接口写库：`unattended_safety` 与 `playback_checkpoint_command` 的 `Status` 分支不再写回 SQLite；读写函数返回「打开快照」，写路径以该快照做 CAS，去掉写前重读；新增 `scripts/measure-workbench-status.mjs` 真机测量脚本 |
| `393a4fe` | `tests/v561/device-level-ui.test.cjs` 的 CSS 读取面同步到 `workbench.css` + `night/styles/*.css`（断言不变，修复阶段 5c 拆 CSS 后的读取面遗漏） |
| `bcc4cff` | 新增 `scripts/lib/workbench-harness.mjs`（静态服务、`option`/`sleep`/`freePort`、CDP 客户端、Chrome/WebView2 启动与清理、目标/外壳等待、按钮与页签点击）；12 个脚本（`check-workbench-pages`、`check-workbench-viewports`、`check-v561-p2/p3/p4/p5/p6/p8-*`）删除各自副本改用共享底座，净减 1,099 行（+276 / −1,375） |
| `61457c2` | 补全残留管道字面量：`workbench-engine::v561_continuous_session` 与 `public-output-keeper::v561_stream_audio_output` 改用 `STREAM_PIPE_PREFIX` |
| `8bc97b0` | 新增 `ui/night/timing.ts`（`TIMING`：live/trial/bridge/faq/safety 轮询、inbox 兜底与看门狗、时钟/提示/录音上限、策略读超时与重试、安全回执超时、退避上限），替换 `api.ts`/`core.tsx`/`live.tsx`/`panels-*`/`policy-trial.tsx`/`session.tsx`/`usePolling.ts` 中的散落字面量 |

## 3. 关键设计

- **常量单一来源**：`nai_contracts::identifiers` 只依赖 std，位于依赖叶层，任何域/适配器/引擎都可引用；`v561_live_control.exe` 与数据根 `nai-v561` 按 ADR 0211 作为冻结历史标识保留并附注释与单测。
- **读接口零写入**：此前 `Status` 虽然只读，但命令尾部无条件 `save_*`；`compare_workbench_setting` 即使值未变也会 `UPDATE settings SET value_json=?, updated_at=?`，导致 1 Hz 轮询每秒一次写事务。修复后 `Status` 直接返回内存态且不触碰 SQLite；写分支继续用命令入口读取的 `expected` 快照做 CAS，保持原有冲突语义与错误码。
- **共享 harness 的边界**：只收口浏览器/WebView2 启动、CDP 传输、静态服务与外壳等待；每个脚本保留自己的断言、场景编排与证据输出。`waitForShell` 通过 `readyExpression` 区分浏览器（`#side .rail`）与真机（`__TAURI__` + rail）；`Cdp.connect` 回传 20 s 超时以保持巡检脚本原有阈值。`launchWebView2` 支持调用方持有 `LOCALAPPDATA`（视口脚本沿用 `out/webview2-localappdata`）。

## 4. 测量（命令级，真机 WebView2，隔离数据根）

测量脚本：`node scripts/measure-workbench-status.mjs --polls 12`；在修复前（暂存 `e30d886` 后重建 exe）与修复后同一脚本、同一 `--polls 12` 各跑一次。每轮间隔 1 s，读取 `settings.updated_at` 判定写库。

| 命令（`action: status`） | 修复前写次数 | 修复后写次数 | 修复前延迟 p50 / p95 / mean | 修复后延迟 p50 / p95 / mean |
| --- | --- | --- | --- | --- |
| `unattended_safety` | 12 / 12 次轮询 | **0 / 12** | 32.3 / 35.1 / 31.25 ms | **10.2 / 13.2 / 10.53 ms** |
| `playback_checkpoint_command` | 12 / 12 次轮询 | **0 / 12** | 31.5 / 32.9 / 30.41 ms | **10.7 / 17.3 / 11.36 ms** |

- 24 次 `status` 轮询的 SQLite 写入：**24 → 0**（1 Hz 轮询下每秒写事务 1 → 0）。
- 单次命令延迟中位数下降约 68%（约 3.1×），来自去掉「读连接 + 写连接 + UPDATE」的两跳 I/O；该读数随测试机与调试构建波动，写次数是本项主判据。

## 5. 验证读数

| 项 | 读数 |
| --- | --- |
| 桌面串行 `--bin nai-workbench` | **67 passed / 0 failed / 6 ignored**（与阶段 5 基线一致） |
| `cargo clippy` 桌面 bins / engine / keeper | 0 告警（`-D warnings`） |
| `tsc --noEmit -p apps/workbench-desktop/tsconfig.json` | 通过 |
| `node scripts/check-workbench-architecture.mjs` | 通过：38 条命令（注册 38 / manifest 38 / 授权 38 / 前端字面量 37） |
| `node scripts/workbench-commands.mjs --check` | 38 条命令、4 组权限无漂移 |
| `node --test tests/contracts/{workbench-source,foundation,preparation,publication,workbench-ci}.test.mjs` | **21 passed / 0 failed** |
| `node --test tests/v561/*.test.cjs` | **71 passed / 0 failed** |
| 双宿主走查 `--host both` | **32/32 clean**，runtime exceptions 0 |
| 双宿主视口 `--host both` | **36/36 通过**，runtime exceptions 0 |
| 双平台 CI（run `52401270484`，head `8bc97b0`） | Windows / Ubuntu 均 `completed/success`，各 24 步 `BAD []`（Ubuntu `22:41:31Z→22:52:24Z`、Windows `22:41:31Z→23:16:32Z`） |
| 前端构建（含 `timing.ts`） | `workbench-B_wQnIZC.js` 466.59 kB / gzip 144.62 kB、`workbench-CT3tAG2A.css` 41.20 kB / gzip 10.47 kB |
| 真机 P5 `check-v561-p5-memory-real.mjs`（harness 接入后） | **`[p5] ok 110 checks`** |
| 测量脚本冒烟 `--polls 3` | 两命令均为 0 写、0 失败 |
| `git diff --check` | CLEAN |

## 6. 遗留与后续

- 阶段 0–6 全部落地；后续两项可选项（其他读命令的写库审计、CSS 死选择器保守清理）已于同日收尾，见 [报告 2026-12-29 V6.1 读路径写库审计与 CSS 死选择器清理](2026-12-29-v61-workbench-read-path-and-css-cleanup.md)。
- 真机 12 脚本中 `p2/p3/p4/p6/p8` 依赖外部服务/较长场景，本阶段只跑了 P5（110 项）与双宿主走查/视口；其断言与证据输出未改，仅共享启动与 CDP 底座。
