# ADR 0215：新增装配编排层 `nai-composer` 与第一批纯策略迁出（S1 第一刀）

日期：2026-12-31　·　状态：Accepted（即日实施）
依据：[Rust 优先模块化重构规划](../architecture/rust-first-modular-refactor-plan.md) §4.1–4.3、§7 S1，[ADR 0213](0213-rust-first-cleanup-and-port-inversion.md) §4 S1

## 场景与上下文

重构规划把「桌面壳承载业务编排」列为 G1：`apps/workbench-desktop/src` 约 12,000 行，`inbox_runtime.rs` 单文件 2,616 行，`workbench.rs` 持有 `Live` 的 9 把 Mutex，全部 38 个 `#[tauri::command]` 与业务判定同处一进程模块。ADR 0213 §4 约定 S1 按绞杀者模式分迭代推进，先固化端口与守卫红线，再逐块迁移，不一次性重写。

本轮是第一刀：先让 `nai-composer` 这个 crate 真实存在、有层归属、有守卫、有独立可跑的测试，再从 `inbox_runtime.rs` 搬出**与 Tauri/存储/宿主完全无关**的一批策略与值类型。不碰锁序、不碰命令面、不碰 38 个处理器、不碰播放许可和实时路径。

## 决策

### 1. 新 crate `crates/nai-composer`（`layer = "composer"`）

- 依赖仅 `nai-contracts`、`nai-studio`、`serde`（dev：`serde_json`），workspace 继承 lints（含 `unsafe_code = "forbid"`）。
- 在 `xtask/src/deps.rs` 登记新层 `composer`：`expected_layer("crates/nai-composer") = "composer"`；分层规则为「可依赖 contracts / core / domain / hosts，**不得**依赖 adapter / plugin / runtime / app / tool / provider / media」，且与 domain 一样被禁止原生（`tauri*`/`windows*`/`ort` 等）与 HTTP（`reqwest`/`hyper`/`ureq`）依赖；同样的外部依赖禁令也传递到它的可达依赖。
- 架构守卫把 `crates/nai-composer` 纳入既有边界检查（与域 crate 同列：禁止 `tauri`、`rusqlite`、`nai-foundation-sqlite`、`nai-workbench-desktop` 依赖及 `tauri::`/`rusqlite`/`nai_foundation_sqlite` 源码引用），并把 `crates/nai-composer/src/` 纳入「生产代码不得命名解释器」判据。
- 加入 `xtask/src/lib.rs::workbench_checks` 的测试步与 clippy 列表、加入 `docs/engineering.md` 的预构建配方块（`gate-coverage` 契约对账要求一一对应）。

### 2. 第一刀迁出的范围（只搬纯策略，不改行为）

| 子模块 | 迁出内容（原 `inbox_runtime.rs`） | 依赖 |
|---|---|---|
| `conversation` | `ConversationMode`、`ConversationPreferences`（含 `Default`、`normalize`、`reply_char_limit`、`refusal_text`、`blocks`、`reply_permitted`）、`PolicyRevisions`、`DEFAULT_REFUSAL`、`REPLY_CHARS_HARD_LIMIT`、`default_true` | 仅 `serde` |
| `reply` | `ReplyOrigin`（`result`/`completed_label`）、`LiveVoiceView` + `From<studio_audition::Event>`、`ReplyTiming::new`、`settled_playback_state`、`review_spacing`、`review_failure_state` | `nai-studio::live_director`、`nai-contracts::studio_audition` |
| `narration` | `ProgramCursor`、`StoryCursor`、`NarrationSource`、`Narration`、`NARRATION_SENTENCE_LIMIT`、`split_narration` | `nai-studio::narrative_library` |

- 桌面 `workbench.rs` 根模块改为 `use nai_composer::{…}`，`inbox_runtime.rs` 沿用它的 `use super::*;` 拿到同名类型，**调用点一行未改**；`LiveInbox`、`Live`、`narration_ready`、审核队列、`live_inbox_action`、所有 `#[tauri::command]` 留在原处。
- 迁移不为桌面留 shim 或重导出兼容层：旧定义直接删除，桌面测试经 crate 根的 `use` 继续引用同一批类型（77/0/6 读数不变即为证据）。
- 新 crate 自带 11 条单测（会话偏好校验/边界/序列化、回复标签与设备回执、结算状态映射、审核间隔与失败映射、讲稿分句与游标），全部纯内存，零 Tauri、零 SQLite、零文件系统。

### 3. 本轮**不**做

