# ADR 0221：试听/预览收口——纯语音试听独立不变，删除 `PreparedSession` 旧单句验收 API

- 日期：2027-01-01
- 状态：已采纳
- 关系：关闭 [ADR 0219](0219-probe-follows-backend-spec.md) / [ADR 0220](0220-portrait-import-photo-store.md) 遗留的「在用功能迁到新抽象」最后一项「试听 / 预览接 `stream_output::PreparedSession::play`」

## 背景

审计建议把工作台的「试听一句 / 本机预览」接到 `stream_output::PreparedSession::play(text, stop_ms)`，理由是该函数看起来已具备「单句有界音画播放」能力。本轮先核对调用方与产品语义，结论与建议前提不符：

| 事实 | 证据 |
|---|---|
| `PreparedSession::{prepare, play, play_controlled, play_prepared}` 全仓零调用方 | 源码、测试、`examples`、脚本均无调用；`PreparedSession::prepare_in` 仅被 `live/control.rs` 使用，`play_source` 仅被 `speech/stream_script.rs` 使用，`play_prepared_in` 仅被 `speech/prepared_plan.rs` 使用 |
| `play` 是旧验收接口而非产品接口 | 带 `manual`（点击/空格开始并写 `awaiting-start.json`）、`diagnostic`（5 秒倒计时、`first-submitted.ppm`、播完静置 15 秒）、`stop_ms`（≤20000）三条只服务人工验收的分支 |
| 数字人音画（含「预览」）已在 `PreparedSession` 上 | `live_supervisor` → `live/control.rs`：`Command::Start` 走 `speech::stream_script::play` → `PreparedSession::gpu_script` + `play_source`；`PrepareContent`/`PlayPrepared` 走 `speech::prepared_plan` → `play_prepared_in` |
| 纯语音「试听一句」是另一条在用链路 | `audition_supervisor` → `live/audition_control`：`sealed_audition`（`assemble_reply` + `play_audition_pcm`）；独立进程模式走 `audition_plan_in_task` → `stream_audio::audition_plan_with_clock` |
| 设计基线禁止把纯语音接进视频会话 | V6.1 §1.2/§12「纯语音不加载视频模型」；`PreparedSession::prepare_in` 会启动 FlashHead 隔离 worker（GPU、秒级至分钟级就绪） |
| `stream_audio::audition_in_task` 全仓零调用方 | 仅定义，无调用（`audition` 仍被测试使用，`audition_with_clock` 被测试使用） |

因此「接 `PreparedSession::play`」按字面执行既没有产品落点（对应能力已被 `live_start` 覆盖），也会让语音彩排为一句试听加载视频模型。

## 决策

1. **不把试听接入 `PreparedSession`**。语音彩排（`audition_control` / `audition_supervisor` / `audition_plan_in_task` / `sealed_audition` / `play_audition_pcm`）保持纯语音、协议与命令面不变；数字人「生成并播放」继续经 `live_supervisor` → `live/control.rs` → `stream_script::play` → `PreparedSession::play_source`。
2. **删除 `PreparedSession` 上无调用方的旧单句验收 API**：`prepare`、`play`、`play_controlled`、`play_prepared`，以及只为它们存在的 `InputSource::Provider` 变体。
3. **收敛唯一播放内核 `play_inner`**：去掉 `stop_ms`、`manual`、`diagnostic`、`parent: Option<Operation>` 四个参数与对应分支，改为必须传入受控的 `operation: Operation`；`play_prepared_in` 与 `play_source` 的传参语义与之前完全一致（等价于原 `stop_ms=0, manual=false, parent=Some(op), diagnostic=false`）。`Key` / `MouseButton` 的 `minifb` 引入随之删除。
4. **删除 `stream_audio::audition_in_task`**：试听链上无调用方的入口。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| 把语音彩排（`trial_control`）改走 `PreparedSession::play` | 违反「纯语音不加载视频模型」；为一句试听启动 FlashHead worker 并占用 GPU；`play` 只有验收分支，不是产品接口；还要改 `studio_audition` 协议、`audition_supervisor`、桌面命令面与前端 |
| 保留 `play` 等 API 不接线，留待将来 | 无调用方的 `pub fn` 会被后续审计/开发误读为「已具备的现成能力」，本轮误判即由此而来；`play_inner` 带着三条产品不用的分支 |
| 删除整个 `audition_control` / `audition_supervisor`，试听并入 live 控制进程 | 纯语音试听将绑定视频会话与 FlashHead 生命周期；需改 `studio_audition.proto`、桌面 `trial_*` 命令与前端交互，且要真机场次证据，超出本轮边界 |

## 代价与影响

- 不再有「开窗手工开始 / 限时 / 验收倒计时」形态的单句音画播放接口；如将来需要「本机预览一句」，应经已在用的 `live_start`（`stream_script::play`），或另立带产品契约的命令并走 OpenSpec 与真机证据。
- `awaiting-start.json`、`first-submitted.ppm` 两个验收工件不再产生；仓库内除被删分支自身外无消费者。
- 无行为变化：在用播放路径未改；引擎库 133 passed / 2 failed / 7 ignored 与基线一致（2 项 `native_*` 为缺 `NAI_AVATAR_PYTHON` 的既有环境边界），宿主全包 40 passed / 0 failed / 36 ignored（补齐 `NAI_WORKBENCH_ENGINE` / `NAI_FOUNDATION_ENGINE` / `NAI_PUBLIC_OUTPUT_KEEPER` 三个引擎路径变量）。
- 数字人音画与试听的**真机证据**不在本轮范围，`p3-*`、验收 Python 与数字人端到端仍未运行。
