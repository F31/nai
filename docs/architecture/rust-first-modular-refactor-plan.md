# Rust 优先的模块化重构规划（对照 V6.1 完整设计方案）

日期：2026-12-31　·　状态：Proposal（待评审；建议以新 ADR 0213 固化后再动代码）
依据：[V6.1 完整设计方案](../nai-V6.1-Harness自主直播智能体与数字人平台完整设计方案.md) §11–14、[ADR 0212](../adr/0212-deversioning-code-identity-and-module-layout.md)、[去版本化与模块化规划](studio-deversioning-and-modularity-plan.md)、[工程台账](../../project-engineering-file.md)

**目标**　在已完成的去版本化与 34 项 ACC 判据之上，按模块化、组件化、轻量化原则，把系统收敛为「Tauri 2 薄壳 + 单一 Rust 应用装配层 + 纯领域内核 + 端口化适配器 + 可替换推理后端」，最大限度消除 Python 在生产链中的存在，**不考虑向前兼容**（历史面只读、34 ACC 状态与判据不变）。

---

## 1. 结论摘要

功能面已按设计方案 P0–P8 落地，但**工程结构与设计方案 §11.1 存在三处结构性偏差**，且都是长期可维护性、实时性与纯 Rust 化的主要障碍：

| 编号 | 偏差 | 代码级实证 | 影响 |
|---|---|---|---|
| G1 | 桌面壳仍是事实上的应用装配与业务编排中心 | `apps/workbench-desktop/src` **11,956 行 / 21 文件**，承载全部 **38 个 `#[tauri::command]`**；`inbox_runtime.rs` 单文件 **2,616 行、22 个业务结构体**；`workbench.rs` **1,273 行**持有 `Live` 的 9 把 Mutex；两文件合计 **56 处锁调用** | 直接违背 §11.1「统一组合入口，迁出桌面文件中的业务分支」「Live Director 不直接持有 Tauri 状态」；业务无法脱离桌面进程复用，窗口/IPC 与实时调度共锁域 |
| G2 | Python 只存在于数字人视频链，但已渗入 Rust 配置与设置 | 纯语音链零 Python；视频链必经 `flashhead_stream_worker.py`(171)、`flashhead_resident_worker.py`(158)、`avatar_mapping_reader.py`(49)、约 10 个 `avatar_*.py` 模块与 9 个 `_pb2.py`；`avatar/worker.rs::Config` 持有 `python: PathBuf`，`setup.rs`/`visual_settings/mod.rs` 扫描 venv 与 `.py` 文件名 | 违背依赖倒置与「可替换后端」；Python 解释器、PYTHONPATH、shared_memory 实现细节成为 Rust 领域/装配代码的编译期与运行期约束 |
| G3 | 层级倒置与冗余并行实现 | `crates/nai-studio`（领域）→ `crates/nai-workbench-host`（宿主）`trial/mod.rs`、`faq/drill.rs`；桌面直连 5 个底层 crate；`apps/output-keeper` 3,434 行零宿主拉起；`nai-plugin-sdk` 1,823 + `avatar-2d` 675 行零生产 `use`；10 个零调用诊断 bin；双 `Cargo.lock` | 领域纯性受损、组合入口缺位、编译与审计成本虚高 |

**重要肯定**：`adapters/storage-sqlite → nai-studio` 并非违规，而是**正确的依赖倒置**——端口 `*Store` 定义在领域层，SQLite 实现在适配器层（`adapters/storage-sqlite/src/studio.rs` 文件头已注明）。媒体实时路径也符合 §11.1「音频与帧不经 JSON/Base64」：`base64` 仅用于试听片段返回与肖像预览图，不在设备播放帧环路。这两处应保留，不作为重构对象。

---

## 2. 设计方案 §11.1 要求矩阵

| §11.1 层 | 设计要求 | 现状 | 差距 |
|---|---|---|---|
| 工作台 UI | 展示状态快照、编辑草稿、下发意图；不持有播放许可；窗口最小化不影响调度 | React 19 + TS 47 文件，Tauri 2.12 `invoke` 38 命令；状态快照与意图分离 | 基本符合；但 38 命令背后是桌面 Rust 内联业务，而非纯转发 |
| Rust 应用装配 | **统一组合入口，迁出桌面文件中的业务分支，逐个替换，任一时刻只有一个调度者** | 无独立装配 crate；`workbench.rs` + `inbox_runtime.rs` + `commands/` + `setup.rs` 分担装配与业务；`LiveDirector` 被桌面直接驱动 | **核心缺口 G1** |
| Live Director | 纯状态机、单调时钟、虚拟时钟可重放、不持有 GPU/DB/Tauri 状态 | `nai-studio::live_director` 已为纯状态机；但其调用方与队列/时钟/回执结算留在桌面 | 内核合格，**驱动层错位** |
| Harness 服务 | 记忆筛选、上下文装配、工具白名单、输出检查、预算与 deadline | `faq/semantic.rs`、`storytelling_skill`、`seven_domain_memory`、`unattended_safety` 分散在桌面与 studio | 语义与预算逻辑部分留在桌面 `faq/semantic.rs`，需下沉 |
| 平台与提供方适配 | 不互相直接依赖，能力缺失显式标记 | `adapters/llm-openai`、`audio-cpal`、`storage-sqlite`、`nai-studio::danmaku_bridge` 各自独立 | 符合 |
| 媒体控制与执行 | 控制与通道分离，音频与帧不经 JSON/Base64 | `workbench-engine` 6 域目录 + `public-output-keeper`，原始 PCM/帧走独立进程与共享内存 | 符合；Python worker 仍参与视频像素生产（G2） |
| 本机存储 | 单数据根、文件引用、原子提交、访问受控 | `workbench_store.rs` + `studio.rs` 端口实现 | 符合 |
| 运行约束 | **FlashHead 保持隔离的 Python/PyTorch worker，audiocpp 仍是独立服务；纯语音不加载视频模型** | 与设计方案一致；本规划在此基础上进一步提出 Rust 化演进（见 §5） | 设计方案允许 Python 隔离 worker；用户新要求是**在更高层次上取代它**，需以新 ADR 修订 §11.1 |

