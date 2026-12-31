# 2026-12-31 V6.1 P3 CR-006「stop 后桥重开」代码级归因与防复发取证

对 [P3 真实文本模型混答真机证据](2026-12-28-v61-p3-llm-real.md) §4.6 记录的 CR-006（迭代 run3 中 `live_inbox stop` 返回 `listening=false`，约 11 s 后 `bridge.log` 出现第二次 `start: base_port=8796 … connected port 61528`，随后 7 s `disconnected (lines=1)`，当时 `listening=true, voice_mode=false, voice:null`）做代码级溯源。结论是**宿主内部不存在 `stop` 后自动重开桥的路径**；二次 `start:` 只能来自显式启动命令，本轮补齐命令来源日志与「停止后不自重开」回归反证，使同类现象在复发时可直接定责。未改桥启停行为、命令面、权限表、契约、前端与 34 ACC。

## 1. 代码级证据链

| 事实 | 位置 | 说明 |
| --- | --- | --- |
| `start: base_port=8796 …` 只在 `Bridge::scan_subscription` 写出 | `crates/nai-studio/src/danmaku_bridge/mod.rs::scan_subscription`（log_line 一处） | 内部重连循环 `run_subscription` 只写 `connected port …` / `disconnected port …`，从不写 `start:` |
| `scan_subscription` 的生产入口只有一个 | `Bridge::start_with`（`address.port == PORT` 时） | 非 8796 走 `start_listener`（HTTP 入站），不写 `start:` |
| `start_with` 的生产调用点只有两处 | `apps/workbench-desktop/src/bin/inbox_runtime.rs::live_inbox_action`（`Start`/`StartVoice`/`StartChat`/`StartMixed`）；`apps/workbench-desktop/src/bin/commands/runtime.rs::trial_control("bridge_start")` | 后者属于彩排独立桥，不改变主收件箱 `listening`；`begin_program_live` 的自动起桥也经由 `live_inbox_action` 的 Start 家族 |
| `stop` 的清理是单向的 | `LiveInboxAction::Stop => inbox.close()`；`inbox.close()` 置 `self.bridge = None`；`impl Drop for Bridge` 置 `stop` 原子量 | `run_subscription` 每轮检查 `stop.load(Ordering::Acquire)`，无看门狗、无定时器、无端口文件监听线程负责拉起新桥 |

由上述四点可判定：**CR-006 不是宿主后台自动重开，也没有「stop 竞态导致旧线程自杀后重启」的代码路径**。观测到的 `voice_mode=false, listening=true` 与 `live_inbox {action:'start'}`（前端「开启弹幕接收」或等价外部命令）一致；前端一键纯语音回退（`ui/night/session.tsx` `oneClickRef` → `live_begin_audio`）会走 `StartVoice` 产生 `voice_mode=true`，与本例不符。2026-12-28 run3 的脚本 `activity.ndjson` 在 `stop` 后只记录了 `status`，没有记录外部 UI/操作员动作，因此**不宣称已定位具体发起人**，仅关闭「宿主内部自动重开」这一假设。

## 2. 本轮改动（仅诊断与回归，不改行为）

1. `crates/nai-studio/src/danmaku_bridge/mod.rs::log_line` 公开为 `pub`，保留时间戳与既有 `start:`/`connected port`/`disconnected port` 格式（历史断言 `includes('start: base_port=8796 port_file=')` 继续有效）。
2. 在两条生产 `start_with` 调用点与 `Stop` 前写入命令归因行：
   - `command: live_inbox <Start|StartVoice|StartChat|StartMixed>`
   - `command: live_inbox Stop`
   - `command: trial_control bridge_start`
   于是任何后续二次 `start:` 若由命令驱动，均与紧邻的 `command:` 行一一对应；若出现无 `command:` 的 `start:`，则说明存在未登记的新代码路径，需另案排查。
3. `LiveInboxAction` 增加 `#[derive(Debug)]` 供归因日志使用。
4. 新增回归测试 `danmaku_bridge::stop_does_not_reopen_subscription_bridge`：订阅桥连接一次后断开、端口文件改写为仍可接受连接的新端口、再 `drop(bridge)`；等待 1200 ms（覆盖重连循环首个 1 s 退避）后断言新端口无连接，且日志中 `command: test_start` 与 `connected port` 均恰为 1。
   - **注入反证**：临时把 `impl Drop for Bridge` 的 `stop.store(true)` 置空后，新测试在「stopped bridge must not reconnect to the port file」处失败（旧订阅线程重连新端口）；恢复后通过。

