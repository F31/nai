# ADR 0212：代码与工具链去版本化收口（废止白名单冻结、域目录重构与历史面边界）

日期：2026-12-30。状态：Accepted（即日实施并替换 ADR 0211 方案 A 的白名单冻结策略；不改业务行为、不改 34 ACC 状态与判据、不改对外 proto 包名/命令/权限）。

依据：[夜航工作台命名去版本化与架构重构规划](../architecture/studio-deversioning-and-modularity-plan.md)、[ADR 0211](0211-workbench-command-catalog-and-stable-identifiers.md)、[工程档案](../../project-engineering-file.md) §7。

## 背景

ADR 0211 阶段 3–6 只清了对外稳定契约面（38 条命令、`schemas/studio/*`、`nai.studio.*` proto、capability/window/identifier、`NAI_*` 环境变量、前端入口）。为让剩余项可继续交付，阶段 6 采用了「方案 A」：用 669 项 `PRESERVED_V561_TREES` 白名单把内部实现里的 `v561` 前缀冻结合法化。实际结果是：

- 代码/工具面仍有 **671 个含 `v561` 的跟踪路径、121 个非文档非验收文件**；`apps/workbench-engine` 40 个平铺模块、15 个二进制、`crates/nai-media-core` 6 个模块、`crates/nai-runtime-core` 2 个模块、`crates/nai-workbench-host` 2 个模块与 10 个集成测试、`adapters/storage-sqlite` 1 个 1,261 行模块与 7 个 `V561*` 类型、`adapters/audio-cpal` 1 个模块、`apps/public-output-keeper` 1 个模块与 1 个测试、21 个脚本、2 个 schema、67 个验收/测试文件、1 个夹具目录全部带历史版本前缀。
- 运行身份仍带版本：生产引擎可执行文件 `v561_live_control.exe`、数据根 `%LOCALAPPDATA%\nai-v561`（被桌面文案、卸载脚本、5 个真机脚本硬编码）。
- 引擎模块按扁平 40 个文件平铺，依赖关系只能靠前缀记忆；3 个探针二进制与若干工具没有任何消费者仍随 autobins 编译。
- 白名单机制本身把「允许保留」变成「需要逐条扩白名单」，与“不再按版本命名代码”的目标相反。

## 决策

### 1. 代码/工具面零 `v561`，历史面只读

- 历史面（允许且不改写）：`docs/`（报告、ADR、设计/基线文档）、`openspec/`（历史 change 与规格）、`tests/legacy/`（只读归档）。版本号只允许出现在这些历史文本、`v<n>` 接口段与 `version` 字段。
- 其余全部跟踪路径（代码、契约生成物、脚本、配置、验收测试、schema、夹具）不得含 `v561`；文件内容（`.rs/.ts/.tsx/.mjs/.cjs/.js/.py/.ps1/.lua/.toml/.json/.yaml/.yml`）不得含 `v561`，唯一例外是验收基线 `tests/acceptance/registry.yaml` 的历史备注（注明历史报告与 `tests/v561` 旧路径，属验收身份，不随代码改名重写）。
- 废止 `PRESERVED_V561_TREES` 白名单冻结；守卫改为「历史面之外禁止出现 + 必须存在的新锚点」正向检查。

### 2. 库层标识（去除类型与模块前缀）

| 现状 | 目标 |
|---|---|
| `adapters/storage-sqlite/src/v561.rs`、模块 `nai_foundation_sqlite::v561` | `src/workbench_store.rs`、`nai_foundation_sqlite::workbench_store` |
| `V561DataRoot` / `V561WorkbenchSetting` / `V561AssetKind` / `V561ImportOptions` / `V561StoreError` / `V561OpenOptions` / `V561ImportedAsset` | `DataRoot` / `WorkbenchSetting` / `AssetKind` / `ImportOptions` / `StoreError` / `RootOpenOptions` / `ImportedAsset` |
| `crates/nai-media-core/src/v561_{audio_lease,clock_bridge,frame_lease,frame_scheduler,leased_output,shared_receiver}.rs` | 同目录去前缀同名模块 |
| `crates/nai-runtime-core/src/v561_narration.rs`、`v561_probe.rs` | `script_preparation.rs`、`dependency_probe.rs` |
| `adapters/audio-cpal/src/v561_clock.rs` | `device_clock.rs` |
| `apps/public-output-keeper/src/v561_stream_audio_output.rs`、`tests/v561_owner_callback.rs` | `stream_audio_output.rs`、`tests/owner_callback.rs` |
| `crates/nai-workbench-host/src/v561_{live,audition}.rs` | `live_supervisor.rs`、`audition_supervisor.rs`；10 个 `tests/v561_*.rs` 去前缀 |