---

## 3. 代码级审计发现

### 3.1 桌面壳承载了四个不同职责（G1）

`apps/workbench-desktop/src/bin/` 当前职责混装：

- **IPC 适配**：38 个 `#[tauri::command]`，其中 `workbench.rs` 37 个、`inbox_runtime.rs` 1 个；`commands/{domain,runtime}.rs` 1,619 行已开始拆分但仍是 Tauri 处理器。
- **场次装配与状态机**：`Live`（9 把 Mutex：`controller`、`data`、`importing`、`trial`、`recording`、`live_inbox`、`error`、`drill`）+ `SelectedSession`。
- **实时业务编排**：`inbox_runtime.rs` 2,616 行，包含 `LiveInbox`、`ProgramCursor`、`StoryCursor`、`Narration`、`ConversationPreferences`、`PolicyRevisions`、`LiveReview`、`LiveInboxAction`、`InboxClock` 等 22 个结构体，覆盖导演许可、句边界插播、语义审核队列、自动社交、回执结算、时钟唤醒与试听追踪。
- **环境与设备探测**：`setup.rs` 645 行（含 Python venv 探测与 worker 资产校验）、`visual_settings/mod.rs`、`tts_settings/mod.rs`。

台账记载的「阶段 4 桌面壳 1,224 行」仅统计 `workbench.rs` 主入口，未包含 `inbox_runtime.rs`、`commands/`、`setup.rs` 等约 **10,700 行**。按设计方案口径，桌面壳应退化为 IPC 与快照投递，业务分支全部迁出。

### 3.2 依赖方向的三处问题（G3）

当前真实依赖图（节选）：

```text
apps/workbench-desktop ──> 14 crates（含 nai-audio-cpal / nai-foundation-sqlite /
                           nai-llm-openai / nai-avatar-2d / nai-plugin-sdk 直连）
        │
        ├──> nai-studio ──> nai-workbench-host   ← 领域层依赖宿主（层级倒置）
        │        ▲
        │        └── implements *Store ── adapters/storage-sqlite  ← 正确 DIP
        └──> nai-workbench-engine / nai-workbench-host
```

1. **`nai-studio → nai-workbench-host`**：`crates/nai-studio/src/trial/mod.rs` 直接 `use nai_workbench_host::audition_supervisor::Controller` 并构造实例；`faq/drill.rs` 依赖 `live_supervisor::AutomaticReplyTicket`。领域层不应知道进程宿主的具体类型，应在 `nai-studio` 或 `nai-contracts` 定义 `PlaybackSupervisor` / `ReplyTicketIssuer` 端口，由 `nai-workbench-host` 实现并注入。
2. **桌面直连底层适配器**：`faq/semantic.rs` 直接调用 `nai_llm_openai::{run, credential, vault}`；`commands/runtime.rs` 直接调 `nai_audio_cpal::microphone`；`tts_settings`/`setup` 直接依赖 `nai_llm_openai::cosyvoice::ProviderSpec`。应收敛至装配层，桌面只经命令服务访问。
3. **工作区双份清单**：`apps/workbench-desktop` 被 `exclude` 出根 workspace，导致独立 `Cargo.lock`、独立 `[profile.dev.package.*]` 镜像、`build.rs` 生成 manifest 与权限/前端命令字面量四份手写面同步。

### 3.3 Python 混入的精确边界（G2）

按「是否在生产运行路径」分级：

| 级别 | 内容 | 规模 | 去向 |
|---|---|---|---|
| **生产视频链（必需）** | `scripts/flashhead_stream_worker.py`、`flashhead_resident_worker.py`、`avatar_mapping_reader.py`，及其 import 的 `avatar_*.py` 业务模块（约 10 个）、`packages/contracts-python/` 9 个 `_pb2.py` | worker 378 行 + reader 49 行 + 模块若干 + 9 pb2 | R1 去协议层 → R2 用 Rust 推理后端取代 |
| **生产 Rust 侧的 Python 耦合** | `apps/workbench-engine/src/avatar/{worker,process,stream,frames}.rs` 的 `python: PathBuf`、`.py` 脚本名校验、`PYTHONPATH`；`setup.rs::python_executable`、`visual_settings/mod.rs` | 4 个引擎模块 + 2 个桌面模块 | R1 以 `BackendSpec` 枚举替换，运行时不再扫描解释器 |
| **测试/取证链** | `tests/acceptance/avatar_stream_pipe_child.py`、`avatar_stream_roundtrip.py`、若干 `tests/avatar_*_test.py`；CI `foundation.yml` 现场建 `.nai-python` 并装 numpy/protobuf | 92 个 `.py` 中约 12 个活跃 | 随 R2 收敛为 Rust 侧测试；CI 环境步骤下线 |
| **离线研究/历史面** | 其余 `scripts/*.py` 与 `scripts/` 目录 | 1.7 MB 脚本目录 | 按 ADR 0212 历史面只读归档，不计入代码面 |

