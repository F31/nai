# V6.1 S1 第二刀：审核候选生命周期、安全闭锁与导演请求策略迁入 `nai-composer`

日期：2026-12-31　·　范围：`crates/nai-composer/{Cargo.toml,src/{lib,inbox,safety,director_driver,reply}.rs}`、`apps/workbench-desktop/src/bin/{workbench,inbox_runtime}.rs`
决策：[ADR 0215](../adr/0215-composer-crate-and-first-policy-extraction.md)　·　规划：§4.3、§7 S1

## 1. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| 审核候选类型 | `inbox_runtime.rs` 定义 `LiveReview`/`AvatarBinding`/`AvatarReply` 与 `matches` | 迁至 `nai_composer::inbox`（`LiveReview` 字段全 `pub`、`matches`/`is_expired`/`is_social`；`AvatarBinding::capture`）；`faq_playing` 从 `workbench.rs` 一并迁入 |
| 审核队列策略 | `LiveInbox::{enqueue_smart_review,promote_review}` 内联绑定盖章、窗口记录、过期清理、FIFO 提升与 disposition | 判定迁入 `composer::inbox::{stamp_review, promote_review}`（返回新提升评论 id）；桌面方法只保留 `bridge.disposition` 调用 |
| 安全闭锁 | `apply_safety` 内联三个动作对导演锁存/语义取消/自动语音/停声的写操作 | `composer::safety::{LiveSafetyAction, LiveSafetyReceipt, SafetyPlan}`；`plan()` 产出精确变更集，桌面按计划落锁存与停声 |
| 导演请求 | `inbox_runtime.rs::director_request` 内联签发候选与 `BUSY` 映射 | `composer::director_driver::director_request`（原样语义：递增序号、取 epoch、deadline、`can_grant`） |
| 播放结算 | `settle_director` 内联 `played > 0 → Playing/Submitted`；`settle_voice` 内联 `complete → origin.result` 其余按停止码分支 | `composer::reply::{active_playback_state, playback_disposition}`，桌面两处调用替换 |
| 桌面接线 | 类型与策略同文件 | `workbench.rs` 根 `use nai_composer::{director_driver::director_request, inbox::{…}, safety::{…}, reply::{…}}`；`inbox_runtime.rs` 沿用既有 `use super::*;`，除委托点外调用点未改 |
| composer 测试 | 11 条 | **20 条**（新增：候选匹配/过期/社交标记、绑定盖章与窗口、过期清理与 FIFO 提升、安全计划与 serde 名称、导演签发与占用拒绝、回执与导演双确认的 disposition 映射、在播状态映射） |

`crates/nai-composer/Cargo.toml` 仅在 `[dev-dependencies]` 增 `nai-studio = { path = "../nai-studio", features = ["test-support"] }`（避免生产构建启用 `test-support`），供单测使用 `danmaku_bridge::Comment::pending` 夹具；依赖层与锁文件不变。

## 2. 行数变化

- `apps/workbench-desktop/src/bin/inbox_runtime.rs`：**2,320 → 2,193**（−127）
- `apps/workbench-desktop/src/bin/workbench.rs`：**1,288 → 1,283**（−5）
- `crates/nai-composer/src`：**622 → 1,208 行**（新增 `inbox.rs` 292、`safety.rs` 132、`director_driver.rs` 76，`reply.rs` +83）
- **S1 的「桌面 <1,500 行」口径仍远未达成**：`LiveInbox`/`Live`/38 命令仍在桌面壳，不宣称 S1 完成。

## 3. 证据

| 项 | 读数 |
|---|---|
| `cargo test --offline --locked -p nai-composer` | **20 passed / 0 failed**（首轮因 `promotion_retires_expired_reviews…` 期望漏算队列中仍有效的旧候选而 red，修正断言后 green） |
| 桌面 `--bins` | **77 passed / 0 failed / 6 ignored**（与两轮前一致） |
| `cargo check --offline --bins`（桌面） | 0 error / 0 warning |
| `nai-xtask check-deps` | `dependency boundaries passed: 20 workspace packages` |
| 架构守卫 | 通过（38 命令 / 490 历史路径，composer 边界与禁解释器判据含 `crates/nai-composer/src/`） |
| 34 ACC | **3 passed / 1 blocked / 30 pending**（未改） |
| 契约 + 平台矩阵 | **306/306** |
| 验收脚本 | **99 pass / 0 fail / 3 skip** |
| OpenSpec | **207 passed / 0 failed** |
| clippy | `-p nai-composer --all-targets`、workspace 默认目标、桌面 `--bins` 均 `-D warnings` 0（首轮 composer 测试 `bool_comparison` 告警，改 `assert!(!is_social())` 后 0） |
| rustfmt | `cargo fmt -p nai-composer -- --check` 通过；桌面改动文件按 edition 2024 无差异 |

**未验证**（不宣称）：数字人端到端场次、`p3-*` 真机脚本、隔离 worker 逐帧对齐；未跑引擎/studio 单测（本轮未改其源码，仅 workspace 包清单不变）。

## 4. 行为保持说明

- `promote_review`：原实现先 `disposition("candidate")` 再写 `review`；现由 composer 写 `current` 并返回 `comment_id`，桌面随后调用 `disposition`。两者都在同一锁内，无外部可见差异。
- `apply_safety`：`SafetyPlan` 只表达原三分支的净效果（Mute：`muted=true`、取消语义、`automatic_voice=false`、停声；Takeover：`takeover=true`、`auto_speak=false`、取消语义、`automatic_voice=false`、停声；Resume：两锁存清 `false`，不停声不改自动开关）。
- `playback_disposition`：与原 `if complete { origin.result } else if 停止码 { stopped } else { failed }` 等价；单测钉住「设备已完成但导演无 `Complete` 回执 → `playback_failed`」「`SOFTWARE_STOPPED`/`CANCELLED` → `playback_stopped`」两条边界。
- 未改：38 命令、权限表、proto、前端、操作员配置、旧根 `nai.db`、34 ACC、锁序、播放许可。

## 5. 未做 / 后续

- `LiveInbox`、`Live`、`narration_ready`、`dispatch_review`、`live_inbox_action`、`settle_director`/`settle_voice` 的宿主句柄部分、`review_live_comment`、`social_group_answer` 与 38 个 `#[tauri::command]` 仍在桌面壳。
- 下一步候选：① S1 第三刀——`stage_llm_fallback` 的候选构造与 `live_inbox_view` 的 `NarrationView`/`ProgramView` 映射、`InboxClock` 纯原子封装，同时把 `LiveInbox` 的审核槽位改为 composer 拥有的结构；② S2——`nai-studio` 去 `nai_workbench_host` 引用、桌面收敛 5 个底层 crate 直连；③ S4 R2 推理 Rust 化（受 FlashHead 导出条件与 `ACC-V561-SETUP-01` 内存前提约束）。
