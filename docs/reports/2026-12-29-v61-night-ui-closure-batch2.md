# 2026-12-29 V6.1 夜航工作台闭合第二批（恢复自动 / 顶栏安全状态回填）

承接 [闭合第一批](2026-12-28-v61-night-ui-closure-batch1.md) 遗留的 P0「恢复自动」，经用户批准后落地。本批在**既有** `live_safety` 命令上增加 `resume` 动作，不改命令名、权限清单、`build.rs` 派生 manifest、protobuf/OpenSpec、`tests/v561/registry.yaml` 与 34 项 ACC；命令目录 38 条不变，仅补 `live_inbox` 的 `ui` 入口声明（`ui/night/session.tsx`）。

## 1. 宿主语义

- `apps/workbench-desktop/src/bin/inbox_runtime.rs::LiveSafetyAction` 增 `Resume`，`apply_safety` 分派：
  - `Mute` / `Takeover` 保持原语义：置对应闭锁、撤权、取消语义判定、关闭 `automatic_voice`，并停止在飞语音。
  - `Resume` 只清除 `director.set_muted(false)` 与 `director.set_takeover(false)`，返回带当前闭锁与 `epoch` 的 `LiveSafetyReceipt`；**不**伪造在途许可、**不**改动 `auto_speak`/`smart_review`/`automatic_voice`、**不**重启已停声音。
- `apps/workbench-desktop/src/bin/workbench.rs::live_safety` 仅在非 `Resume` 时停止在飞 controller，避免恢复动作误停当前输出。
- 新增单测 `live_inbox_tests::safety_resume_releases_both_latches_without_fabricating_a_permit`：验证静音+接管两道闭锁可由一次 `Resume` 解除、`active_permit` 仍为空、解除后可重新授予新许可、重复 `Resume` 幂等且不改自动播报标志。

## 2. 前端语义

- `session.tsx`：`SafetyState` 增 `autoSpeak`/`smartReview`，`SafetyAction` 增 `'resume'`；新增 `refreshSafetyStatus()` 以 `TIMING.safetyStatus`（1 s）轮询 `live_inbox {action:'status'}` 回填 `muted`/`takeover`/`auto_speak`/`smart_review`，超时或 `BUSY` 保留上次回执，避免其他入口触发的闭锁在界面上显示为已解除。
- `applySafety('resume')` 以 `safetyInvoke` 等待回执；提示按回填的自动播报状态区分「自动播报继续」与「自动播报未开启，可在实时互动重新开启」，不宣称已自动恢复未开启的功能。
- `shell.tsx` 顶栏安全簇在 `muted || takeover` 时显示「恢复自动」按钮，并对已静音/已接管按钮禁用重复操作；`live.tsx` 传输条同步提供恢复图标按钮并更新静音 tooltip；`styles/panels.css` 增 `.headtools .safety .resume` 配色。

## 3. 读数

| 检查 | 结果 |
| --- | --- |
| `cargo test --offline --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-workbench safety_ -- --test-threads=1` | **2/2**（含新增 resume 单测） |
| `tsc --noEmit -p apps/workbench-desktop/tsconfig.json` | 0 错 |
| `node scripts/build-workbench-ui.mjs` | 通过（vite 5.77 s，CSS 29.15 kB / JS 467.69 kB） |
| `node scripts/check-workbench-architecture.mjs` / `node scripts/workbench-commands.mjs --check` | 通过（38/38/38/37，无漂移） |
| `NAI_CONTRACT_PYTHON=… node --test tests/v561/*.test.cjs` | **71/71** |
| `NAI_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-workbench-pages.mjs --host webview2` | **16/16 clean**，runtime exceptions 0，unsaved-leave guard / request ledger / skills state / policy trial / persona trial 全 `ok` |

未改生产命令面/权限/契约/34 ACC；顶栏回填的真实宿主闭环与「恢复自动」按钮交互已在 [第三批报告](2026-12-29-v61-night-ui-closure-batch3.md) 中以 WebView2 探针与双平台 CI（run `52509155775`）验证通过。