**诚实边界**：设计方案 §11.1 明确「FlashHead 保持隔离的 Python/PyTorch worker」，且本机 `ACC-V561-SETUP-01` 因内存前提（6.24 GiB < 约 16 GiB）处于 blocked，无法在当前机器验证 GPU 模型替换。因此 R2 必须给出「模型可导出 → Rust 推理」与「自定义 PyTorch 算子不可导出 → 保留隔离 worker 并以 ADR 记例外」两条真实路径，不宣称已全量去 Python。

### 3.4 轻量化清单（不考虑向前兼容）

| 资产 | 规模 | 建议 | 依据 |
|---|---|---|---|
| `apps/output-keeper` | 3,434 行、7 文件（`frame_slots/*`、`timeline/*`、minifb） | 退役；共享帧环路全为 `#[cfg(target_os="linux")]`，生产走 `public-output-keeper` | 零宿主拉起（ADR 0212 §4 曾保留，建议新 ADR 修订） |
| `nai-plugin-sdk` + `plugins/avatar-2d` | 1,823 + 675 行 | 退役或以 Rust-native 后端端口取代 | 桌面已声明依赖但生产零 `use`；SDK 仅被退役中的 `output-keeper` 引用 |
| 10 个零调用诊断 bin | 见 `apps/workbench-engine/Cargo.toml` 显式 `[[bin]]` | 收敛为单一 `nai-diag <subcommand>`，或按现场工具箱单列发布包、退出 CI 默认构建 | ADR 0212 §4 已裁定保留为显式二进制；修订需新 ADR |
| 双 `Cargo.lock` / profile 镜像 | 桌面 exclude | 合并进根 workspace，统一 `default-members` 与 dev profile | 消除重复维护 |
| 38 命令四清单 | `generate_handler!`、`build.rs` manifest、`permissions/workbench.toml`、TS 字面量 | 由 `schemas/workbench/commands.json` 宏/代码生成其余三面，架构守卫保留判据 | 保持「UI 调用 ⊆ 已注册 = 已授权」单点真源 |

**2026-12-31 实测修正（[ADR 0213](../adr/0213-rust-first-cleanup-and-port-inversion.md)）**：上表将 `nai-plugin-sdk` 列为可退役属误判——其 `connector.rs` 是平台矩阵理由码源码真源，`xtask` `--suite kernel`/`hosts` 执行其单测，`plugins/avatar-2d` 承担 9 份 Rust `include_str!` schema 之一；二者须先迁移承重资产再退役。本轮已按 ADR 0213 完成 9 个零调用诊断 bin、`nai-shared-receiver` 与 `apps/output-keeper` 退役，以及 `nai-studio` 宿主端口倒置。

---

## 4. 目标架构

### 4.1 分层与依赖方向（严格单向）

```text
apps/workbench-desktop (Tauri 2 薄壳，React 19/TS UI)
   │  仅 IPC 转发 / 权限 / 窗口 / 状态快照，< 1,500 行
   ▼
crates/nai-composer  [新增：唯一应用装配与场次编排]
   │  session / inbox / director_driver / supervision / checkpoint
   │  单写者事件循环；不依赖 tauri、rusqlite、任何具体模型 SDK
   ├──> crates/nai-studio（纯领域状态机 + 端口 Trait）
   │       ▲ implements
   │       └── adapters/*、crates/nai-workbench-host
   └──> crates/nai-contracts（DTO 与稳定身份）
```

### 4.2 端口清单（依赖倒置落地）

| 端口（定义位置） | 实现 | 取代的直连 |
|---|---|---|
| `TextGeneration` / `SpeechSynthesis` / `CredentialVault`（`nai-studio` 或 `nai-contracts`） | `adapters/llm-openai` | `faq/semantic.rs` → `nai_llm_openai::*` |
| `PlaybackReceiptSink` / `AudioCapture`（`nai-studio`） | `adapters/audio-cpal`、`apps/public-output-keeper` | `commands/runtime.rs` → `nai_audio_cpal::*` |
| `*Store`（已存在，`nai-studio`） | `adapters/storage-sqlite` | 保持现状（正确 DIP） |
| `PlaybackSupervisor` / `ReplyTicketIssuer`（`nai-studio`） | `crates/nai-workbench-host` | `trial/mod.rs`、`faq/drill.rs` → `nai_workbench_host::*` |
| `AvatarInferenceBackend`（`nai-studio` 或 `nai-composer`） | `NativeRustBackend`（目标）/ `IsolatedWorkerBackend`（过渡） | `avatar/worker.rs` 的 `python: PathBuf` + `.py` 文件名 |

### 4.3 `nai-composer` 的单一职责与迁移来源

| Composer 子模块 | 迁入来源 | 职责 |
|---|---|---|
| `session` | `workbench.rs::Live` / `SelectedSession` | 场次快照、冻结配置、硬截止、锁序与代次；单写者状态 |
| `director_driver` | `inbox_runtime.rs::director_request` / `commit_program_receipt` / `commit_story_receipt` | 驱动 `LiveDirector`，按单调时钟与设备回执推进，不直接持有媒体 |
| `inbox` | `inbox_runtime.rs::LiveInbox`、`dispatch_review`、`live_inbox_action`、自动社交与合并窗口 | 事件校验、去重、优先级、饥饿保护、过期清理 |
| `supervision` | `setup.rs`、`unattended_safety` 装配部分 | 开播准入、故障注入、降级、P0 独立静音路径 |
| `checkpoint` | `playback_checkpoint` 调用点与 `session_evidence` 装配 | 原子结算与不确定区间，崩溃后只展示断点、不自行恢复公开输出 |

