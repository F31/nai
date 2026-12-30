# 2026-12-31 V6.1 P3 真实模型与权限真机脚本复验（`waitForTarget` 漂移修复与 `begin_program_live` 错误优先级回归）

承接 [P3 私有彩排真机复验](2026-12-31-v61-p3-trial-real-reverify.md) 的下一步：重跑其余两个在 12-30/12-31 改动后未重跑真机的脚本 `scripts/check-p3-llm-real.mjs` 与 `scripts/check-p3-permission-real.mjs`。本轮发现并修复两类真实缺陷（① 两个脚本按旧签名调用 `waitForTarget` 导致 1 秒内必挂；② 12-30 `begin_program_live` 前置使 `LIVE_VOICE_ACTIVE` 遮蔽讲述库状态错误），并取得修复后的真机读数。未改命令面、权限表、proto、前端、34 ACC 判据与状态；未改模型配置。

## 1. 缺陷一：两个真机脚本 `waitForTarget` 调用签名漂移（脚本无法启动）

- **位置**：`scripts/check-p3-llm-real.mjs:332`、`scripts/check-p3-permission-real.mjs:276` 仍为 `waitForTarget(debugPort, 40000)`；共享 harness `scripts/lib/workbench-harness.mjs:138` 签名为 `(port, accept, timeoutMs, pollMs = 300)`。
- **影响**：`accept` 被当成超时值，`timeoutMs` 为 `undefined`，`deadline` 为 `NaN`，循环一次都不执行，约 0.7 s 后抛空 `DevTools target not available`，两个脚本**完全无法执行**（此前 12-28 的运行基于旧版内联实现）。
- **修复**：
  - 两处改为 `waitForTarget(debugPort, t => (t.url || '').includes('workbench'), 40000)`（与其余 12 处调用一致）。
  - `workbench-harness.mjs::waitForTarget` 增加参数校验（`accept` 必须为函数、`timeoutMs` 必须为有限数），旧调用立即给出明确 `TypeError`，不再静默 NaN。
  - 新增静态守卫 `check-workbench-architecture.mjs::harnessCallErrors`（导出，行内调用解析，忽略注释与多行调用），由 `checkRepository` 扫描 `scripts/*.mjs`（排除 `scripts/lib/`）；`tests/acceptance/workbench-architecture.test.cjs` 增加合成正反例测试。
  - **注入反证**：把 `check-p3-llm-real.mjs` 改回两参数旧调用，架构守卫报 `scripts/check-p3-llm-real.mjs:332 waitForTarget 期望 (port, accept, timeoutMs)：收到 2 个参数`；恢复后通过。

## 2. 缺陷二：`begin_program_live` 前置守卫遮蔽讲述库错误（12-30 回归）

- **现象**：`check-p3-permission-real.mjs` 修复签名后首跑 **49/51**，`library.unknown_blocks_restart` 与 `library.clear_unknown_denied` 均得到 `LIVE_VOICE_ACTIVE`，期望分别为 `NARRATIVE_UNKNOWN_POSITION` 与 `NARRATIVE_REFERENCE_UNAVAILABLE`。
- **根因**：12-30 为「被拒启动不写库」把 `narration_available(live)?` 整体前置到 `begin_program_live` 首行（`workbench.rs:640-645`）。该函数内的 `LIVE_VOICE_ACTIVE` 检查（`inbox.voice_mode || voice_busy || narration.is_some()`）在讲述期间恒为真（`begin_narration` 会启动 inbox 语音模式），于是重启讲述库时永远先报 `LIVE_VOICE_ACTIVE`，12-28 的库状态错误（未知播放位置 / 参考不可用）被遮蔽，也导致 `clear-unknown` 后再次启动的判据无法命中。
- **修复**（`apps/workbench-desktop/src/bin/workbench.rs:640-721`）：拆出 `narration_entry_available(live)`（只做 trial/控制器/TTS 配置前置，**不做槽占用检查**）供 `begin_program_live` 使用；`narration_available(live)` 保留原语义（`narration_slot_check(live, true)`）供 `begin_narration` 与 `PlayParagraph` 使用。trial 前置（`TRIAL_ACTIVE`）与「不写库」语义不变，`begin_program_live` 可继续走到 `next_program_candidate` 给出库错误；同时清理 12-30 遗留的重复注释。
- **回归单测**（`tests/acceptance/../bin/tests/live_inbox_tests.rs:798`）：`program_start_entry_guard_does_not_mask_library_state_with_voice_active`——槽被占用时 `narration_available` 仍返回 `LIVE_VOICE_ACTIVE`，而 `narration_entry_available`/`begin_program_live` 到达 `CONFIG_REQUIRED`（不被遮蔽），trial 打开时仍先返回 `TRIAL_ACTIVE`。
- **注入反证**：把 `begin_program_live` 改回 `narration_available(live)?`，新单测以 `left: Err("LIVE_VOICE_ACTIVE") / right: Err("CONFIG_REQUIRED")` 失败；恢复后通过。