数据库仍是 `nai.db`，表名与设置键（`workbench.*`）不变；本次只改 Rust 模块路径与类型名。

### 3. 引擎按域目录重构（40 模块 → 6 个域）

`apps/workbench-engine/src/` 由平铺文件改为域目录，`lib.rs` 只声明 6 个 `pub mod`：

| 域 | 模块（去前缀） | 原文件 |
|---|---|---|
| `audio/` | `pcm`、`stream_audio`、`stream_clock`、`external_pcm`、`pcm_gate`、`pcm_source`、`stream_clip` | `v561_audio`、`v561_stream_audio`、`v561_stream_clock`、`v561_external_pcm`、`v561_pcm_gate`、`v561_pcm_source`、`v561_stream_clip` |
| `avatar/` | `batch`、`frames`、`input`、`metrics`、`preview`、`process`、`raw`、`stream`、`worker`、`frame_feed` | `v561_avatar_batch` … `v561_avatar_worker`、`v561_frame_feed` |
| `obs/` | `encoder`、`timeline` | `v561_obs_encoder`、`v561_obs_timeline` |
| `display/` | `presentation`、`standby`、`window_witness` | `v561_presentation`、`v561_standby`、`v561_window_witness` |
| `speech/` | `tts`、`voice_preparation`、`narration`、`script_source`、`prepared_asset`、`prepared_plan`、`stream_synthesis`、`gpu_producer`、`stream_script`、`reply_llm`、`reply_playback` | 对应 `v561_*` |
| `live/` | `control`、`continuous_session`、`tasks`、`task_control`、`audition_control`、`stream_output`、`question` | `v561_live_control`、`v561_continuous_session`、`v561_tasks`、`v561_task_control`、`v561_audition_control`、`v561_stream_output`、`v561_question`（含 `question/tests.rs`） |

可见性沿用原 `lib.rs`（`process`/`standby`/`window_witness` 为 crate 内可见，`reply_playback` 为 `pub(crate)`，`obs_encoder`/`continuous_session`/`stream_output`/`stream_script`/`window_witness` 保留 `#[cfg(windows)]`）。外部只有桌面壳引用引擎库：`nai_workbench_engine::v561_live_control` → `live::control`、`v561_audition_control` → `live::audition_control`。

### 4. 二进制与运行身份

- 引擎全部 15 个二进制改为显式 `[[bin]]`，文件去前缀：`live_control.rs`（`nai-live-control`）、`audition_control.rs`（`nai-audition-control`）、`task_control.rs`（`nai-task-control`）、`av_clock_bridge.rs`（`nai-av-clock-bridge`）、`cosyvoice_stream.rs`（`nai-cosyvoice-stream`）、`probe.rs`（`nai-probe`）、`tts_probe.rs`（`nai-tts-probe`）、`avatar_probe.rs`（`nai-avatar-probe`）、`av_source_probe.rs`（`nai-av-source-probe`）、`avatar_preview.rs`（`nai-avatar-preview`）、`external_audio_fault_probe.rs`（`nai-external-audio-fault-probe`）、`stream_av_probe.rs`（`nai-stream-av-probe`）、`foundation.rs`（`nai-foundation-engine`）；诊断样例 `examples/capture_probe.rs`。
- `ENGINE_CONTROL_EXE`：`v561_live_control.exe` → `nai-live-control.exe`（与 `[[bin]]` 产物一致）；OBS 窗口源与隔离录制脚本同步。
- 诊断探针（`nai-avatar-probe`、`nai-av-source-probe`、`nai-stream-av-probe`、`nai-external-audio-fault-probe`、`nai-tts-probe`、`nai-cosyvoice-stream`、`nai-av-clock-bridge`、`nai-task-control`）保留为引擎显式二进制并去前缀；不另建 `tools/` crate（不引入新的工作区成员与层规则复杂度，二进制名本身已与生产进程区分）。已核对无任何脚本/测试/CI 调用。

