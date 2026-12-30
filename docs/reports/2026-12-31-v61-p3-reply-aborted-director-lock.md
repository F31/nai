# 2026-12-31 V6.1 P3 回复合成失败后导演「未知位置」锁死根因与修复（`PlaybackState::Aborted`）

承接 [实时回答默认预算报告](2026-12-31-v61-p3-llm-budget-default.md) §3 与 §5 记录的两个未定位残余之一：`check-p3-llm-real.mjs` 首场 `reverify4` 中首条回复 TTS 5 次塌缩失败后，后两条 `chat=reply` 30 秒内未起播、最终 `review_expired`（无 `audition=2/3` trace）。本轮基于 `reverify4` 原始日志定位到根因并修复：一次零样本的回复合成失败被导演归一化为 `PlaybackState::Unknown`，置上全局 `unknown_position` 锁，导致后续所有 `director_request` 返回 `BUSY` 而被静默忽略。修复后重编 exe 真机复跑两场 **30/30**，首场恰好在首条 TTS 失败后由第 2 条正常起播完播。未改操作员配置与 `%LOCALAPPDATA%\nai-v561\nai.db`、未改命令面/权限表/proto/前端/34 ACC 判据与状态。

## 1. 根因：零音频终态被记为全局未知位置锁

- **原始证据**（`target-windows/tmp/v61-p3-llm-real-reverify4/exe.stderr.log`）：
  - `event=1`：`audition=1 PREPARING … samples=None` → 5.3 s 后 `audition=1 WORKBENCH_ERROR_TRUNCATED kind=7 busy=false samples=None played=None`；`permit=1 settle … samples=None played=None state=Unknown settled=Unknown`；`event=1 completed=false … code=WORKBENCH_ERROR_TRUNCATED`。
  - `event=2`/`event=3`：仅有 `chat=start`、`chat=reply`，**没有任何 `audition=` 行**；`activity.ndjson` 记录 30,171 ms / 30,012 ms 后行状态为 `review_expired`（桥在过期时对 `candidate`/`queued_review` 的展示态）。
- **代码链**：
  1. `apps/workbench-desktop/src/bin/inbox_runtime.rs::settle_director` 在设备已不忙且未完成时按 `played > 0 ? Partial : Unknown` 判定；合成阶段失败时 `played = event.played_samples.unwrap_or(0) = 0`，得到 `PlaybackState::Unknown`。
  2. `crates/nai-studio/src/live_director.rs::LiveDirector::settle` 对 `Unknown` 置 `self.unknown_position = true` 并清活动许可；该布尔量只保护「朗读游标可能已推进但未知」，却作用于所有任务类型。
  3. 后续 `director_request` → `can_grant` 因 `unknown_position` 返回 `DirectorError::MainProtected`，被 `inbox_runtime::director_request` 统一映射为 `"BUSY"`。
  4. `dispatch_review` 对 `Err("BUSY")` 静默重试，候选一直留在 `review` 槽位直到事件 30 s 过期 → `review_expired`；期间无任何诊断行。
- **与其它场次的一致性**：`reverify5`/`reverify6` 首条候选是 `LLM_ANSWER_TRUNCATED`（未进入 TTS，不产生许可与结算）或直接 TTS 成功，因此未触发该锁，均 30/30；`reverify4` 首条进入 TTS 且失败，后续全部被锁。`reverify4` 的 `event=4/5/6` 不依赖出声（`business`/截断），也印证锁只作用于 `director_request`。

## 2. 修复

- `crates/nai-studio/src/live_director.rs`：新增 `PlaybackState::Aborted`（「未产出任何音频即终止，如合成失败或起播前停止；许可释放但不置全局未知位置锁」）；`settle(Aborted)` 仅 `clear_active`，不改 `unknown_position` 与 `last_played_sample`。`Unknown` 语义不变：仍置 `unknown_position` 并阻塞后续自动请求。
- `apps/workbench-desktop/src/bin/inbox_runtime.rs`：
  - 新增 `settled_playback_state(task, view, samples, played)`：`completed → Complete`；`played > 0 → Partial`；非 `DirectorTask::Narration` 且 `samples.is_none()`（从未产出音频）→ `Aborted`；其余 → `Unknown`（含「已有音频但设备未回报播放进度」）。`settle_director` 改用它。
  - `commit_program_receipt` / `commit_story_receipt` 的排他匹配把 `Aborted` 与 `Partial/Unknown` 同组（防御性处理，实际朗读任务仍走 `Unknown`）。
- **刻意保留的严格语义**：`DirectorTask::Narration` 的零样本终态仍是 `Unknown`，朗读句游标保护不变；`Reply`/`AutoSocial` 仅在「没有任何音频产出」时豁免，有音频但播放进度缺失仍按 `Unknown` 阻断。真实平台评论/长稳/`TTS-02` 试听不在本轮范围。

## 3. 回归单测与注入反证

