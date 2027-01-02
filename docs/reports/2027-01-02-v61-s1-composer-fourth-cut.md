# 2027-01-02 V6.1 S1 第四刀：审核候选构造与槽位判定迁入 `nai-composer`

范围：`crates/nai-composer/src/inbox.rs`、`apps/workbench-desktop/src/bin/{inbox_runtime,workbench}.rs`；延续 ADR 0215 与 S1 路线图。未改命令面、权限表、proto、前端、锁序、播放许可与 34 ACC。

## 1. 改了什么

| 面 | 之前 | 之后 |
| --- | --- | --- |
| 预览槽位解析 | `review_live_comment` 内联语音/音画槽位分支与 `BUSY`/`REPLY_NOT_AVAILABLE` 判定 | `composer::inbox::preview_slot(voice_mode, queue_candidate, voice_busy, controller_busy, playback)` + `ReviewSlot`/`PlaybackView`；桌面只在控制器锁内读快照后转发 |
| 四类候选字面量 | 桌面 4 处内联构造 `LiveReview`（语义 FAQ、聊天、社交预览、FAQ 预览） | `composer::inbox::{semantic_faq, chat_review, social_preview, faq_candidate}`，字段与默认值逐字保持 |
| 社交类别 | 桌面用 `LiveInboxAction` 匹配 welcome/follow/like/gift，并按候选 flag 反推动作 | `composer::inbox::SocialKind`（含 `origin()`）与 `LiveReview::social_kind()`；`social_group_answer` 改收 `SocialKind` |
| 确认前校验 | 内联 `matches(...) || voice_only != voice_mode || (!mixed && conversation != conversation)` | `LiveReview::matches_preview(id, slot, voice_mode, conversation, mixed, now)` |
| composer 测试 | 23 条 | **26 条**（槽位解析、四类构造形状与校验、预览模式校验） |

行为保持：`ReviewSlot::voice()` 为原点 `(0,0,0)` 且 `voice_only=true`；非语音必须 `round != 0 && prepared_playing`；社交预览仅在语音模式可达且 `origin` 仍为 `Welcome/Thanks`；`chat_review` 的 `conversation = origin != Faq`、`smart_managed=true`；`semantic_faq`/`chat_review` 为原点语音槽位；`faq_candidate` 保持 `semantic_question=None`、`conversation=false` 与 `smart_managed=queue_candidate`。

## 2. 行数变化

- `apps/workbench-desktop/src/bin/inbox_runtime.rs`：**2,147 → 2,137**（−10）
- `apps/workbench-desktop/src/bin/workbench.rs`：**1,369 → 1,372**（+3，仅导入列表换行）
- `crates/nai-composer/src/inbox.rs`：**486 → 928**（新增纯策略与 3 条测试）
- **S1「桌面壳 <1,500 行」仍未达成**：`LiveInbox`/`Live`/39 命令仍在桌面壳，不宣称 S1 完成。

## 3. 证据

| 项 | 读数 |
| --- | --- |
| `cargo test -p nai-composer --locked` | **26 passed / 0 failed** |
| `cargo test -p nai-workbench-desktop --locked`（带 `NAI_AVATAR_PYTHON`/`NAI_CONTRACT_PYTHON`） | **83 passed / 0 failed / 6 ignored**（与改动前一致） |
| `cargo check -p nai-workbench-desktop --bins --locked` | 通过（0 error / 0 warning） |
| clippy | `-p nai-composer --all-targets`、`-p nai-workbench-desktop --bins` 均 `-D warnings` 0 |
| `cargo xtask check-deps` | `dependency boundaries passed: 19 workspace packages` |
| `node scripts/check-workbench-architecture.mjs` | 通过（命令该目录 39 条，注册/manifest/授权 39，适配器红线例外 0） |
| 架构守卫自测 `tests/acceptance/workbench-architecture.test.cjs` | **20/20** |
| `node scripts/workbench-commands.mjs --check` | 39 条命令、4 组权限，无漂移 |
| `node scripts/check-acceptance-registry.mjs` | 34 ACC：**3 passed / 1 blocked / 30 pending**（未改） |
| rustfmt | composer 整包 `--check` 通过；桌面两文件仅改动区域对齐，整包既有格式基线未重排 |
| `avatar-worker-contract.test.mjs` | 通过（未改 schema） |

**未验证**（不宣称）：数字人端到端场次、`p3-*` 真机脚本；本轮未改引擎/studio/前端/契约 schema，未重跑对应套件。

## 4. 同时复检

真机就绪门禁 `node scripts/check-real-device-readiness.mjs --seconds 8`：TTS `8080/health ok cuda models=1`、试听/输出子程序通过；`danmaku 8796` 已监听但无含 `platform` 的有效信封 → **BLOCKED**。30 分钟混合场仍等待操作员开播并发评论，本轮未伪造事件。

## 5. 遗留与下一步

- `LiveInbox`、`Live`、`live_inbox_action`、`advance_smart_review`/`advance_auto_social`、`InboxClock` 与 39 个 `#[tauri::command]` 仍在桌面壳；会话开关状态（`voice_mode`/`conversation`/`mixed`/`smart_review`）待后续刀。
- 下一步候选：① S1 第五刀继续迁出纯策略（如 `LiveInboxAction` 的状态转换判定或提示/错误分类）；② 操作员开播后启动 30 分钟混合场；③ TTS-02 听感复核与 OBS/平台推流验收。