Composer 可在**无 Tauri、无窗口、无 UI** 的 CLI 或多场次压测器中直接驱动同一套场次调度——这是复用性的核心收益，也直接服务 30 分钟 / 2 小时 / 4–8 小时真实长稳取证。

---

## 5. 去 Python 化路线（R1 → R2 → R3）

### R1：协议与控制面 Rust 化（不改模型权重，风险低、收益确定）

1. **`avatar_mapping_reader.py`（49 行）→ Rust 读取器**：把 `multiprocessing.shared_memory` 的固定映射布局与读取协议迁至 `crates/nai-media-core` 或 `apps/workbench-engine/src/avatar/frames.rs`；消除 Python 解释器作为共享内存 reader 的必要性。
2. **HMAC 签名与 protobuf 信封统一**：`flashhead_*_worker.py` 中的 `hmac.digest(token, SerializeToString(deterministic=True), 'sha256')` 与长度前缀封包（`<I` + payload）与 Rust 侧 `nai-workbench-engine/src/avatar/{stream,worker}.rs` 合并为同一份 Rust 编解码组件；Python worker 退化为「只接收已签名控制、只返回推理帧」的薄适配层。
3. **`BackendSpec` 替换 `python: PathBuf`**：`avatar/worker.rs::Config` 与桌面 `setup.rs` / `visual_settings/mod.rs` 不再持有或扫描 `python.exe` 与 `.py` 文件名，改为 `enum BackendSpec { NativeRust { model, device }, IsolatedWorker { exe, args } }`；纯语音模式直接不入视频后端分支。

**R1 判据**：Rust 配置与设置代码中零 `.py` / `python` 路径字段；`avatar_mapping_reader.py` 删除；现有 `p3-trial`/`p3-perm`/`p3-llm`/`p3-bridge` 与引擎单测读数不变；数字人短句在隔离 worker 下仍逐帧对齐。

### R2：推理后端 Rust 化（独立大工程，需模型与硬件前提）

1. 将 FlashHead Lite 的推理图导出为 **ONNX 或 TensorRT Engine**（自定义 PyTorch 算子需先 Rust/ CUDA 等价实现或算子替换）。
2. Rust 侧以 `ort`（CUDA Execution Provider）或 `candle` 在**独立进程**按需加载，继承现有 `env_clear()` 隔离、签名控制通道、HMAC 回执、epoch 拒绝与安全帧语义；纯语音零加载不变。
3. 以 `HEAD-01`（10 分钟无 OOM，记录 VRAM/RAM/温度/功耗/FPS/首帧/首音）和 `PIPE-01/02`（AV ≤120 ms、1280×720@25fps ≥20 fps、掉帧 <5%）作 A/B 判据，不以局部截图升级结论。
4. 若模型不可导出，**不伪装去 Python**：以新 ADR 明确记录例外，把 Python 严格限定为「单一可拔除推理后端」，并在 R1 后彻底移除其对控制、协议、共享内存读取和桌面配置的所有渗透。

**R2 判据**：生产链 Python 进程数降为 0（可导出路径）；或保留 1 个隔离推理进程且 Rust 侧零 Python 配置耦合（例外路径）。

### R3：资产与 CI 面收敛

R2 完成后删除 `packages/contracts-python/` 9 个 `_pb2.py`、`@nai/contracts` 之外的跨语言 Python 契约，并从 `.github/workflows/foundation.yml` 下线 `.nai-python` venv 创建与 Python 跨语言用例；`scripts/` 仅保留生产链必需脚本与按 ADR 0212 只读归档的历史面。

---

## 6. 架构守卫补强（可执行判据）

在 `scripts/check-workbench-architecture.mjs` 与 `tests/acceptance/workbench-architecture.test.cjs` 中新增四条静态规则，按阶段开启：

1. **领域纯性**：`crates/nai-studio` 禁止直接 `use nai_workbench_host::*`（S2 起）。
2. **桌面薄壳**：`apps/workbench-desktop/src` 禁止直接 `use nai_audio_cpal / nai_llm_openai / nai_foundation_sqlite / nai_avatar_2d / nai_plugin_sdk`（S2 起）；桌面 `#[tauri::command]` 处理器只允许调用 `nai_composer` 接口（S1 起）。
3. **去 Python 化**：`apps/workbench-engine/src/avatar/*`、`apps/workbench-desktop/src/bin/*` 禁止出现 `python:` 配置字段、`.py` 脚本字面量与 `python_executable`（R1 起，例外清单只减不增）。
4. **装配唯一性**：`generate_handler!` 命令数 = `schemas/workbench/commands.json` 命令数，且只允许一处 `LiveDirector::new` 构造点（S1 起）。

所有规则沿用现有「历史面只读、代码面零容忍 + 显式例外」范式，不新增第二套守卫框架。

---

## 7. 分阶段路线图与判据