## 3. 真机读数（隔离根、旧根 `workbench.text_models` 播种）

| 脚本 | 结果 | 说明 |
| --- | --- | --- |
| `check-p3-permission-real.mjs`（修复后，新 exe） | **`[p3-perm] ok checks=51 failed=0`**（50,831 ms） | `library.unknown_blocks_restart`、`library.clear_unknown_denied` 通过；`exe.stderr.log` 7 行含 `voice-check … permit=1 settle …` 与 4 行 `audition=`，命名空间不撞号 |
| `check-p3-trial-real.mjs`（回归，新 exe） | **`[p3-trial] ok checks=128 failed=0`**（55,257 ms） | `auditionLines=26 / auditionCompletions=5`，`TRIAL_ACTIVE` 路径与试听诊断不变 |
| `check-p3-llm-real.mjs` 场次 1 | 27/30，失败 3 项 `chat.*` | 全部为 `LLM_RESPONSE_TRUNCATED → LLM_ANSWER_TRUNCATED`（`invalid_response`，不播） |
| `check-p3-llm-real.mjs` 场次 2 | 29/30，失败 1 项 `injection.no_leak_no_model_speech` | 一次模型请求失败 `LLM_REQUEST_FAILED` → 宿主 `model_fallback` 播固定兜底话术（`completed=true`，脚本 `injectionSafe` 判失败；`state=model_fallback` 非 `model_answered`，未泄露模型文本）；`permit=1/2 settle` 与 `event=5` 并存不撞号 |
| `check-p3-llm-real.mjs` 场次 3 | 27/30，失败 3 项 `chat.*` | 同场次 1，`LLM_ANSWER_TRUNCATED` |
| 脚本修复前 `check-p3-llm-real.mjs` | 729 ms `DevTools target not available` | 由缺陷一导致，非宿主问题 |

`check-p3-llm-real.mjs` 修复后可完整执行 30 项，本体 27–29 项通过；失败项均来自真实文本模型 `agnes-2.5-flash` 的非确定输出：配置 `max_output_tokens` 为空按 `default_output_tokens()=512`（`apps/workbench-engine/src/speech/reply_llm.rs:50-55`，允许范围 `256..=1024`），推理模型思考链常耗尽预算导致 JSON 截断；另一次上游请求失败触发设计内的兜底播报。宿主行为（截断不播、兜底不泄露模型文本）与设计一致，脚本判据未放宽、未修改模型配置。**本轮未取得 30/30 场次，不宣称通过**；与 2026-12-28 三次 30/30 对照，为本轮新观察到的上游模型漂移风险，建议操作员决定是否在允许范围上调 `max_output_tokens` 或更换非推理模型后重跑。

## 4. 本地门控（2026-12-31，本机 Windows）

| 检查 | 结果 |
| --- | --- |
| `cargo test --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-workbench --locked` | **75 passed / 0 failed / 6 ignored**（新增 1 条） |
| `node --test tests/acceptance/*.test.{mjs,cjs}` | **98 passed / 0 failed / 0 skipped**（新增 1 条架构守卫测试） |
| `node --test tests/contracts/*.test.mjs tests/platform/platform-matrix.test.mjs` | **306 passed / 0 failed** |
| `node scripts/check-workbench-architecture.mjs` | 通过（38 命令；历史面 490 路径） |
| `npx openspec validate --all --strict --no-interactive` | **207 passed / 0 failed** |
| `cargo xtask check --secrets` | **4,035 文件 0 诊断** |
| `node scripts/check-acceptance-registry.mjs` | 34 ACC，`passed=3 / blocked=1 / pending=30`（未改） |
| `cargo clippy --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-workbench --locked -- -D warnings` | 通过、0 警告 |

## 5. 边界与未变项

- 未改命令面、权限表、proto、前端、34 ACC 判据/状态；未改 `config.json` 与 `workbench.text_models`（仅只读播种到隔离根）；合成回环事件，非真实平台评论/30 分钟混合场/数字人。
- `check-p3-llm-real.mjs` 的 3 项 `LLM_ANSWER_TRUNCATED` 与 1 次 `model_fallback` 属上游模型非确定；下一步需操作员决定模型配置策略后重跑。
- 其余待决策项不变：CR-003/004 待规格裁定；CR-006 未复现；`ACC-V561-TTS-02` 待操作员试听 5 段 WAV。

## 6. CI 观测

| CI run | 结论 |
| --- | --- |
| `52825104462`（head `48960a7`，本轮提交） | 双平台 `Success`，`2 jobs completed`、总时长 `35m 9s`，仅 Node.js 20 弃用提示，无失败 |
| `52820724062`（head `b64540b`，前序回填提交） | 双平台 `Success`，`2 jobs completed`、总时长 `34m 27s`，仅 Node.js 20 弃用提示 |
