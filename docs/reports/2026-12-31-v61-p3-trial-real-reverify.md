# 2026-12-31 V6.1 P3 私有彩排真机复验（宿主修复与 `audition=` 诊断同场取证）

承接 [CR-005 试听 `voice-check` 诊断闭环](2026-12-31-v61-p3-audition-trace-closure.md) §5 的明确下一步：重编桌面宿主 exe 至当前 HEAD 代码，重跑 `scripts/check-p3-trial-real.mjs`，一次真机复验此前多轮「只同步脚本期望、未重跑真机」的四项宿主修复，并采集 CR-005 新增的 `voice-check … audition=<seq> …` 诊断行。未改生产代码、命令面、权限表、proto、前端与 34 ACC 判据/状态；仅给取证脚本补两项只读诊断计数导出（`auditionLines` / `auditionCompletions`，不参与 `ok`）。

## 1. 前提与取证口径

| 项 | 读数 |
| --- | --- |
| 宿主二进制 | `target-windows/build/debug/nai-workbench.exe`，本轮重新编译（2026-12-31 02:38，`cargo build --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-workbench --locked`，`CARGO_TARGET_DIR=target-windows/build`）；`exeSha256=4363a2688988886e288a2e60658dbef412db7e778669d63c69124b29038b694e` |
| 为何必须重编 | 旧 exe 停留在 2026-12-30 09:03，不含 12-31 的 `EnableSmart`/`EnableAutoSpeak` 错误码拆分、`Trial::enter` 跨 epoch 控制器清理与 CR-005 宿主 stderr 透传；直接跑会测到旧代码 |
| TTS 与运行环境 | 本机 audiocpp CosyVoice3 `http://127.0.0.1:8080/health` → `status=ok, backend=cuda, models=1`；`NAI_WEBVIEW2_EXTRA_ARGS=--no-sandbox`；`NAI_AVATAR_PYTHON`/`NAI_CONTRACT_PYTHON` 指向 `target-windows/flashhead-venv/Scripts/python.exe` |
| 数据根与输出 | 隔离 `--data-root` 下 `target-windows/tmp/v61-p3-trial-real-reverify/`（不入库），保留 2026-12-28 的 `v61-p3-trial-real/` 历史证据不被覆盖 |
| 边界 | 聊天载荷为合成回环注入，隔离根无文本模型（语义仅验证 `LLM_NOT_CONFIGURED`）；**非真实平台评论、非 30 分钟混合场、非数字人**；宿主退出 `code=1` 为脚本 `killHost` 主动强杀收尾，`final.live_inbox_usable_after_trial` 与 `final.live_stop_ok` 均通过 |

## 2. 真机读数（连续两次）

| 场次 | 结果 | 耗时 | `stderr` |
| --- | --- | --- | --- |
| run1（脚本原版，新 exe） | `[p3-trial] ok checks=128 failed=0` | 70,190 ms | 2,523 B / 26 行，全部 `voice-check … audition=…` |
| run2（脚本补只读计数后，同 exe） | `[p3-trial] ok checks=128 failed=0` | 57,961 ms | 2,523 B / 26 行；`traceLines=26`、`auditionLines=26`、`auditionCompletions=5`、`completions=0` |

`completions=0` 属预期：在线收件链判据匹配 `event=\d+ completed=true`，而本场次只走试听链，全部为 `audition=<seq>` 命名空间；新增两项只读导出仅用于消除这一计数歧义，**不参与 `ok` 判定**。

## 3. 四项宿主修复的真机逐项对照

