# 2026-12-31 V6.1 P3 CR-005 试听路径 `voice-check` 诊断闭环

承接 [2026-12-31 P3 剩余评审项复核](2026-12-31-v61-p3-trial-review-closure.md) §1 的 CR-005（🟡 技术债）：试听子进程在 `NAI_TRACE_VOICE=1` 下无 `voice-check` 输出且引擎 `audition_control` 未实现该 trace。本轮为引擎侧补齐匿名诊断行，并在宿主侧实现受控 env / stderr 透传与严格过滤，使试听链与在线收件链共用 `voice-check` 诊断通道。未改命令面、权限表、proto、前端、34 ACC 判据与状态；**未重跑真机脚本**。

## 1. 引擎侧：匿名 `voice-check` 诊断输出

- **位置**：`apps/workbench-engine/src/live/audition_control.rs:53-130`（`emit_timed` / `emit_event_to` / `trace_timed`）。
- **接线**：`emit_timed` 构造 protobuf `Event` 后交给三参数 `emit_event_to(out, event, diagnostics)`（避免 clippy `too_many_arguments`），它是 `audition_control` 所有 `Event`（`PREPARING`/`STREAMING`、`TTS_PCM_READY`、`PLAYING`、`STOP_REQUESTED`、`INTERJECT_*`、`COMPLETED`/`CANCELLED`/`Failed` 等）的唯一出口。仅在 `out.try_send(...)` 成功后写诊断行，避免把发送失败的状态伪报为已发出。
- **门控**：仅 `cfg(debug_assertions)` 且父进程显式 `NAI_TRACE_VOICE=1` 生效；release 构建不产生诊断输出。
- **格式**：`voice-check <wall_ms> audition=<sequence> <code> kind=<kind> busy=<bool> samples=<Option<u64>> played=<Option<u64>>`。只含匿名请求序号与计数，不含请求文本、观众数据、模型输出、路径或凭据；`audition=` 与宿主 `event=`/`permit=` 为不同 id 空间，不污染既有 `completed=` / `stages=` / `chat=` 解析。

## 2. 宿主侧：受控 env 与 stderr 过滤转发

- **位置**：`crates/nai-workbench-host/src/audition_supervisor.rs:287-365, 482-508`（`MAX_DIAGNOSTIC_LINE`、`is_voice_check_line`、`forward_diagnostics`、`supervise`）。
- **受控 env**：保持 `env_clear()` 与 `SystemRoot`/`WINDIR` 白名单不变；仅当宿主处于 debug 构建且 `NAI_TRACE_VOICE=1` 时，向试听子进程单独注入 `NAI_TRACE_VOICE=1`，不透传其它环境变量。
- **受控 stderr**：未开启 trace 时维持 `Stdio::null()`（生产行为零变化）；开启时 `Stdio::piped()` 并由独立读线程逐行转发到宿主 stderr。转发前用 `is_voice_check_line` 校验严格形状（`voice-check <纯数字> audition=<纯数字> <stage…>`、行长 ≤ 512 字节、仅允许安全字符集），其余任意子进程 stderr（如 `NAI_AUDITION_CONTROL_FAILED`）与超长行一律丢弃，避免不可信输出或凭据污染宿主日志。诊断线程纳入原有 100 ms 有界等待并在结束时 join，防止管道阻塞或线程泄漏。
- **脚本兼容**：`scripts/check-p3-trial-real.mjs` 的 `completions` 只匹配 `event=\d+ completed=true`、`check-p8-baseline.mjs` 只匹配 `voice-check \d+ event=\d+ …`，新增 `audition=` 行不会改变任何既有判据读数，仅增加 `traceLines` 诊断计数；本轮 `node --check scripts/check-p3-trial-real.mjs` 通过。

## 3. 回归单测与注入反证

| 测试 | 断言 |
| --- | --- |
| `live::audition_control::trace_tests::audition_trace_is_anonymous_and_matches_host_voice_check_shape` | `trace_timed` 行结构与宿主 `voice-check` 形状一致，字段不含正文 |
| `live::audition_control::trace_tests::emit_event_writes_diagnostics_only_when_a_sink_is_supplied` | `emit_event_to` 有 sink 时写出 `voice-check`、无 sink 时静默，protobuf Event 正常发出 |
| `audition_supervisor::diagnostics_tests::forwards_only_short_voice_check_lines` | 仅转发 2 条合法 `audition=` 行；丢弃 `NAI_AUDITION_CONTROL_FAILED` 与 `secret=` 行 |
| `audition_supervisor::diagnostics_tests::drops_oversized_diagnostic_lines` | 超过 512 字节的 `voice-check` 行被丢弃 |

- **反证 A**：临时注释 `emit_event_to` 中 `trace_timed(sink, &event)` 接线，`emit_event_writes_diagnostics_only_when_a_sink_is_supplied` 在 `contains("voice-check ")` 处 panic；恢复后通过。
- **反证 B**：临时把宿主过滤改为 `line.starts_with("voice-check ")`，`forwards_only_short_voice_check_lines` 以 `left: 3 / right: 2` 失败并泄漏 `secret=`；恢复严格校验后通过。

