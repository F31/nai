# 2026-12-30 V6.1 P3 评审项处理：主线启动守卫前置与 `settle` 跟踪命名空间

针对 [2026-12-28 P3 技能权限与人工例外超时真机报告](2026-12-28-v61-p3-permission-real.md) §4 记录的三项宿主行为差异，本轮处理其中两项实现类差异，第三项（撤权后 `mark_unknown` 的期望语义）给出结论建议、保持现状未改。本轮未改命令面、权限表、proto、前端、34 ACC 判据与状态。

## 1. `begin_program_live` 守卫先于候选解析

- **问题**：`apps/workbench-desktop/src/bin/workbench.rs::begin_program_live` 先 `next_program_candidate(data)?` 再进入 `begin_narration` 的 `narration_available(live)?`。候选解析链路 `open_narrative_library → refresh(now) → next_candidate(now, seed)` 会写库：`refresh` 重建 `entries` 后 `revision += 1` 并 `persist()`；无候选且 `on_exhaustion=Rotate` 时 `next_candidate` 还会 `round += 1`、清空 `used_in_round` 并再次 `persist()`。因此任何被拒的启动（`TRIAL_ACTIVE` / `LIVE_VOICE_ACTIVE` / `CONFIG_REQUIRED` / `BUSY`）都会先对讲述库落一次刷新写，且错误优先级被候选解析错误（如 `NARRATIVE_REFERENCE_UNAVAILABLE`）抢占——真机报告的 `TRIAL_ACTIVE` 未被覆盖即源于此。
- **改法**：`begin_program_live` 首行加 `narration_available(live)?`，与故事段 `StoryRequest::PlayParagraph`（`apps/workbench-desktop/src/bin/commands/domain.rs`，先 `narration_available` 再 `story.take_prefetch`）同序。`begin_narration` 内保留原子复检，未改守卫内容与语义。
- **错误优先级**（改后）：`TRIAL_ACTIVE` → `LIVE_VOICE_ACTIVE` → `CONFIG_REQUIRED` → `BUSY` → 候选解析错误。
- **回归测试**：`apps/workbench-desktop/src/bin/tests/live_inbox_tests.rs::begin_audio_validates_text_and_excludes_busy_sessions` 在 trial 打开后断言 `begin_program_live == Err("TRIAL_ACTIVE")`，并断言 `WorkbenchSetting::NarrativeLibrary` 仍为 `None`（被拒启动零写入）。
- **反证**：临时移除首行 `narration_available(live)?` 后该单测以 `left: Err("NARRATIVE_REFERENCE_UNAVAILABLE")` / `right: Err("TRIAL_ACTIVE")` 失败；恢复后通过。

## 2. `settle` 跟踪行改用 `permit=` 命名空间

- **问题**：`apps/workbench-desktop/src/bin/inbox_runtime.rs::settle_director` 的 debug 跟踪行把导演许可 id 传给 `trace_voice(event_id, …)`，输出 `voice-check <ms> event=<permit_id> settle …`；`event=` 在其余调用点（`completed=`/`stages=`/`chat=`）都是评论行 id，两套 id 空间同名，`scripts/check-p3-llm-real.mjs::settledSamplesOf` 据注释只能优先按 `completed=` 行解析、并以撞号才成立的兜底匹配绕过。
- **改法**：`trace_voice(scope: &str, id: u32, stage)` 输出 `voice-check {ms} {scope}={id} {stage}`。事件域 4 处调用传 `"event"`（行格式与改前逐字节一致，`event=\d+ completed=true`、`event=<id> stages=`、`event=<id> chat=start|…` 的既有脚本解析不受影响）；`settle_director` 传 `"permit"`，输出 `permit=<id> settle busy=… completed=… samples=… played=… state=… settled=…`。`scripts/check-p3-llm-real.mjs` 删除依赖撞号的 `settle` 兜底，并在注释记录 `permit=` 与 `event=` 为不同 id 空间。
- **边界**：仅 `debug_assertions` 下由 `NAI_TRACE_VOICE=1` 开启的诊断输出；历史报告与日志中的 `event=<permit> settle …` 行不再产生，新格式从下次真机运行起生效。本轮未重跑真机脚本。

## 3. 撤权后 `mark_unknown` 语义（结论建议，保持现状）

- **现状**：播放中撤权（`remove-reference`）后，当前句设备回执 `COMPLETED`，但 `commit_program_receipt → commit_sentence` 因条目已不在 `entries` 返回 `NARRATIVE_UNAUTHORIZED`，宿主 `mark_unknown()` 置 `checkpoint.unknown=true` 并置 `narration.failure`；主线后续 `begin_library` 得 `NARRATIVE_UNKNOWN_POSITION`，需操作员 `clear-unknown` 并重新授权引用才能恢复。
- **建议保持**：① 不为已撤权内容写 `PlayRecord`——提交历史会让下一句沿该内容的断点继续，等于在撤权后恢复播报；② 不自动跳到其他内容——「撤权即停」须由操作员显式决定恢复点；③ `clear-unknown` 清空断点后按既有 `next_candidate` 选新候选，已完播历史仍在 `history` 与 `used_in_round` 中。若后续认为需要「一步恢复」，应作为独立命令语义设计（例如「撤权替代内容并保留不提交说明」），不在本轮顺手改动。
- **状态**：待用户确认是否接受上述口径；本轮未改 `narrative_library.rs`。

## 4. 验证（2026-12-30，本机 Windows）

| 检查 | 结果 |
| --- | --- |
| `cargo test --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-workbench --locked` | **72 passed / 0 failed / 6 ignored**（含修改后的 `begin_audio_validates_text_and_excludes_busy_sessions`） |
| 注入反证（临时移除新守卫） | 同单测失败：`left: Err("NARRATIVE_REFERENCE_UNAVAILABLE") right: Err("TRIAL_ACTIVE")`；恢复后全绿 |
| `node --check scripts/check-p3-llm-real.mjs` | 通过 |
| `node --test tests/acceptance/*.test.cjs tests/acceptance/*.test.mjs` | 97 tests / **94 passed / 0 failed / 3 skipped** |
| `node --test tests/contracts/*.test.mjs tests/platform/platform-matrix.test.mjs` | **306 passed / 0 failed** |
| `node scripts/check-workbench-architecture.mjs` | 通过（命令目录 38 条；历史面保留 490 路径） |
| `node scripts/check-acceptance-registry.mjs` | 34 ACC / **3 passed / 1 blocked / 30 pending**（未改 registry） |

## 5. 边界与未变项

- 34 ACC 判据与状态未改（TTS-02 仍待操作员试听，其余 30 项 `pending`）；4 个活动实施包未动。
- 未改真机脚本的事件/断言语义；`p3-llm`、`p3-permission` 未重跑（诊断行格式变化只影响 `settle` 行，解析面已同步）。
- 其余留待评审项不变：`status` 并发瞬时 `BUSY` 锁粒度、trial 内偏好/礼物修订无守卫、`bridge_preview` 失败已消费、第二次进入保留旧终态帧、`human_fallback` 有声拒答语义等（见 [P3 权限真机报告](2026-12-28-v61-p3-permission-real.md) §4）。
