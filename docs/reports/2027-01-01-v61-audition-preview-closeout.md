# V6.1 试听/预览收口：删除 `PreparedSession` 旧单句验收 API

日期：2027-01-01　·　范围：`apps/workbench-engine/src/live/stream_output.rs`、`apps/workbench-engine/src/audio/stream_audio.rs`、新增 [ADR 0221](../adr/0221-audition-preview-closeout.md)
前序：[肖像导入收敛](2027-01-01-v61-portrait-photo-store.md)、[依赖探测对齐 BackendSpec](2027-01-01-v61-probe-backend-spec.md)

## 1. 先核前提（本轮的核心发现）

审计遗留的「在用功能迁到新抽象」第三项是「试听 / 预览接 `stream_output::PreparedSession::play`」。开工前对调用方做了全仓核对，结论是**该建议的前提不成立**，因此本轮不按字面接线，而是按事实收口：

| 核对项 | 事实 |
|---|---|
| `PreparedSession::play` / `play_controlled` / `play_prepared` / `prepare` | 全仓零调用方：源码、测试、`examples`、脚本均无调用 |
| 这些方法带的分支 | `manual`（点击/空格开始、写 `awaiting-start.json`）、`diagnostic`（5 秒倒计时、`first-submitted.ppm`、播完静置 15 秒）、`stop_ms`（≤20000）——都是人工验收形态，不是产品接口 |
| 数字人音画在用路径 | `live_supervisor` → `live/control.rs`：`Command::Start` → `speech::stream_script::play` → `PreparedSession::gpu_script` + `play_source`；`PrepareContent`/`PlayPrepared` → `speech::prepared_plan` → `play_prepared_in` |
| 纯语音试听在用路径 | `audition_supervisor` → `live/audition_control`：`sealed_audition`（`assemble_reply` + `play_audition_pcm`）；独立进程模式 `audition_plan_in_task` → `stream_audio::audition_plan_with_clock` |
| 设计约束 | V6.1「纯语音不加载视频模型」；`PreparedSession::prepare_in` 会启动 FlashHead 隔离 worker（GPU） |
| `stream_audio::audition_in_task` | 全仓零调用方 |

## 2. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| `PreparedSession` 公开方法 | `prepare` / `play` / `play_controlled` / `play_prepared` 四个无调用方 `pub fn` | 删除；保留 `prepare_in`（`live/control.rs` 用）、`play_source`（`stream_script.rs` 用）、`play_prepared_in`（`prepared_plan.rs` 用） |
| `InputSource` | `Provider(Config, String)` / `Prepared(Clip)` / `Asset(...)` | 删除 `Provider`（仅 `play`/`play_controlled` 构造）；保留 `Prepared`、`Asset` |
| `play_inner` 签名 | `(input, audio, dir, prefill, stop_ms, manual, parent: Option<Operation>, diagnostic, shared_window, shared_audio, standby)` | `(input, audio, dir, prefill, operation: Operation, shared_window, shared_audio, standby)`；两个在用调用点的语义与原值（`0/false/Some(op)/false`）完全等价 |
| `play_inner` 内部分支 | `stop_ms>20000` 校验、`stop_ms` 计时停止、`manual` 等待点击、`diagnostic` 倒计时与播完静置、`first-submitted.ppm` 工件、`diagnostic \|\| manual` 标题切换、`parent` 的 45 s 自建任务 | 全部删除；其余流程（设备时钟选帧、帧预算、就绪预算、进度与电平、OBS、观察者、报告 JSON）不变 |
| `stream_audio` | `audition_in_task`（Windows/非 Windows 两版） | 删除（零调用方）；`audition`（测试用）、`audition_with_clock`（测试用）、`audition_plan_in_task`（`live/audition_control.rs` 用）、`audition_plan_with_source`（测试用）、`play_prepared_with_clock`/`play_prepared_with_gate`（测试用）保留 |
| import | `minifb::{Key, MouseButton, Window, WindowOptions}` | `minifb::{Window, WindowOptions}`（`Key`/`MouseButton` 仅被 `manual` 分支使用） |

未触碰：`live/audition_control.rs`、`audition_supervisor`、`live/control.rs`、`speech/stream_script.rs`、`speech/prepared_plan.rs`、`speech/prepared_asset.rs`、协议、命令面、权限表、前端、操作员配置、`nai.db`。

## 3. 证据

| 项 | 读数 |
|---|---|
| 代码改动 | 2 文件 **+5/−206**（`live/stream_output.rs` +5/−181，`audio/stream_audio.rs` −25） |
| `nai-workbench-engine --lib` | 133 passed / 2 failed / 7 ignored（与基线一致；2 项 `native_*` 为缺 `NAI_AVATAR_PYTHON` 的既有环境边界） |
| `nai-workbench-host --lib` | 23 passed / 0 failed |
| `nai-workbench-host` 全包（带 `NAI_WORKBENCH_ENGINE` / `NAI_FOUNDATION_ENGINE` / `NAI_PUBLIC_OUTPUT_KEEPER` 指向 `target-windows/build/debug` 三个已构建引擎） | **40 passed / 0 failed / 36 ignored**（23 lib + 1 `audition` + 2 `engine` + 10 `foundation` + 3 `public_output` + 1 `review`；ignored 为需真实 provider/设备/音频的 native 用例） |
| clippy | `-p nai-workbench-engine --all-targets -- -D warnings` 0 |
| 改动文件 rustfmt | 通过 |
| 架构守卫 | 通过（38 命令 / 490 历史路径）；自测 **17/17** |
| 依赖边界 | 18 个 workspace 包通过 |
| 契约 + 平台矩阵（workbench 清单 22 文件） | **296/296** |
| 34 ACC | **3 passed / 1 blocked / 30 pending**（未改） |
| 凭据扫描 | 3,975 文件 0 诊断 |

**未运行（不宣称通过）**：`cargo xtask test --suite contracts` 与 `schema --check`（本机缺 protoc 3.21.12）、验收 Python 套件、`p3-*` 真机、数字人端到端场次、CI 结果。

**环境边界（非回归，已定位）**：`cargo xtask test --suite kernel` 中 `nai-contracts --test avatar_stream_contract::rust_signed_inputs_python_consumption_rust_eos` 缺 `NAI_AVATAR_PYTHON`；`cargo xtask test --suite hosts` 中原样调用不注入引擎路径，`engine`/`foundation`/`public_output` 三个测试二进制会在取环境变量的 helper 处 panic（连带 `PoisonError`），按上表补齐三个变量后全包 40/0。一次 `LNK1104` 为并发构建/残留进程占用产物所致，无残留进程后重跑即恢复。

## 4. 结论与未做

- 「在用功能迁到新抽象」三项全部收口：依赖探测对齐 `BackendSpec`（ADR 0219）、肖像导入收敛 `nai-avatar-files::photo`（ADR 0220）、试听/预览核清归属并删除旧验收 API（本 ADR 0221）。
- 试听（纯语音彩排）与数字人音画预览各自保留在用抽象；`PreparedSession::play` 等不再作为「待接线能力」存在。
- 仍未做：数字人音画与语音彩排的真机场次证据；如将来需要产品级「本机预览一句」，应经 `live_start` 或另立带产品契约的命令（走 OpenSpec 与真机证据）。