- 不迁 `LiveInbox`（仍持有 `danmaku_bridge::Bridge`、`AutomaticReplyTicket`、`audition_supervisor::Controller` 等宿主句柄；需要先等 S2 把宿主端口倒置进 composer）。
- 不迁任何 `#[tauri::command]` 处理器、`Live` 的 Mutex 与锁序、`InboxClock`/异步驱动。
- 不新增「`LiveDirector` 唯一构造点」守卫（当前生产侧经 `LiveInbox::default()` 派生、测试夹具直接 `LiveDirector::default()`，等 `session` 子模块迁出时再上红线）。
- 不改 38 命令、权限表、proto、前端、操作员配置、旧根 `nai.db` 与 34 ACC。

## 理由

- 先把「crate 存在 + 层归属 + 守卫 + 门控接线 + 一个真实切片」一次做对，后续每搬一块都只是往 `nai-composer` 加模块，不再重复触碰构建与守卫管道。
- 选中的三块都是**决策策略**而非数据结构搬运：出口守门（字数上限/屏蔽词/拒绝话术）、设备回执到导演结算状态的映射、审核节奏与失败分类、讲稿分句——它们都具有独立语义，可以在无窗口环境里被复用与回归，正对应「Composer 可在无 Tauri 的 CLI 或多场次压测器里驱动同一套场次调度」。
- 工程量小而可验证：桌面单测、`nai-composer` 单测、`xtask deps` 新旧测试、架构守卫全部离线可跑，无需 GPU 或真机。

## 代价与后果

- 桌面壳大小变化有限：`inbox_runtime.rs` 2,616 → 2,320 行（−296），`workbench.rs` 1,276 → 1,288 行（+12 导入）。S1 的 `<1,500` 目标远未达到；本 ADR 只声称「composer 立项与第一刀」，不宣称 S1 完成。
- 新层 `composer` 增加一份分层规则与测试；`xtask deps` 包数 19 → 20。
- `ConversationPreferences` 为测试可断言补了 `Debug` 派生（仅诊断，不改变线格式）；其余类型与函数的行为逐字未改。
- `docs/engineering.md` 预构建配方新增一行 `cargo test -p nai-composer --locked --no-run`；`gate-coverage` 契约要求门控与配方一一对应，新增门控步时必须同步。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| 直接 `git mv inbox_runtime.rs` 成 `nai-composer/src/inbox.rs`，一次性改完导入 | `use super::*` 粘连 22 个结构体、`Live`/`LiveInbox` 宿主句柄与 40 余个函数，一次性搬完无法保证 38 命令锁序、播放许可与真机证据链不变；违反 ADR 0213 约定的绞杀者迭代 |
| 把 composer 声明为 `hosts` 层复用现有规则 | 语义混淆：`hosts` 是进程宿主适配器（`nai-workbench-host`）；装配编排层需要独立规则与独立守卫面，复用会让未来收紧 host 规则时误伤 composer |
| 在桌面留 `pub use nai_composer::…` 兼容层 | 违反「不留 shim、不双路径并行」的不变量；桌面根 `use` 已经足够让调用点零改动 |
| 本轮同时迁移 `LiveInbox` 的审核队列 | 审核队列直接操作 `Bridge`/`AutomaticReplyTicket`/`Controller` 与 `Instant` 超时，需要先把宿主端口化（S2），否则 composer 会被迫依赖 `nai-workbench-host`，破坏刚建立的层规则 |

## 附：证据

- `cargo test --offline -p nai-composer` → **11 passed / 0 failed**。
- `cargo test --offline -p nai-xtask --lib deps::tests` → **12 passed**（新增 `composer_layer_may_reach_domain_and_contracts_but_not_adapters_or_apps`，含 adapter / media / tool / plugin / native 五类拒绝与伪装 app 层拒绝）；`nai-xtask check-deps` → `dependency boundaries passed: 20 workspace packages`。
- 桌面 `cargo test --offline --bins` → **77 passed / 0 failed / 6 ignored**（与迁移前一致）。
- 架构守卫通过（38 命令 / 490 历史路径）；守卫自测 **17/17**（新增 composer 边界用例）；契约 + 平台 **306/306**；验收 **99 pass / 0 fail / 3 skip**；OpenSpec **207/0**；34 ACC **3/1/30** 未改。
- clippy：`-p nai-composer --all-targets`、workspace、桌面 `--bins` 均 `-D warnings` 0；`cargo fmt -p nai-composer --check` 通过。