| 阶段 | 动作 | 退出判据（可验证） | 不变量 |
|---|---|---|---|
| **S0 架构冻结** | 新立 ADR 0213，明确修订 ADR 0212 §4 与设计方案 §11.1；登记端口清单与退役清单 | ADR 通过评审；守卫新增规则先以红线测试入库 | 34 ACC `3/1/30` 不变；历史面只读 |
| **S1 抽 Composer** | 新建 `crates/nai-composer`，迁出 `inbox_runtime.rs` 与 `workbench.rs` 业务分支；38 命令改纯转发 | 桌面壳 <1,500 行；Composer 零 `tauri` 依赖；桌面单测 77、studio 112、引擎 150、验收 98 与 `p3-*` 真机读数不变 | 单一播放许可、P0 静音不等待普通锁 ｜ **进展（2026-12-31）**：ADR 0215 立项 `crates/nai-composer`（`layer=composer`，依赖仅 contracts/studio/serde，xtask 层规则与守卫边界已接入）；第一刀迁出 `conversation`/`reply`/`narration`，第二刀新增 `inbox`/`safety`/`director_driver` 与 `reply` 结算映射（审核候选类型与生命周期、安全闭锁计划、导演请求、回执 disposition，composer 20/20；`inbox_runtime.rs` 2,616→2,193 行、`workbench.rs` 1,276→1,283 行，桌面 77/0/6 不变）；第三刀以 `ReviewQueue` 托管审核槽位与单调序号、`fallback_review` 收拢拒绝兜底、`Narration::view` 收拢讲稿视图（composer 23/23；`inbox_runtime.rs` 2,193→2,146 行）；第四刀以 `preview_slot`/`ReviewSlot`/`PlaybackView` 收拢槽位解析、`social_preview`/`faq_candidate`/`semantic_faq`/`chat_review` 收拢四类候选构造、`SocialKind` 与 `matches_preview`/`social_kind` 收拢社交分类与确认校验（composer 26/26；`inbox_runtime.rs` 2,146→2,137 行）；第五刀以 `LiveInboxAction`/`InboxMode` 与 `start_for`/`takes_trial`/`social_kind` 收拢动作语义、`start_admission`/`smart_enable_admission`/`auto_social_enable_admission`/`avatar_enable_admission`/`review_action_admission` 收拢准入、`blocks_preview`/`auto_social_failure`/`llm_fallback_eligible` 收拢占用与失败分类（composer 35/35；`inbox_runtime.rs` 2,137→2,079 行）；第六刀以 `social_preview_admission`/`faq_preview_admission`/`confirm_source_admission`/`social_confirm_admission`/`faq_confirm_admission`/`avatar_confirm_admission`/`visual_confirm_admission` 收拢预览与确认前置、`smart_review_admission`/`auto_speak_ready`/`auto_speak_failure`/`ReviewQueue::auto_speak_candidate` 收拢队列提升与派发、`social_answer`/`playback_view` 收拢社交合并与槽位快照（composer 41/41；`inbox_runtime.rs` 2,079→2,061 行）；`LiveInbox`/`Live`/39 命令仍在桌面壳，桌面 `<1,500` 行目标远未达成 |
| **S2 依赖倒置收口** | studio 端口化去 host；桌面去 5 个底层 crate 直连；合并 workspace 与双 lock | `nai-studio` 零 `nai_workbench_host` 引用；单 `Cargo.lock`；契约/平台 306、OpenSpec 207、文档链接 22 全绿 | proto 包名、命令面、权限表、数据根不变 |
| **S3 R1 协议去 Python** | Rust shared-memory reader + 统一签名信封 + `BackendSpec` | Rust 配置零 `.py`/`python`；`avatar_mapping_reader.py` 删除；真机短句帧/采样对齐 | 数字人隔离进程边界与 `env_clear()` 不变 ｜ **进展（2026-12-31）**：shared-memory reader 已完成并单独落地（ADR 0214）；签名信封已统一到 `avatar::envelope`（R1 第二刀）；`BackendSpec` 已取代引擎/桌面 `python` 字段与 `.py` 路径字面量，隔离后端由 `scripts/avatar-backend.json` 描述符声明（R1 第三刀）；守卫已把「除 `adapters/shared-memory` 外零 `unsafe`」与「引擎/桌面/领域库生产代码不得命名解释器」写成静态判据（第 6、7 组，16/16 自测）；真机逐帧对齐与推理后端（R2）仍未做 |
| **S4 R2 推理 Rust 化** | FlashHead 导出 ONNX/TRT + `ort`/`candle` 独立进程 | 生产 Python 进程 = 0，或 ADR 例外保留 1 个隔离推理进程；HEAD-01/PIPE 实测对标 | 纯语音零视频模型加载；audiocpp 独立服务不变 |
| **S5 轻量化退役** | 退役 `output-keeper`、插件 SDK、`avatar-2d`；诊断 bin 收敛；命令面代码生成 | 二进制与 crate 数下降；CI 时长下降；凭据扫描、clippy `-D warnings`、架构守卫全绿 | 不触碰 342 归档变更、816 报告、`tests/legacy` 与生成契约 |
| **S6 证据放行** | 以无 UI Composer 驱动 30 分钟混合场、2 小时干预、4–8 小时长稳 | 7 个活动实施包未勾项与 30 项 ACC 按 T/E/U 落证；7 条硬性否决项零发生 | 不以单测或合成链升级 ACC |