| 修复（提交） | 旧真机读数（2026-12-28） | 本轮真机读数 |
| --- | --- | --- |
| `live_inbox_action` trial 锁按动作收窄（`3817f59`） | `status` 在排练态转移瞬间可能 `BUSY` | `mutex.status_allowed` → `{listening:false, address:"http://127.0.0.1:54448"}`；128 项无 `BUSY` |
| `begin_program_live` 守卫前置（`0ee08be`） | 隔离根无授权参考时先报 `NARRATIVE_REFERENCE_UNAVAILABLE` | `mutex.live_begin_library_blocked` → `TRIAL_ACTIVE` |
| `EnableSmart`/`EnableAutoSpeak` 错误码拆分（`db670db`） | `BRIDGE_DISABLED` | `mutex.enable_smart_blocked`、`mutex.enable_auto_speak_blocked` 均 → `TRIAL_ACTIVE`（与 `Start*`/`Preview*`/`Confirm` 互斥语义一致） |
| `Trial::enter` 清上一控制器（`db670db`） | 第二次进入首帧残留上一控制器 `CANCELLED` | `second.status_after_enter` → `kind:"IDLE", busy:false`；`second.epoch_increments` `1→2`、旧 epoch 拒绝 `TRIAL_CLOSED` |

## 4. CR-005 试听诊断链真机证据

`exe.stderr.log` 26 行全部为匿名 `voice-check <wall_ms> audition=<seq> <code> kind=<n> busy=<bool> samples=<Option> played=<Option>`：0 行 `event=` / `permit=`、0 行非 trace stderr、0 panic，证明宿主严格过滤转发在生产同路径生效且未污染既有脚本判据。

| 阶段分布 | 读数 |
| --- | --- |
| 5 次真实试听完播 | `samples == played_samples`：`41163`（`faq`/`speakFaq`/`bridge` 各一次）、`129437`（`speak`）、`52976`（`followUpSeed`），合计 `305,902` 样本 ≈ 12.75 s @24 kHz；`playResults` 的 `ttsFirstPcmMs` 462–7,047 ms、`deviceFirstObservedMs` 922–8,215 ms、`terminalMs` 2,657–10,098 ms |
| 2 次取消 | `muteCancel` / `stopCancel`：`STOP_REQUESTED → CANCELLED`，`SOFTWARE_STOPPED`、`terminalMs=72 / 65`，`trial` 保持打开 |
| 诊断行 | 26 行中 5 行 `COMPLETED`、2 行 `STOP_REQUESTED` + 2 行 `CANCELLED`、其余 `PREPARING` / `TTS_PCM_READY` / `PLAYING`；`audition=1` 与 `audition=2` 两个请求序列均可见 |

## 5. 本地门控复核与边界

- `node --check scripts/check-p3-trial-real.mjs` 通过；验收 `97/97/0`、契约+平台 `306/306`、架构守卫通过（38 命令 / 历史面 490 路径）、`doc-links 22/22`、凭据扫描 **4,034 文件 0 诊断**、34 ACC 保持 `3 passed / 1 blocked / 30 pending`（详细读数见台账）。
- 本轮**未改任何生产代码**；`scripts/check-p3-trial-real.mjs` 的两处期望同步与只读计数导出均已由两次真机全绿验证。
- 剩余项不变：`ACC-V561-TTS-02` 待操作员试听 5 段 WAV；TTS-03/04 与 30 项 ACC 待真实平台场次；CR-003（彩排期是否允许修订正式策略）、CR-004（语义失败是否归还评论）待规格确认；CR-006（`stop` 后桥重开偶发异常）本轮 `mute`/`stop` + 桥停止/重开分支同样未复现、根因未定位。

## 6. CI 观测

| CI run | 结论 |
| --- | --- |
| `52815920641`（head `7496451`，本轮提交） | 双平台 `Success`，`2 jobs completed`、总时长 `25m 16s`；注解仅 Node.js 20 弃用提示（`foundation (ubuntu-24.04)` / `foundation (windows-latest)`），无失败 |
| `52814399872`（head `6275b9c`，前序 CR-005 回填提交） | 单次回填观测时为 `In progress`，本轮复查已双平台 `Success`（`2 jobs completed`、总时长 `28m 49s`，仅同一 Node.js 20 弃用提示） |
