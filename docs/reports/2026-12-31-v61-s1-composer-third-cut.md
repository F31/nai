# V6.1 S1 第三刀：审核槽位、拒绝兜底与讲稿视图迁入 `nai-composer`

日期：2026-12-31　·　范围：`crates/nai-composer/src/{inbox,narration}.rs`、`apps/workbench-desktop/src/bin/{inbox_runtime,workbench}.rs`、`apps/workbench-desktop/src/bin/tests/live_inbox_tests.rs`
决策：[ADR 0215](../adr/0215-composer-crate-and-first-policy-extraction.md)　·　规划：§4.3、§7 S1

## 1. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| 审核槽位 | `LiveInbox` 直接持有 `review: Option<LiveReview>`、`queued_reviews: VecDeque<LiveReview>` 与 `review_sequence: u32`，桌面各处自行赋值/清空/排空 | `composer::inbox::ReviewQueue` 私有持有当前槽位、FIFO 队列与单调序号；桌面只能经 `current`/`current_mut`/`set`/`clear`/`take`/`take_if`/`push`/`promote`/`retire_smart_managed`/`queued_len`/`is_occupied`/`is_empty`/`next_id` 访问 |
| 拒答兜底候选 | `inbox_runtime::stage_llm_fallback` 内联构造 19 字段 `LiveReview`（`origin: ModelFallback`、`answer: refusal_text`、`smart_managed: true` 等） | `composer::inbox::fallback_review(preferences, id, event) -> Option<LiveReview>`；`speak_refusal=false` 返回 `None`，字段与默认值逐字保持 |
| 讲稿视图投影 | `inbox_runtime.rs` 本地定义并派生 `NarrationView`/`ProgramView`，`live_inbox_view` 内联做一基位置、章节身份映射 | `composer::narration::{NarrationView, ProgramView}` 与 `Narration::view()`；桌面视图字段类型不变，IPC JSON 形状不变 |
| 智能托管撤销 | `disable_smart_review` 手工判断 `smart_managed` 并 `drain` 队列 + `chain(front)` | `ReviewQueue::retire_smart_managed()` 保持原顺序（先排队项、后当前项），桌面只逐项清 disposition |
| 桌面删除 | 本地 `NarrationView`/`ProgramView` 定义、`LiveInbox` 两个审核字段与 `review_sequence`、拒绝话术拼装代码 | 枚举 `LiveInboxAction`、`LiveInboxView` 输出字段、`LiveInbox`/`Live` 与 38 命令仍留在桌面壳 |
| composer 测试 | 20 条 | **23 条**（新增：槽位生命周期/序号单调/溢出不变/未托管当前项不撤销、兜底候选类型与拒绝话术、讲稿视图的章节/故事/失败/JSON 形状） |

`crates/nai-composer` 依赖未变（仍只有 `nai-contracts`/`nai-studio`/`serde`，dev 增 `serde_json` 已在上一刀存在）；`Cargo.lock`、层规则、命令面、权限表、proto、前端与 34 ACC 均未改。

## 2. 行数变化

- `apps/workbench-desktop/src/bin/inbox_runtime.rs`：**2,193 → 2,146**（−47）
- `apps/workbench-desktop/src/bin/workbench.rs`：**1,283 → 1,285**（+2，仅根 `use` 增 `ReviewQueue`/`fallback_review`/`NarrationView` 换行）
- `apps/workbench-desktop/src/bin/tests/live_inbox_tests.rs`：44 行随槽位 API 改写（测试条数不变）
- `crates/nai-composer/src`：**1,208 → 1,491 行**（`inbox.rs` +191、`narration.rs` +92）
- **S1 的「桌面 <1,500 行」口径仍未达成**：`LiveInbox`/`Live`/38 命令仍在桌面壳，不宣称 S1 完成。

## 3. 证据

| 项 | 读数 |
|---|---|
| `cargo test --offline --locked -p nai-composer` | **23 passed / 0 failed**（首轮即 green） |
| 桌面 `--bins`（`--manifest-path apps/workbench-desktop/Cargo.toml`） | **77 passed / 0 failed / 6 ignored**（与两轮前一致） |
| `cargo check --offline --locked --bins`（workspace 默认成员） | 0 error / 0 warning |
| `cargo xtask check-deps` | `dependency boundaries passed: 20 workspace packages` |
| `cargo test --offline --locked -p nai-xtask --lib` | **64 passed / 0 failed**（含 deps 12 条与 secrets） |
| 架构守卫 | 通过（38 命令 / 490 历史路径，composer 边界与禁解释器判据覆盖新增代码） |
| 守卫自测 `workbench-architecture.test.cjs` | **17/17** |
| 34 ACC `check-acceptance-registry` | **3 passed / 1 blocked / 30 pending**（未改） |
| 契约 + 平台矩阵 | **306/306**（23 契约套件 301 + `descriptor` 5） |
| 验收脚本（`tests/acceptance/*.test.{mjs,cjs}`） | **99 pass / 0 fail / 3 skip** |
| clippy | `-p nai-composer --all-targets`、workspace 默认目标、桌面 `--bins` 均 `-D warnings` 0（首轮桌面 `apply_gift_policy` 出现 `collapsible_if`，改为 let-chain 后 0） |
| rustfmt | `cargo fmt -p nai-composer` 已格式化；改动桌面三文件 `rustfmt --edition 2024 --check` 通过（桌面整包 `--check` 仍含未改的 `build.rs` 既有差异，未顺手改） |

**未验证**（不宣称）：数字人端到端场次、`p3-*` 真机脚本、隔离 worker 逐帧对齐；本轮未重跑引擎/studio 单测与 OpenSpec（未改其源码或 `openspec/`）。

## 4. 行为保持说明

- `ReviewQueue::next_id`：与各处原 `review_sequence.checked_add(1)` 等价；`u32::MAX` 时返回 `None` 且不改序号（原实现同样不落值）。
- `promote`：直接委托原 `promote_review(&mut current, &mut queued, now)`，返回新当前候选的评论 id；桌面仍在同一锁内发布 `candidate` disposition。
- `retire_smart_managed`：只取 `smart_managed=true` 的当前候选，先返回全部排队项再附当前项，与原 `queued_reviews.drain(..).chain(front)` 的清理顺序一致。
- `fallback_review`：仅在 `speak_refusal=true` 产出候选；`revision=0`、`voice_only=true`、`conversation=true`、`smart_managed=true`、`origin=ModelFallback`、`answer=refusal_text()` 与原内联字面量逐字段一致。
- `NarrationView`：`position` 仍为 `current + 1`，`program` 仅在 `NarrationSource::Program` 时有值，`serde` 字段名未改。
- 未改：38 命令、权限表、proto、前端、操作员配置、旧根 `nai.db`、34 ACC、锁序、播放许可。

## 5. 未做 / 后续

- `LiveInbox`、`Live`、`live_inbox_action`、`review_live_comment`、`dispatch_review`、`advance_smart_review`/`advance_auto_social`、`InboxClock` 与 38 个 `#[tauri::command]` 仍在桌面壳；`review_live_comment` 内三处候选字面量（社交预览、FAQ 预览、语义匹配）尚未收进 composer。
- 下一步候选：① S1 第四刀——`review_live_comment` 候选构造与环境校验、`LiveInbox` 会话开关状态（`voice_mode`/`conversation`/`mixed`/`smart_review`/自动社交）迁入 composer；② S2——`nai-studio` 去 `nai_workbench_host` 引用、桌面收敛 5 个底层 crate 直连；③ S4 R2 推理 Rust 化（受 FlashHead 导出条件与 `ACC-V561-SETUP-01` 内存前提约束）。