**过渡期能力项（不属 S0–S6，单独记账）**
- **TTS 投递策略 P0+P1（2026-12-31）**：`Delivery{Auto,Sentence,Streaming}` 与 `DeliveryMode` 纯策略落在 `nai-runtime-core::tts`，provider 以 `STREAMING` 常量声明增量能力（当前 Qwen/audiocpp 均 `false`，`auto`/`sentence` 行为零变化，强制 `streaming` 失败关闭）；`speech/tts.rs` 拆句级 floor 重试与流式直通释放（短尾显式失败、不可回滚）；预准备 `prepared_asset::identity` 拒绝流式；桌面 `tts_settings` 增 `delivery` 字段。P2 经评估不新增 `ScriptSchedule`（释放规则是唯一差异，切句/预取/GPU 生产者形状两种模式相同），仅将 `delivery_mode` 写入 `script.json`；P3 入口收口未做，真实流式 provider 尚未接入。见 [TTS 投递策略报告](../reports/2026-12-31-v61-tts-delivery-mode.md) 与 [ADR 0216](../adr/0216-tts-delivery-mode-and-streaming-capability.md)。
- **清理第一批：旧预览栈/character 链退役（2026-12-31）**：删 `avatar/{preview,batch,frame_feed,input}.rs`、`avatar/worker.rs` 旧 `Resident` 与两个校验器、`live/task_control.rs`、`nai-media-core` 的 `character_{host,license,workbench}` 与 `video_clock`、`nai-contracts/character.rs`，以及 10 条源码零引用依赖（桌面 7 条 + studio `zeroize` + llm-openai `sha2` + keeper `tempfile`），重生成两处锁文件；`platforms.json` 与守卫 `RETIRED_PATHS` 同步。删 4,107 行、增 17 行（净 −4,090）；引擎库 154/2/10→133/2/7（减少用例全在被删模块）；`plugins/avatar-2d` 与 `nai-plugin-sdk` 已无外部依赖方，留待 S5 退役。见 [清理报告](../reports/2026-12-31-v61-cleanup-batch-one.md) 与 [ADR 0217](../adr/0217-retire-clip-preview-and-character-chain.md)。
- **清理第二批：插件 SDK / 2D 演练包 / personal_policy 退役（2026-12-31）**：删 `crates/nai-plugin-sdk` 与 `plugins/avatar-2d`（workspace 20→18 包），`UnavailableReason` 迁入 `nai-contracts::platform_unavailable`，平台矩阵去掉 `render-drill-backend` 能力；退役 `personal_policy` 全组与插件/2D 契约 schema、TS 生成物；`--suite kernel` 改 `nai-kernel+nai-contracts`、`hosts` 改单包。删 4,604 行、增 79 行（净 −4,525）。见 [清理报告](../reports/2026-12-31-v61-cleanup-batch-two.md) 与 [ADR 0218](../adr/0218-retire-plugin-sdk-avatar-2d-and-personal-policy.md)。
- **依赖探测对齐 `BackendSpec`（2027-01-01）**：`dependency_probe` 的 `python`/`torch` 改读 `cache/default-avatar.json` 的 `backend`（`isolated_worker` 的 `executable`/`entry`），删除 `avatar.worker_python` 读取与裸解释器回退；`default_config` 不再写 `worker_python`。见 [报告](../reports/2027-01-01-v61-probe-backend-spec.md) 与 [ADR 0219](../adr/0219-probe-follows-backend-spec.md)。
- **肖像导入收敛到单一照片组件（2027-01-01）**：`nai-avatar-files::photo` 统一为 JPEG ≤8 MiB、`inspect_jpeg`、内容寻址 `avatar-photos/<sha256>.jpg` 与 `PHOTO_*` 错误码（新增 `read_photo_file`/`stored_photo_path`）；`workbench_store::import_asset` 按类型拆分，肖像走照片组件并写内容寻址路径；桌面 `visual_settings`/`setup` 删除自带校验与哈希，经 `portrait_error()` 映射回原有 `PORTRAIT_*` 阻断码；PNG 不再准入、旧肖像行不迁移。见 [报告](../reports/2027-01-01-v61-portrait-photo-store.md) 与 [ADR 0220](../adr/0220-portrait-import-photo-store.md)。
- **试听/预览收口（2027-01-01）**：核清 `PreparedSession::{prepare,play,play_controlled,play_prepared}` 全仓零调用方且为旧验收形态；删除这四个 API、`InputSource::Provider` 与 `stream_audio::audition_in_task`，`play_inner` 收敛为必须传入受控 `Operation`（去掉 `stop_ms`/`manual`/`diagnostic`/`parent: Option`），在用 `play_source`/`play_prepared_in` 行为不变；语音彩排保持纯语音（`audition_control`），数字人音画由 `stream_script::play`→`play_source` 覆盖，不接 `PreparedSession`。见 [报告](../reports/2027-01-01-v61-audition-preview-closeout.md) 与 [ADR 0221](../adr/0221-audition-preview-closeout.md)。
- **TTS P3 入口收口（2027-01-01）**：封存入口（试听封存、预准备资产、预热、预准备身份）与实时入口分离投递策略——`nai-runtime-core::tts::Delivery` 增 `sealed()`（`Auto|Sentence -> Sentence`、`Streaming -> InvalidArgument`），`cosyvoice::Config` 增 `sealed_mode()`，`speech::tts` 增 `sealed`/`sealed_observed` 并让 `stream` 直接在 `delivery_mode()` 分派（删原 `stream_observed` 包装与 `direct_release` 的 `issue` 参数）；`audition_control::sealed_audition`、`stream_synthesis::generate_media`、`voice_preparation::prepare`、`prepared_asset::identity` 改走封存策略，`auto` 不再因可流式 provider 让预准备整链失败；删零调用 `stream_synthesis::generate`/`FramesOnly`；实时入口（`narration`/`Pipeline`/`gpu_producer`、`live/control.rs` 启动校验）不变。真实流式 provider 仍未接入（本机两 TTS 端口无监听）。见 [报告](../reports/2027-01-01-v61-tts-p3-entry-closeout.md) 与 [ADR 0222](../adr/0222-tts-sealed-entries.md)。- **TTS 流式接通（2027-01-01）**：退役 `audiocpp::STREAMING` 常量，改为每配置 `AudiocppVoice.streaming: bool`（`serde(default, skip_serializing_if)`，旧配置零变化），`check()` 经 `GET /models` 核对 `mode == "streaming"` 否则 `CapabilityUnavailable`；`audiocpp::sentence_observed`（原 `stream_observed` 更名，行为不变）与新增 `streaming_observed` 并列，后者 SSE 增量、不 trim、`accept` 内严格 `max_samples` 与偶数长度、超限 `ResourceExhausted` + `TTS_SAMPLE_LIMIT`；新增 `llm-openai::sse::Decoder`（有界行式 2 MiB、只取 `data:`）与 `tts::run_stream`（`response_format: pcm` + `stream_format: sse` + `max_tokens`，三路 select 含 20 ms 取消轮询，`content-type` 必须 `text/event-stream`，非 2xx `OutcomeUnknown`）；`stream_event`/`StreamState` 校验回执顺序并拒绝坏 base64/奇数长度/EOF 无回执/`done` 后 delta/`error` 事件，未知事件忽略；`max_tokens = clamp(ceil(max_samples/1920)+25, 1, 2048)`；`cosyvoice::stream_observed` 按 `delivery_mode()` 分派（`Streaming` 仅 `Audiocpp`，Qwen `InvalidArgument`），`sealed_observed` 恒句级；依赖加 `base64 = "=0.22.1"` 并同步两份 `Cargo.lock`。在线实测（`127.0.0.1:50004` `qwen3-base-stream`）首包 99–1 322 ms、整段 1 349–4 843 ms，模型不生 EOS 时在 466 560 样本后被预算显式截断；`cosyvoice3`（`mode: offline`）流式请求被服务端 500 拒绝，因此不能全局置真。见 [报告](../reports/2027-01-01-v61-tts-streaming-sse.md) 与 [ADR 0223](../adr/0223-tts-streaming-sse.md)。
- **TTS 流式句首缓冲（2027-01-01）**：只读实测 `qwen3-base-stream` 前导静音恒 2 样本（不做前缀 trim），首块 80 ms 后接 3 840/7 680/15 360 至 23 040 样本，慢速 0.83–1.74× 与快速 5.77–6.30× 两种工况；试听（`audition_control` 非封存）是唯一无 `PcmGate` 的流式入口，0.1 s 设备预填在慢速工况会以 `NAI_STREAM_DEVICE_UNDERRUN reason=PCM_SUPPLY` 失败。`audio/stream_audio.rs` 增 `STREAMING_PREFILL_SAMPLES=48_000` 与 `Options::for_delivery(DeliveryMode)`（`Sentence -> 默认 2 400`，`Streaming -> 48 000`），`audition_control` 按 `config.delivery_mode()` 选用；`direct_release`/`PcmGate`/`run_source`/适配器不动。见 [报告](../reports/2027-01-01-v61-tts-stream-leadin-prefill.md) 与 [ADR 0224](../adr/0224-tts-stream-leadin-prefill.md)。
- **TTS 流式在线分位统计（2027-01-01）**：固化只读探针 `scripts/probe-tts-streaming-stats.mjs`（与 `streaming_observed` 同形请求、先核对 `mode == "streaming"`、逐轮保留 `arrivals`、最近秩序统计量给分位、失败单列、不写配置与生产代码），补完 ADR 0224 遗留项。快速工况 28/28：`ttft` p50 33–35 ms、`rtFactor` 5.62–6.05×、全部预填 0 干涸。见 [报告](../reports/2027-01-01-v61-tts-streaming-stats-probe.md) 与 [ADR 0225](../adr/0225-tts-streaming-stats-probe.md)。
- **TTS 流式投递下的预准备（2027-01-01）**：warmup 门从 `sealed_mode()` 改为 `delivery_mode()`（显式 `Streaming` + 能力声明恢复预热，与 `Auto` 同走增量传输；不可兑现请求仍在 provider work 前拒绝），`prepare` 拆出可注入 `prepare_with`；prepared assets 维持封存拒绝（整段产物 + 帧门控消费无法兑现流式偏好，流式 live 路径消费预取槽）。语义澄清：ADR 0216 的「不静默降级」约束有释放面的入口，预热无释放面。见 [报告](../reports/2027-01-01-v61-tts-streaming-warmup-dispatch.md) 与 [ADR 0226](../adr/0226-tts-streaming-warmup-dispatch.md)。
- **S2 第一步：桌面适配器直连红线（2027-01-01）**：studio 零 host 判据已达成；桌面五 crate 直连库存冻结为 10 文件 44 处（`nai_llm_openai` 35 / `nai_foundation_sqlite` 6 / `nai_audio_cpal` 3；两个已删 crate 保留禁令），守卫 `DESKTOP_FORBIDDEN_ADAPTER_CODE` + `DESKTOP_ADAPTER_EXCEPTIONS` 只减不增（失效例外强制摘除），红线自测 +3；44 处直连与双 lock 未收口，不宣称 S2 完成。见 [报告](../reports/2027-01-01-v61-desktop-adapter-redline.md) 与 [ADR 0227](../adr/0227-desktop-adapter-redline.md)。
- **S2 第一块摘除：语音录制门面进 host（2027-01-01）**：`nai_audio_cpal` 桌面直连归零——host 新增 `voice_recorder` 门面（命令面/错误码/JSON 形状不变），桌面 `Cargo.toml` 移除直连，例外清单 10→9 文件 44→41 处；`nai_foundation_sqlite` 重评为最深块（`DataRoot` 门面 + 装配点构造三个 SQLite Store 注入 studio 端口）单独记账。见 [报告](../reports/2027-01-01-v61-voice-recorder-host-facade.md) 与 [ADR 0228](../adr/0228-voice-recorder-host-facade.md)。
- **S2 第二块摘除：TTS 设置与音色探测进 host（2027-01-01）**：host 新增 `tts_provider` 门面——`Config`/`ProviderSpec` 经 `pub use` 再导出（共享 schema 单一来源不镜像），全部活体探测（discover/list_voices/health/check）收进门面，错误码与探测顺序逐字保留；桌面 `tts_settings`/`setup` 摘出例外清单（9→7 文件，41→19 处）。见 [报告](../reports/2027-01-01-v61-tts-provider-host-facade.md) 与 [ADR 0229](../adr/0229-tts-provider-host-facade.md)。
- **S2 第三块摘除：FAQ 语义 LLM 运行与凭据保险库进 host（2027-01-01）**：host 新增 `llm_provider` 门面——`credential`/`vault` 子模块 `pub use` 原样再导出、`endpoint_path` 转发 URL 校验（返回路径字符串，桌面不再命名适配器 Url）、`run`/`run_with_connect_budget` 逐参数转发保持 `LlmWorkerResult` 形状；桌面 `faq/semantic.rs` 13 处全部改走门面，错误码映射与连接预算逐字不变，`nai_llm_openai` 桌面直连归零，例外清单 7→6 文件 19→6 处（余量全部为 `nai_foundation_sqlite`）。见 [报告](../reports/2027-01-01-v61-faq-llm-provider-host-facade.md) 与 [ADR 0230](../adr/0230-faq-llm-provider-host-facade.md)。
- **S2 收口：桌面存储改道 engine `shell_storage` 装配层门面，例外清单清零（2027-01-01）**：首试 host `persistence` 门面被域禁令正确拦截（`FORBIDDEN_DOMAIN_DEPS`/ADR 0149 禁止域 crate 绑存储实现，与 audio-cpal/llm-openai 不同）；改道 engine——`shell_storage` 模块 `pub use nai_foundation_sqlite::{studio, workbench_store}` 原样再导出（依据 ADR 0149「engine 负责装配」），桌面 6 文件 76 处符号使用零改动，桌面 `Cargo.toml` 摘除 sqlite 直连与 llm 死声明；例外清单 10 文件 44 处 → **0**，**S2 判据②达成**；完整 trait 端口化另行记账，双 lock 合并为 S2 最后一项。见 [报告](../reports/2027-01-01-v61-shell-storage-engine-facade.md) 与 [ADR 0231](../adr/0231-shell-storage-engine-facade.md)。
- **S2 判据③：桌面并入根 workspace，单 `Cargo.lock` 收口（2027-01-01）**：根 `members` 加桌面、删 `exclude`，桌面删 `[workspace]` 与镜像 profile、补 `layer="app"`，删桌面 `Cargo.lock`（根 lock 614 包收编桌面树，双版本分叉收敛）；`metadata --locked` 过即 CI `--locked` 等价，门控命令不变；check-deps 19 包、桌面 79/0/6、workflow 契约 14/14。**S2 三判据全部达成**。见 [报告](../reports/2027-01-01-v61-single-cargo-lock-merge.md) 与 [ADR 0232](../adr/0232-single-cargo-lock-workspace-merge.md)。

