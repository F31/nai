# ADR 0213：Rust 优先清理、宿主端口倒置与诊断资产收敛

日期：2026-12-31　·　状态：Accepted（即日实施）
依据：[Rust 优先模块化重构规划](../architecture/rust-first-modular-refactor-plan.md)、[V6.1 完整设计方案](../nai-V6.1-Harness自主直播智能体与数字人平台完整设计方案.md) §11.1、[ADR 0212](0212-deversioning-code-identity-and-module-layout.md)、[工程档案](../../project-engineering-file.md) §3/§8

## 场景与上下文

ADR 0212 完成了代码面去版本化与稳定身份收口，但对照 V6.1 设计方案 §11.1 与 [Rust 优先重构规划](../architecture/rust-first-modular-refactor-plan.md) 的代码级审计仍存在三类结构性偏差：桌面壳承载 11,956 行业务与装配、领域库 `nai-studio` 反向依赖进程宿主 `nai-workbench-host`、并行存在无生产消费者的二进制与 keeper。用户已授权按规划推进全面清理、不考虑向前兼容、保留微内核与核心可复用组件；34 ACC 状态与判据、历史面只读、命令面/权限表/proto/操作员配置为硬约束，不随本 ADR 变动。

## 决策

### 1. 修订 ADR 0212 §4：退役零调用诊断二进制与 `apps/output-keeper`

- 删除 `apps/workbench-engine/src/bin/` 下 9 个无任何调用方、脚本、CI 或门控引用的诊断入口：`task_control.rs`、`av_clock_bridge.rs`、`cosyvoice_stream.rs`、`tts_probe.rs`、`avatar_probe.rs`、`av_source_probe.rs`、`avatar_preview.rs`、`external_audio_fault_probe.rs`、`stream_av_probe.rs`；引擎显式 `[[bin]]` 收敛为生产四项：`nai-foundation-engine`、`nai-live-control`、`nai-audition-control`、`nai-probe`。
- 删除 `crates/nai-media-core/src/bin/nai-shared-receiver.rs`（autobins 产物，全库零引用）；保留 `nai-shared-frame-drill.rs`（被 `crates/nai-media-core/tests/{broker,shared_ram}.rs` 活跃使用）。
- 删除 `apps/output-keeper` 整个 crate（3,434 行，含 `frame_slots/{broker,consumer,shared_ram}` 与 `timeline`）；生产输出统一由 `apps/public-output-keeper` 承担。同步从 `Cargo.toml` 的 `members`/`default-members` 与 `xtask/src/deps.rs` 的 `expected_layer`、合成夹具清单中移除。
- 同步清理 `schemas/platform-matrix/platforms.json` 中 15 条指向已删除文件的过期 `source_files` 登记，并退役失去全部实现的 `native-device-smoke` 能力条目；平台矩阵保持 306/306。
- 字段实现层守卫 `scripts/check-workbench-architecture.mjs` 把上述退役路径加入 `RETIRED_PATHS`，并新增「领域库不得反向依赖宿主」红线（含反证自测）。
- 现场诊断若后续需要，另立单一 `nai-diag <subcommand>` 工具包，不恢复散落的十几独立二进制。

### 2. 依赖倒置收口：`nai-studio` 去 `nai-workbench-host`

- 在 `nai-studio` 定义 `PlaybackSupervisor` / `ReplyTicketIssuer` 等端口，替换 `trial/mod.rs` 对 `nai_workbench_host::audition_supervisor::Controller` 与 `faq/drill.rs` 对 `live_supervisor::AutomaticReplyTicket` 的直接类型依赖。
- `crates/nai-workbench-host` 实现上述端口；桌面装配层负责注入具体实例。依赖方向收敛为 `desktop → composer/host/studio`，`studio → contracts/runtime-core`，`host → studio/contracts`。
- 明确肯定：`adapters/storage-sqlite → nai-studio` 实现 `*Store` 端口是**正确依赖倒置**，保留不动。

### 3. 修正上一轮规划对 `nai-plugin-sdk` / `plugins/avatar-2d` 的误判

复核门控后发现二者并非纯死代码：

- `crates/nai-plugin-sdk/src/connector.rs` 是 `scripts/platform/matrix.mjs` 派生平台能力理由码的**唯一源码真源**，`tests/platform/platform-matrix.test.mjs` 直接读取；`xtask/src/lib.rs` 的 `--suite kernel` 与 `--suite hosts` 执行其单测，`tests/contracts/step-overlap.test.mjs` 断言 `hosts = ['nai-plugin-sdk', 'nai-workbench-host']`。
- `plugins/avatar-2d/src/lib.rs` 是 `schemas/config/avatar-2d.schema.json` 的 Rust `include_str!` 消费点，被 `tests/contracts/schema.test.mjs` 钉死为 9 份 Rust 嵌入契约之一。

因此本轮**不删除**二者；退役前置条件为：先把平台理由码常量与 5 份 schema `include_str!` 迁至活跃 crate 并同步门控登记，再单独立项退役。

### 4. 去 Python 化与 Composer 抽取分阶段推进

- R1（Rust shared-memory reader + 统一 HMAC/protobuf 信封 + `BackendSpec`）与 R2（FlashHead ONNX/TensorRT 推理后端）需要数字人真机与模型导出条件；当前 `ACC-V561-SETUP-01` 因内存前提 blocked，不在本轮做不可验证的替换。
- S1（抽出 `nai-composer`，迁出桌面 2,616 行 `inbox_runtime.rs` 与 1,273 行 `workbench.rs` 业务分支）按绞杀者模式分迭代推进，先固化端口与守卫红线，再逐块迁移，避免一次性破坏 38 命令、锁序与真机证据链。

## 理由

- 清理对象均以「全库零引用 + 零门控/脚本/CI 消费」为实证门槛，删除后不改任何生产行为。
- 端口倒置把宿主具体类型挡在领域层之外，是"单一职责、依赖倒置、可复用"的最低代价落点，且为后续无 UI 驱动长稳场次铺路。
- 采用演进式而非一次性重写：项目有 98 项验收单测、306 项契约与平台矩阵、多套真机脚本；一次性改写会丢失隐性修复与踩坑经验（见架构参考 §十一「重构=推倒重来」澄清）。

## 代价与后果

- 现场诊断工具箱收敛，需现场排查时须临时编译对应诊断代码或使用统一 `nai-diag`（待后续落地）。
- `nai-plugin-sdk` 与 `plugins/avatar-2d` 暂留，代码面轻量化收益低于理想终态；前置迁移完成后方可退役。
- Python 仍存在于 FlashHead 视频 worker，纯语音链保持零 Python。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| 一次性删除桌面业务并重写 Composer | 38 命令、56 处锁调用、锁序与真机脚本同批失配，隐性修复丢失风险高，且与当前无法补齐硬件前提的真机回归条件不匹配 |
| 本轮一并退役 `nai-plugin-sdk` 与 `plugins/avatar-2d` | 实测破坏平台矩阵理由码源、xtask kernel/hosts suite 与 9 份 Rust 嵌入 schema 门控；须先迁移承重资产 |
| 本轮直接以 ONNX/TRT 替换 FlashHead Python worker | 无模型导出验证与目标机内存前提（SETUP-01 blocked），无法产出可信 HEAD/PIPE 对标证据，属于不可验证改动 |

## 状态与不变量

Accepted，2026-12-31 起执行。全程保持：34 ACC `3 passed / 1 blocked / 30 pending` 不变；历史面只读；不改操作员模型配置、旧根 `nai.db`、命令面、权限表、proto 与前端；不伪造 CI、真机或试听证据。
