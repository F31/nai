# V6.1 S1 第一刀：`crates/nai-composer` 立项与第一批纯策略迁出

日期：2026-12-31　·　范围：新增 `crates/nai-composer/{Cargo.toml,src/{lib,conversation,reply,narration}.rs}`、`Cargo.toml`、`apps/workbench-desktop/{Cargo.toml,src/bin/workbench.rs,src/bin/inbox_runtime.rs}`、`xtask/src/{deps.rs,lib.rs}`、`scripts/check-workbench-architecture.mjs`、`docs/engineering.md`
决策：[ADR 0215](../adr/0215-composer-crate-and-first-policy-extraction.md)　·　规划：§4.1–4.3、§7 S1

## 1. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| 装配编排 crate | 无（业务编排全部在桌面壳 `src/bin`） | 新增 `crates/nai-composer`（`layer = "composer"`），依赖仅 `nai-contracts` + `nai-studio` + `serde`；`cargo test -p nai-composer` 可独立离线运行 |
| 会话偏好策略 | `inbox_runtime.rs` 内联 `ConversationMode`/`ConversationPreferences`/`PolicyRevisions`/`DEFAULT_REFUSAL`/`REPLY_CHARS_HARD_LIMIT` | 迁至 `nai_composer::conversation`（`normalize`/`reply_char_limit`/`refusal_text`/`blocks`/`reply_permitted` 原样） |
| 回复结算 | `inbox_runtime.rs` 内联 `ReplyOrigin`/`ReplyTiming`/`LiveVoiceView`/`settled_playback_state`/`review_spacing`/`review_failure_state` | 迁至 `nai_composer::reply` |
| 讲稿计划 | `inbox_runtime.rs` 内联 `ProgramCursor`/`StoryCursor`/`NarrationSource`/`Narration`/`split_narration` | 迁至 `nai_composer::narration` |
| 桌面接线 | 定义与使用同文件 | `workbench.rs` 根 `use nai_composer::{…}`；`inbox_runtime.rs` 靠既有 `use super::*;` 取同名类型，**调用点零改动** |
| 分层规则 | 无 `composer` 层 | `xtask/src/deps.rs` 新增 `composer` 层：可依赖 contracts/core/domain/hosts，禁 adapter/plugin/runtime/app/tool/provider/media，禁原生与 HTTP 依赖（含传递）；新增 1 条 deps 单测 |
| 架构守卫 | 边界检查仅 host/studio | `crates/nai-composer` 纳入边界检查与「生产代码不得命名解释器」前缀；新增 1 条守卫自测 |
| 门控与配方 | `workbench_checks` 无 composer；预构建配方 9 行 | 新增 `cargo test -p nai-composer --locked` 与 clippy `-p nai-composer`；`docs/engineering.md` 配方补 `--no-run` 对应行（`gate-coverage` 契约要求一一对应） |

## 2. 行数变化

- `apps/workbench-desktop/src/bin/inbox_runtime.rs`：**2,616 → 2,320**（−296）
- `apps/workbench-desktop/src/bin/workbench.rs`：**1,276 → 1,288**（+12 行导入）
- `crates/nai-composer/src`：**622 行**（其中 3 个模块自带 256 行单测）
- **S1 的「桌面 <1,500 行」口径未达成**：本轮只完成 crate 立项与第一块策略迁出，不宣称 S1 完成。

## 3. 证据

| 项 | 读数 |
|---|---|
| `cargo test --offline -p nai-composer` | **11 passed / 0 failed**（会话默认值、校验边界、序列化往返；回复标签/回执/结算映射；审核间隔与失败分类；讲稿分句与游标） |
| `cargo test --offline -p nai-xtask --lib deps::tests` | **12 passed**（新增 `composer_layer_may_reach_domain_and_contracts_but_not_adapters_or_apps`：valid 组合通过；adapter / media / tool / plugin 依赖与 `tauri` 原生依赖、伪装 app 层均被拒） |
| `nai-xtask check-deps` | `dependency boundaries passed: 20 workspace packages` |
| 桌面 `--bins` | **77 passed / 0 failed / 6 ignored**（与迁移前一致） |
| 架构守卫 | 通过（38 命令 / 490 历史路径）；自测 **17/17** |
| 34 ACC | **3 passed / 1 blocked / 30 pending**（未改） |
| 契约 + 平台矩阵 | **306/306**（首轮 3 条 `gate-coverage` 失败：新门控步缺预构建配方行；补 `docs/engineering.md` 后通过） |
| 验收脚本 | **99 pass / 0 fail / 3 skip** |
| OpenSpec | **207 passed / 0 failed** |
| clippy | `-p nai-composer --all-targets`、workspace 默认目标、桌面 `--bins` 均 `-D warnings` 0 |
| rustfmt | `cargo fmt -p nai-composer -- --check` 通过；桌面/xtask 未改动格式 |

**未验证**（不宣称）：数字人端到端场次、`p3-*` 真机脚本、隔离 worker 逐帧对齐；未重跑引擎/studio 单测（本轮未改其代码，仅根 `Cargo.toml` 增成员与 lock 更新）。

## 4. 未做 / 后续

- `LiveInbox`、`Live`、`narration_ready`、审核队列、`live_inbox_action`、38 个 `#[tauri::command]` 仍在桌面壳；`LiveInbox` 持 `danmaku_bridge::Bridge`、`AutomaticReplyTicket`、`audition_supervisor::Controller` 等宿主句柄，需 S2 端口倒置后才可迁入 composer。
- 未新增「`LiveDirector` 唯一构造点」守卫（生产经 `LiveInbox::default()` 派生、测试直接 `LiveDirector::default()`）；留待 `session` 子模块迁出。
- composer 第一刀仅迁出纯策略，**没有**改变锁序、播放许可、命令面、权限表、proto、前端、操作员配置、旧根 `nai.db`。
- 下一刀候选：按同样方式把「审核队列排序/过期/升级」这类不触达宿主句柄的判定继续抽入 `nai_composer::inbox`；或进入 S4 R2（受 FlashHead 导出条件限制）。