---

## 8. 风险、裁定项与不变量

**技术风险**
- S1 锁序迁移：`Live` 的 9 把 Mutex 与 56 处锁调用必须先梳理锁序（现有 `trial → inbox` 等规则），改为单写者事件循环后逐场回归；不可在迁移中放宽 `TRIAL_ACTIVE`/`LIVE_VOICE_ACTIVE` 守卫。
- S4 数值等价：ONNX/TRT 转换可能改变口型与时序，必须用 `HEAD-02` 30 分钟盲评与 `PIPE-01/02` 实测对比，不能仅凭帧率宣称等价。
- 硬件前提：`ACC-V561-SETUP-01` 仍受目标机内存约束，S4 的真实性能验收需先补齐约 16 GiB 提交前提。

**需操作员裁定**
1. 是否批准新 ADR 0213 修订 ADR 0212 §4（退役 `output-keeper`、插件系统，收敛 10 个诊断 bin）。
2. FlashHead 模型是否具备 ONNX/TensorRT 导出条件，或是否接受「R1 完成后保留 1 个隔离 Python 推理后端」的例外路线。
3. S0–S5 与真实平台场次（S6）的排期先后：建议先 S1/S2（架构收益最大、零硬件前提），再 S3，最后视模型条件推进 S4。

**全程不变量**
- 不改 34 ACC 判据与状态（`3 passed / 1 blocked / 30 pending`），不伪造 CI、真机或试听证据。
- 不修改操作员模型配置、旧根 `nai.db`、命令面、权限表、proto 与前端契约；历史面（`docs/`、`openspec/`、`tests/legacy/`）只读。
- 不考虑向前兼容：删除与重命名一步到位，不留 shim、兼容开关或双路径并行。