### 5. 数据根

`DATA_ROOT_DIRNAME`：`nai-v561` → `nai-workbench`（`%LOCALAPPDATA%\nai-workbench`）。**不自动迁移旧根**（项目规则：不向前兼容旧数据与旧配置）；旧根下的模型目录、角色、凭证封套、设置不会被读取，需操作员按新根重新配置。桌面错误文案、设置提示、卸载/重装/隔离录制脚本、真机脚本默认 `--model-db` 路径同步为新根。

### 6. 验收目录与脚本

- `tests/v561/` → `tests/acceptance/`（67 文件；`registry.yaml` 的 34 ACC 状态、判据与备注语义不变）；`schemas/tests/v561-registry.schema.json` → `schemas/tests/acceptance-registry.schema.json`；`schemas/tests/v561-experience-budget.schema.json` → `schemas/tests/acceptance-experience-budget.schema.json`；`tests/fixtures/v561_prepare_failure/` → `tests/fixtures/prepare_failure/`。
- 脚本去 `v561` 段：`check-v561-*` → `check-*`（`check-v561-registry.mjs` → `check-acceptance-registry.mjs`，npm 键 `check:v561-registry` → `check:acceptance-registry`；`check-v561-tts02-longtext-real.mjs` → `check-tts-longtext-real.mjs`）；`assess-v561-*` → `assess-*`；`build-v561-msi.py` → `build-workbench-msi.py`；`obs-v561-recording-watchdog.lua` → `obs-recording-watchdog.lua`；`stop-v561-isolated-recording.ps1` → `stop-isolated-recording.ps1`。
- 同步：`package.json`、`xtask/src/lib.rs`（含 `cargo test -p nai-foundation-sqlite workbench_store` 过滤）、`scripts/contracts/*`、`tests/contracts/*`、`schemas/platform-matrix/platforms.json`、`.github/workflows/foundation.yml`、`scripts/check-workbench-architecture.mjs`。

### 7. 清理（零消费者，已附用法证据）

| 删除项 | 证据 |
|---|---|
| `native/v561-shared-reader/`（`main.cpp`） | Cargo/脚本/CI/测试 0 引用，仅在旧白名单 |
| `scripts/v561_compile_probe.py` | 0 引用，仅在旧白名单 |
| `apps/workbench-engine/src/bin/v561_avatar_input_probe.rs` | 0 引用（模块 `avatar::input` 保留，自带 3 项单测） |
| `apps/workbench-engine/src/bin/v561_stream_owner_probe.rs` | 0 引用（仅历史报告提及） |
| `apps/workbench-engine/src/bin/v561_stream_tts_probe.rs` | 0 引用（仅历史报告提及） |

## 被否备选

- 继续用白名单冻结：把“合法保留”做成需要扩表的例外，等于让版本前缀长期留在生产代码里，与用户诉求相反。
- 只改文件名不改模块路径/类型名：`V561*` 类型与 `v561::` 模块路径仍把版本写进跨 crate 接口。
- 为诊断探针新建 `apps/workbench-tools` crate：只为一个目录名引入工作区成员、层规则与平台矩阵调整，收益低；改为显式 `[[bin]]` 去前缀即可。
- 数据根保留 `nai-v561`：与“代码/运行身份去版本”矛盾；保留旧数据自动迁移又违反“不向前兼容”。选择明示不兼容。

## 边界与风险

- 不修改 `proto` 包名、`schemas/studio/*`、38 条命令、权限 TOML、capability、环境变量（ADR 0211 阶段 3 已完成的稳定契约面）。
- 不修改 34 ACC 判据与状态；`tests/acceptance/registry.yaml` 仅移动位置与同步当前文件引用。
- 旧数据根、旧 exe 名（`v561_live_control.exe`）、旧脚本名一律无别名/无兼容层；依赖它们的本机临时脚本与旧运行目录需按新名重跑。
- 可回滚性：按阶段独立提交（清理、库层、引擎/宿主与身份、数据根、脚本/验收/门控、收尾），任一阶段可单独 `git revert`。