- `crates/nai-studio/src/live_director.rs::director_tests::aborted_receipt_releases_permit_without_unknown_position`：`Reply` 许可结算 `Aborted` 后许可释放、`unknown_position` 为假、`last_played_sample` 不变，11 秒后可再次获得 `Reply` 许可。
- `apps/workbench-desktop/src/bin/tests/p3_interaction_orchestration_tests.rs::aborted_reply_without_audio_does_not_block_the_next_review_request`：断言 `Reply/AutoSocial` 无音频终止 → `Aborted`、`Narration` 同条件 → `Unknown`、`Reply` 有音频但 `played=0` → `Unknown`；并在 `LiveInbox` 上验证 `Aborted` 结算后 `Narration` 许可可正常申请（不再 `BUSY`）。
- **注入反证**：
  - 把 `settled_playback_state` 的 `Aborted` 分支临时短路为 `false` → 桌面新单测失败：`left: Unknown / right: Aborted`（`p3_interaction_orchestration_tests.rs:215`）；恢复后通过。
  - 让 `settle(Aborted)` 临时置 `unknown_position = true` → 导演新单测在 `!d.unknown_position()` 失败；恢复后通过。

## 4. 本地门控（2026-12-31）

- `cargo test --offline --locked -p nai-studio --lib`：**111 passed / 0 failed**（较上轮 110 新增 1 条；首次全量运行 `danmaku_bridge::subscription_reconnect_revokes_stale_candidates` 出现一次既有毫秒级超时 `Instant::now() < deadline`，复跑全绿，与本次改动无关）。
- `cargo test --offline --locked --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-workbench`：**77 passed / 0 failed / 6 ignored**（较上轮 76 新增 1 条）。
- `cargo test --offline --locked -p nai-workbench-engine --lib`（带 `NAI_AVATAR_PYTHON=.nai-python`）：**150 passed / 0 failed / 10 ignored**（无回归）。
- `cargo clippy … -D warnings`：`nai-studio --lib --tests` 与桌面 `--bin nai-workbench --tests` 均 0 警告；三个改动文件 `rustfmt --check` 通过。
- 验收套件（带 `NAI_AVATAR_PYTHON` / `NAI_CONTRACT_PYTHON`）：**98 tests / 98 passed / 0 failed / 0 skipped**；契约+平台：**306 tests / 306 passed**；架构守卫通过（38 命令 / 历史面 490 路径）；OpenSpec：**207 passed / 0 failed**；`check-acceptance-registry`：34 ACC `passed=3 / blocked=1 / pending=30` 未改。

## 5. 真机复验（重编 exe 2026-12-31 06:34，隔离根只读播种旧根 `workbench.text_models`）

| 场次 | 结果 | 关键轨迹 |
| --- | --- | --- |
| `v61-p3-llm-real-aborted-fix1` | **`[p3-llm] ok checks=30 failed=0`**（62,133 ms） | `event=1` TTS 再次 `WORKBENCH_ERROR_TRUNCATED samples=None played=None`，但 `settle` 为 `state=Aborted settled=Aborted`（不是 `Unknown`）；`event=2` 4,420 ms 后 `audition=1 … COMPLETED samples=Some(39748) played=Some(39748)`，`permit=2 settle … state=Complete` |
| `v61-p3-llm-real-aborted-fix2` | **`[p3-llm] ok checks=30 failed=0`**（51,260 ms） | `event=1` `audition=1 COMPLETED samples=Some(46967)`；`event=3` 走 `human` 拒绝话术 `audition=1 … TTS_PCM_READY samples=Some(65269)` |

- 首场是**反向验证**：同一失效模式（首条短句 TTS 塌缩）再次出现，但后续候选不再被锁死而是正常起播完播。短句 TTS 塌缩本身仍未修复（本地 CosyVoice 非确定），本轮修复的是「失败后全局锁死后续回复」的宿主缺陷。
- 边界：合成环回事件与真实模型，非真实平台评论/30 分钟混合场/数字人；未改操作员模型配置。

## 6. 边界与未变项

- 未改操作员 `workbench.text_models`、`config.json`、`%LOCALAPPDATA%\nai-v561\nai.db`（仅只读播种）；未改命令面、权限表、proto、前端与 34 ACC。
- 保留语义：`Narration`（含 Plain）零样本失败仍走 `Unknown` 并置导演未知位置锁，旁白/故事失败由既有 `narration.failure`、`NARRATIVE_UNKNOWN_POSITION`/`STORY_PLAYBACK_INCOMPLETE` 处理；该全局锁对旁白任务仍是严格保护，本轮未动。
- 其余待决策项不变：CR-003/004 待规格裁定；CR-006 未复现；`ACC-V561-TTS-02` 待操作员试听 5 段 WAV；30 项 ACC 与 4 个活动实施包待真实平台场次。

## 7. CI 观测

- 代码提交 `6423203`（`fix(workbench): release director permit on zero-audio reply failure without latching unknown position`）已推送，触发的 CI run `52854511351` 双平台 **`Success`**：`foundation (ubuntu-24.04)` `22:37:23Z→22:45:19Z`、`foundation (windows-latest)` `22:37:22Z→23:09:32Z`，各 24 步无失败步骤，总时长约 32m 14s；本报告与台账回填写入后续文档提交，不再改代码。