## 4. 验证（2026-12-31，本机 Windows）

| 检查 | 结果 |
| --- | --- |
| `cargo test -p nai-workbench-engine --lib --locked`（带 `NAI_AVATAR_PYTHON`） | **149 passed / 0 failed / 10 ignored**（新增 2 条 trace 单测） |
| `cargo test -p nai-workbench-host --lib --locked` | **23 passed / 0 failed**（新增 2 条 diagnostics 单测） |
| `cargo test --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-workbench --locked` | **74 passed / 0 failed / 6 ignored** |
| `cargo test -p nai-studio --lib --locked` | 首次并发全量运行 1 项网络/端口类偶发失败，单独复跑 **110 passed / 0 failed** |
| `node --test tests/acceptance/*.test.{mjs,cjs}`（带 `NAI_*_PYTHON`） | **97 passed / 0 failed / 0 skipped** |
| `node --test tests/contracts/*.test.mjs tests/platform/platform-matrix.test.mjs` | **306 passed / 0 failed** |
| `node scripts/check-workbench-architecture.mjs` | 通过（命令目录 38 条；历史面保留 490 路径） |
| `node scripts/workbench-commands.mjs --check` / `node scripts/check-acceptance-registry.mjs` | 38 命令 / 4 组权限无漂移；34 ACC 保持 `3 passed / 1 blocked / 30 pending` |
| `openspec validate --all --strict --no-interactive` | **207 passed / 0 failed** |
| `cargo xtask check --secrets` | **4,033 文件 0 诊断** |
| `cargo check -p nai-workbench-engine --release --locked` / `-p nai-workbench-host --release --locked` | 均通过、0 警告（`#[cfg(not(debug_assertions))]` 分支已覆盖） |
| `cargo test -p nai-workbench-engine --test foundation --locked` | **25 passed / 0 failed / 10 ignored** |
| `cargo xtask schema --check` | 本机需显式 `PROTOC` 指向钉住版 3.21.12；目录读数 `35 capabilities / 327 protobuf messages` 无漂移，生成阶段止于本机已知 `CosyVoice DTO rustfmt failed` 格式化环境差异（见 [元门控重启报告](2026-12-29-v61-meta-gate-restart.md) §9），以 CI 为准 |
| `node --check scripts/check-p3-trial-real.mjs` | 通过（脚本未改） |
| CI run `52799502905`（head `af240ce`） | `ubuntu-24.04` 在 `apps/workbench-engine/tests/foundation.rs` 失败 2 项：`killed_dispatch_owner_recovers_unknown_and_never_resends`（8 s 等待 `RF02_DISPATCH_INTENT_DURABLE` 超时）与 `oversized_truncated_and_malformed_frames_are_typed_refusals`（6 s `recv_timeout` 超时），其余 12 项通过；本轮 diff 仅涉及 `audition_control.rs` 与 `audition_supervisor.rs`，未触及 foundation 进程/IPC 链，本机同套件 **25/0/10** 通过，判为 CI 负载下超时、待重跑确认，不宣称已复现或已修复 |
| CI run `52803311819`（head `29a425e`） | 双平台 `cargo clippy … -- -D warnings` 失败：本轮新增 `emit_timed_to` 8 个参数触发 `clippy::too_many_arguments`（8/7）。已重构为 `emit_timed` 构造 `Event` + 三参数 `emit_event_to(out, event, diagnostics)`；本地复现命令 `cargo clippy -p nai-foundation-sqlite -p nai-runtime-core -p nai-workbench-engine -p nai-workbench-host -p nai-studio -p nai-public-output-keeper -p nai-llm-openai --lib --bins --locked -- -D warnings` 由失败转为 0 警告通过，引擎单测 **149/0/10** 后重推复验 |
| CI run `52808660571`（head `6582682`，最终代码提交） | 双平台 `completed/success`，`2 jobs completed`、总时长 `30m 35s`，仅 Node 20 弃用提示，无失败注解；引擎单测 149/0/10、宿主 23/0、clippy `-D warnings` 0 警告与全部契约/平台门控在 CI 复验通过 |
| 前序 CI run `52795812901`（head `2e9f15a`） | 双平台 `completed/success`（上一轮回填提交观测已闭合） |

## 5. 边界与未变项

- 34 ACC 判据与状态未改（`ACC-V561-TTS-02` 仍待操作员试听）；4 个活动实施包未动；命令面、权限表、proto、前端未动。
- **本轮未重跑任何真机脚本**；新 `audition=` 行尚未取得真机读数，下一轮 `check-p3-trial-real.mjs` 执行时可按 `voice-check <ms> audition=<seq> …` 观察试听各状态与延迟，不把本轮本地单测视为真机证据。
- 其余评审结论不变：CR-003（彩排期是否允许修订正式策略）、CR-004（语义失败是否归还评论）待规格确认；CR-006（`stop` 后桥重开偶发异常）未复现、根因未定位。