## 3. 验证读数

| 检查 | 结果 |
| --- | --- |
| 新回归测试 + 注入反证 | red（禁用 Drop 停止信号）→ green（恢复） |
| `cargo test -p nai-studio --lib -- --test-threads=1` | **112 passed / 0 failed**（含新增 1 条） |
| `cargo test --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-workbench` | **77 passed / 0 failed / 6 ignored** |
| `nai-studio` 与桌面 clippy `-D warnings` / 改动文件 rustfmt | 0 警告 / 通过 |
| 真机 `scripts/check-p3-bridge-real.mjs`（`cr006-bridge-attribution1`） | **177/177**；`danmaku-bridge.log` 首行 `command: live_inbox StartVoice`，紧随 `start: base_port=8796 …` |
| 真机 `scripts/check-p3-llm-real.mjs`（`cr006-llm-attribution1`，旧根只读播种） | **30/30**（56,891 ms）；`bridge.log`：`command: live_inbox StartVoice` → `start:` → `connected port 55387` → `command: live_inbox Stop` → `disconnected port 55387`，全程无二次 `start:` |
| 真机 `scripts/check-p3-trial-real.mjs`（`cr006-trial-attribution1`） | **128/128**（54,545 ms）；同一 `bridge.log` 中 `command: trial_control bridge_start` ×2 与 `command: live_inbox StartVoice` ×1 均精确归因 |
| 真机 `scripts/check-p3-permission-real.mjs`（`cr006-perm-attribution1`） | **51/51**（48,079 ms） |

**既有偶发不稳定的如实记录**：并行运行 `nai-studio --lib` 时，既有测试 `danmaku_bridge::subscription_reconnect_revokes_stale_candidates` 约 1/5 次命中 5 s deadline（`--skip stop_does_not_reopen_subscription_bridge` 时同样复现，串行 `--test-threads=1` 112/112 全过）。该测试本轮未改动，按既有超时抖动记录，不宣称已根治。

## 3.1 CI 实测（2026-12-31）

| 提交 | run | 结果 |
| --- | --- | --- |
| `d980f54`（前序短句塌缩定位，docs-only） | `52877528156` | 双平台 `completed/success`（Ubuntu `01:18:34Z→01:29:42Z`、Windows `01:18:34Z→01:46:55Z`，各 24 步无失败步骤），已回填前序报告 |
| `c60b508`（本轮代码+报告） | `52889334004` | 双平台 `completed/success`（`02:50:44Z→03:18:45Z`，Ubuntu 与 Windows 各 24 步无失败步骤） |
| `d020e1d`（补充四项真机读数的 docs-only 回填） | `52890890179` | Ubuntu `success`；Windows `foundation` 的「Workbench engineering scope」步骤失败，注解显示 `node --test tests/acceptance/*.test.cjs` **76 pass / 1 fail**（8,465 ms）后 `cargo xtask check --profile workbench` 退出 1。本地同命令 **77/77**，且 `tests/acceptance/*.test.cjs` 均不读取 `docs/` 或工程档案；完整步骤日志下载需仓库管理员权限（API 403），失败用例名未确认，按 Windows runner 环境抖动如实记录、不宣称已根因 |
| `fa0b7bf`（CI 实测回填） | `52893463754` | **Success**（总时长 33m 17s）；上述 Windows 单点失败未复现 |

## 4. 结论与后续判据

- **CR-006 收敛**：从「未定位、无法排除宿主自动重开」收敛为「宿主内部无自动重开路径；二次 `start:` 必有显式命令；本例最可能是非语音 `start` 外部命令，具体发起人无日志可证」。
- **复发判据**：若 `stop` 后再见 `start:`，先看紧邻的 `command:` 行——有行即按对应命令/UI 入口排查；无行则属未登记启动路径，需新立项。
- 其余待定不变：CR-003/004 规格裁定；`ACC-V561-TTS-02` 待操作员试听 5 段 WAV；短句 TTS 确定性塌缩方案 A（策略最小输出字数）待操作员裁定；30 项 ACC 与 4 个活动实施包待真实平台场次；`SETUP-01` 内存前提。
