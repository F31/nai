# 2026-12-26 V6.1 P4 2.4 故事段出声与回执提交接线

## 1. 范围与实现

对应 `add-storytelling-skill` 2.4（故事段出声复用 `LiveDirector` 单一许可，设备 `Complete` 回执后自动提交已播历史，与主线续播互斥），只做宿主接线与测试，不新增 OpenSpec 规格，不改 34 ACC。

- **讲稿来源显式化**：`Narration` 的 `program: Option<ProgramCursor>` 改为 `NarrationSource::{Plain, Program(ProgramCursor), Story(StoryCursor)}`；`StoryCursor { branch_id, version, paragraph_index, sentence_index }` 绑定活跃分支版本与逐句批准段落。普通文本、授权内容库与故事段共用同一讲稿槽，同一时刻只有一个来源，天然与主线互斥。
- **单一许可**：`play-paragraph` 动作先经 `narration_available` 判定讲稿槽可用（试音未开启、无在途讲稿/回复、设备不忙、TTS 配置可用），再 `take_prefetch(branch_id, version)` 消费绑定版本预取槽（旧分支/旧版本零出声：`take_prefetch` 返回 `None` 即 `STORY_STALE_BRANCH`，预取与在途结果不会进入播放）。`begin_story_live` 经既有 `begin_narration` 进入 `advance_narration`，由 `request_director_permit(DirectorTask::Narration, true)` 申请 `LiveDirector` 唯一播放许可并在出声前 `commit_grant`。
- **设备回执**：`settle_director` 把 Story 来源的终态写入 `story_receipt`；`commit_story_receipt` 在 `advance_narration` 中先于下一句判定执行——仅 `Complete` 调 `StorySkill::commit_played(branch_id, version, paragraph_index, sentence_index)`；`Partial`/`Unknown` 记 `STORY_PLAYBACK_INCOMPLETE` 且不写历史；分支/版本失效返回 `STORY_STALE_BRANCH` 且不写历史；末句提交后清空讲稿槽，段内逐句推进会同步更新游标与 `next`。`begin_narration` 与 `close` 清理残留的 `program_receipt`/`story_receipt`/`pending_candidate`。
- **视图与 UI**：`NarrationView` 增加 `story: bool`；直播讲稿状态区分故事播报（播完自动记入已播历史）与普通循环讲稿；错误映射补 `STORY_PLAYBACK_INCOMPLETE`/`STORY_STALE_BRANCH`。创作面板新增「播报当前段（单一许可）」与「刷新创作状态」两个动作。
- 未修改 `schemas/` 契约或生成物，未修改数据库/设置结构；`StorySkill` 既有 CAS 与预取语义不变。

## 2. 验证读数

| 检查 | 结果 |
| --- | --- |
| `cargo clippy --offline --bin nai-v561-voice-workbench --tests -- -D warnings` | 通过 |
| 桌面工作台串行测试 | **165 passed / 0 failed / 6 ignored**（原 161 + 新增 4） |
| `cargo build --offline -j 1 --bin nai-v561-voice-workbench` + `--smoke --data-root <隔离根>` | 构建通过；`WORKBENCH_VOICE_SMOKE_READY: data_root=ok config=ok`，退出码 0 |
| `node scripts/build-v561-voice.mjs`（tsc + Vite） | 50 模块构建通过，产出 `target-windows/v561-voice-ui` |
| `node scripts/workbench-frontend.mjs` | 130 模块构建通过 |
| 浏览器视口 `check-v561-viewports.mjs --host browser` | 18/18 场景通过：溢出/越界/遮挡 0、异常 0、851 双栏、850 单栏+底导、安全键三键可见、`Alt+M` 未知回执提示通过 |
| `cargo xtask schema --check` | 35 capabilities / 327 protobuf messages 无漂移 |
| `cargo xtask check --secrets` | 通过，0 诊断产物 |
| `openspec validate --all --strict --no-interactive` | 204 passed / 0 failed |
| `node scripts/check-v561-registry.mjs` | 34 ACC：2 passed / 1 blocked / 31 pending（未变） |
| `git diff --check` | CLEAN；本次新增段无 rustfmt 差异（`v561_voice_workbench.rs` 仍保留既有历史未格式化段落，未扩大改动） |

WebView2 宿主视口测量仍受本会话非交互桌面限制（`CDP timeout: Page.enable`），本轮未重测，9.1 保持未勾。

## 3. 新增单测（`story_playback_tests`，4 项）

1. `story_complete_receipt_commits_history_and_ends_after_last_sentence`：`Complete` 回执提交已播历史并推进句游标与 `next`，末句提交后清空讲稿槽；历史从 0→1→2。
2. `story_partial_or_unknown_receipt_never_commits_history`：`Partial`/`Unknown` 均不写历史、置 `STORY_PLAYBACK_INCOMPLETE` 并保留失败态供界面显示。
3. `story_stale_branch_receipt_is_rejected_without_history`：旧分支版本回执返回 `STORY_STALE_BRANCH`，不写历史并终止播报。
4. `story_playback_excludes_mainline_narration`：故事播报占用讲稿槽时，`narration_available` 与普通讲稿开播均返回 `LIVE_VOICE_ACTIVE`，故事段同理；空段落预取返回 `STORY_POSITION_INVALID`。

## 4. 提交与 CI 观测

- 前序回填提交 `ad5e768`（`docs(reports): backfill CI success for P8 UI01 backfill commit`，1 文件 +1）已推送 `680e0d0..ad5e768`；CI run `51982051612` 双平台 `completed/success`，40 位 `head_sha=ad5e76810674383e346e73ac66fac79a429d4e48` 与本地一致；Ubuntu `17:23:31Z→17:32:36Z`、Windows `17:23:30Z→17:57:02Z`，jobs 各 22 步全绿（`BAD []`）；完成态 17:58:03Z 读到、17:59:06Z jobs 终态确认。
- 本轮提交 `523c947`（`feat(v61): wire story playback through director permit and receipts`，5 文件 +436 −43）已推送 `ad5e768..523c947`，跟踪引用已更新；CI run `51986407135` 双平台 `completed/success`，40 位 `head_sha=523c947d06485027ae8f6ae7befd487ebea04e15` 与本地一致；Ubuntu `18:00:07Z→18:10:50Z`、Windows `18:00:07Z→18:33:53Z`，jobs 各 22 步全绿（`BAD []`）；完成态 18:34:32Z 读到、18:35:37Z jobs 终态确认，自触发至最后确认窗口约 35.5 分钟。

## 5. 未闭环与下一步

- `add-storytelling-skill` 2.3（获准本机真实生成场次）与 2.4 的真实生成场次联动验证（大纲→逐段审查→生成→预取→播报→设备 `Complete` 自动提交）仍待操作员真机；2.4 代码接线与虚拟时钟单测已完成但任务保持未勾，实施包保持活动未归档。
- P8 9.1 WebView2 宿主测量、9.2 长稳场次、9.3 发布组合 T/E/U 仍待操作员真机；P3 2.2、P4 2.3、P5 2.3、P6 2.3、P7 2.3 真机证据缺口不变；34 ACC 仍 2 passed / 1 blocked / 31 pending。

## 6. 勘误 / 回填（2026-12-28 真机举证）

- 2026-12-28 新增 `scripts/check-v561-p4-story-real.mjs` 在真实桌面宿主（隔离 `--data-root`、`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox`、3 次启动/3 次强杀（前两次后重启回读））跑故事技能全链可闭环部分，**`[p4] ok 103 checks`**（详见 [P4 故事技能真机举证](2026-12-28-v61-p4-story-real.md)）。真实大纲生成与投票/撤销/备用/回滚/持久化/知识隔离均已真机验证；`generate-paragraph` 被已激活推理模型 `agnes-2.5-flash` 的 1024 输出上限截断（`RESPONSE_TRUNCATED`→`STORY_QUOTA_EXHAUSTED`），因此 **2.4 的真实「预取→`play-paragraph`→单一许可→设备 `Complete` 自动提交历史」仍未在真实生成段落上观测**，本文档 §3 的 4 项虚拟时钟单测仍是实现检查；脚本已内置段落生成成功后的完整联动分支（`narration.story/total/position`、`v561_live_begin_audio` 互斥 `LIVE_VOICE_ACTIVE`、末句后 `narration=null` 与逐句历史），待放宽上限或改配非推理模型后重跑。
- 同时修复段落提示词与既有闸门脱节（固定 5 句×64–72 字=320–360 字=20–25 秒，未放宽闸门）；2.4 任务保持未勾，`add-storytelling-skill` 实施包保持活动未归档。
