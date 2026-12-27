# 2026-12-27 V6.1 播放中实时电平进度：回执进度上报与真实输出设备实测

## 1. 范围与结论

补齐上一轮 [输出电平聚合契约](2026-12-27-v61-output-level-contract.md) §5 登记的遗留：「电平目前是设备会话累计值且只在状态事件（带报告）更新；如需逐帧实时表计，需在播放循环中周期性上报」。

本轮在**不新增命令、不改权限、不改 OpenSpec 需求、不改契约字段**的前提下，把设备回执里已有的电平与采样计数在**播放进行中**送到既有 `Event` 流：

- **进度源**：`v561_continuous_session` 的认证回执循环本来每 ~20–50ms 就收到一份带 MAC 的 `Receipt`（含 `received_samples`/`played_samples` 与设备侧累计 `output_peak_q16`/`output_rms_q16`）。新增 `ProgressPump` 每次交换后从已校验回执取一份快照，**同一快照不重发、变更节流到 100ms 一次**，句末完成时由 `flush` 强制上报最后一次（保证与完成报告一致）。
- **传递**：会话创建处（`v561_stream_script` 与 `v561_prepared_plan`）从 `PreparedSession::progress_callback()` 取进度回调，经 `Session::start_with_progress` / `start_bounded` 进入 `Link`；回调只在该 `PreparedSession` 播放期间存在。
- **进入事件流**：`v561_live_control` 在三个播放点（`PlayPrepared`/`PlayPreparedObs`、`Start`、`ReplyText`/`Ask`）设置 `progress_sink`，把每次进度快照发成 `Kind::Starting` + `busy=true` 的 `Event`（`samples`/`played_samples`、`output_peak_q16`/`output_rms_q16`、`epoch` 随快照更新），**沿用当前播放中的 `code`**（`PLAYING_PREPARED` / `PLAYING_PREPARED_OBS` / `PLAYING` / 回答阶段 `REPLY_TEXT` 或 `GENERATING_ANSWER`；回答播完后的续播阶段用 `PLAYING_PREPARED` 并累加回答样本作为偏移），使既有 `can_interject`/`faq_playing`/`canAsk`/`observe_answer` 等判定继续成立；播放返回后清除回调。
- **真实输出设备实测**（本机 Realtek 等默认渲染设备，合成正弦 PCM，经真实 keeper 进程）：1.0 秒（24000 采样）播放中收到 **11 次**进度回调，`played_samples` 从 1161 递增到 24000，累计 RMS 随第二半幅（0.25 满幅）下降从 22627 降到 17888，峰值 32000，最后一次与完成回执完全一致（32000 / 17888）。本次实测直接证明「播放循环周期性上报」可工作并带非零设备电平（引擎层实测，非 TTS/数字人全链路、非界面截图）。

**边界**：轮询界面每 200ms 读取 `v561_live_status`，事件节流 100ms，因此界面实际刷新约 5Hz（不是音频回调级逐帧动画）；界面代码未改动，`deviceLevel`/`deviceSamples` 原先已支持中间态（`played < samples`、合法 q16 对即显示 dBFS 与采样进度）。完整桌面 UI 播放字幕/电平联动的实机截图仍未取得（自动化走查无 TTS/模型与人工起播）。

## 2. 设计与数据口径

### 2.1 进度快照（`v561_continuous_session.rs`）

```rust
pub struct Progress {
    pub samples: u64,          // 设备会话累计已送/已收样本（receipt.received_samples）
    pub played_samples: u64,   // 设备会话累计已播样本（receipt.played_samples）
    pub output_peak_q16: Option<u32>,
    pub output_rms_q16: Option<u32>,
    pub epoch: u64,            // 当前句 generation epoch
}
pub type ProgressSink = Arc<dyn Fn(Progress) + Send + Sync>;
```

- `ProgressPump::snapshot` 先检查 `played_samples <= received_samples` 且 `received_samples <= MAX_SAMPLES`（480000），再经既有 `v561_stream_audio::receipt_level` 校验电平成对/≤65535/RMS≤峰值；非法回执直接跳过（不会发出会被事件校验拒绝的事件）。
- `due(now, receipt, epoch)`：首份快照立即发出；之后仅当任一字段（含 epoch）变化且距上次发出 ≥100ms 才发出；完整相同的快照永不重发。
- `flush(now, receipt, epoch)`：句子完成分支调用，忽略 100ms 间隔但仍去重，确保最后一个进度事件与完成 `Report` 的样本/电平一致。
- 会话空闲轮（`Request::Finish` 之外的 `Renew`）不发进度；`handle.play` 每次仍返回原有 `Report`，完成事件语义不变。

### 2.2 会话接线（`v561_stream_output.rs` / `v561_stream_script.rs` / `v561_prepared_plan.rs`）

- `PreparedSession` 新增字段 `progress: Option<ProgressSink>` 与 `pub fn set_progress` / `pub(crate) fn progress_callback`；`prepare_in` 初始化为 `None`。
- `v561_stream_script::play_script` 改用 `Session::start_with_progress(..., session.progress_callback())`；`v561_prepared_plan::play_inner` 的 `Session::start_bounded` 多传 `session.progress_callback()`。`Session::start` 仍委托 `start_with_progress(..., None)`，旧调用面不变。
- 多句脚本中 `samples`/`played_samples` 为设备会话累计值（跨句单调递增，与完成报告汇总口径一致）；续播（回复）在新会话内累计，由事件侧加回答样本偏移。

### 2.3 事件封装（`v561_live_control.rs`）

- 新增 `fn progress_sink(output, obs_port, request_sequence, code: impl Fn() -> &'static str, visual_prepared, tts_prepared, content_prepared, worker_pid, offset: Option<Arc<AtomicU64>>) -> ProgressSink`：
  - 拒绝 `played > samples`；`samples`/`played` 可加 `offset`（回答样本数）；
  - 发 `Event { version: 1, request_sequence, kind: Starting, code: code(), busy: true, samples: Some(..), played_samples: Some(..), output_peak_q16, output_rms_q16, epoch, .. }`，通过既有 `mpsc::SyncSender<Event>` 的 `try_send`（满则丢弃，不阻塞播放）。
  - `PreparedSession` 的视觉/语音/内容就绪标志与 `worker_pid` 在设置回调时快照，与开始播放事件同源。
- 三个调用点：
  1. `PlayPrepared`/`PlayPreparedObs`：`prepared_code` 由 `obs.is_some()` 决定，进度沿用该 `code`。
  2. `Start`：进度 `code` 为 `PLAYING`。
  3. `ReplyText`/`Ask`：回答播放阶段沿用 `GENERATING_ANSWER`/`REPLY_TEXT`；`answer_played` 回调写入回答样本偏移并置位标志，续播阶段改用 `PLAYING_PREPARED`（该 code 不含 `REPLY_ANSWER_PLAYED` 的「全样本已播」约束，仍保持 busy/可插问语义）。
- 事件校验（既有 `v561_live_validation::event`）对本轮进度事件形状天然成立：`Starting` 要求 `busy`；`samples`/`played_samples` 成对且 `played <= samples`；电平合法成对；`REPLY_ANSWER_PLAYED` 的严格条件不会被进度事件触发。

## 3. 改动文件

- 引擎：`apps/workbench-engine/src/v561_continuous_session.rs`（`Progress`/`ProgressSink`/`ProgressPump`、`start_with_progress`、`start_bounded` 参数、`Link.progress`、完成 flush、3 项 `progress_tests` 单测、1 项真实设备 `#[ignore]` 诊断）、`v561_live_control.rs`（`progress_sink`、三处 set/clear、2 项单测）、`v561_stream_output.rs`（`PreparedSession.progress` 与存取）、`v561_stream_script.rs`、`v561_prepared_plan.rs`。
- 测试：`tests/v561/device-level-ui.test.cjs` 新增 1 项（6 → 7 项）覆盖中间态电平/采样显示与进度链路源码断言。
- 文档：本报告、走查 §2/§4/§7、`docs/development-plan.md` 顶部、runbook §8、`.workbuddy/memory/2026-12-27.md`。
- 未改动：`schemas/v561/*.proto` 及生成物（`cargo xtask schema --check` 仍 35 capabilities / 327 messages 无漂移）、Tauri 命令/权限清单、OpenSpec 规格与任务、`tests/v561/registry.yaml`（34 ACC 仍 2 passed / 1 blocked / 31 pending）、界面 TSX/CSS（前端构建无变化）。

## 4. 验证

- **Rust 定向与全量测试**：
  - `cargo test --offline -p nai-workbench-engine --lib progress` → 5 项匹配（含 `progress_tests` 3 项、`progress_events_*` 2 项）通过。
  - `cargo test --offline -p nai-workbench-engine --lib`（带 `NAI_V561_PYTHON`）→ **147 passed / 0 failed / 10 ignored**（上一轮 142/0/9，本轮 +5 通过，+1 ignored）。
  - 真实设备诊断 `cargo test --offline -p nai-workbench-engine --lib profile_live_progress -- --ignored --nocapture`（`NAI_AUDIO_BINARY=target-windows/build/debug/nai-v561-stream-audio-output.exe`，先用最新代码重编该 keeper bin 3m13s）→ **1 passed**，输出摘要（`scope=synthetic_sine_actual_device_live_progress_not_voice_or_avatar_acceptance`, `elapsed_ms=1129`, `model_api_calls=0`, `progress_updates=11`, `final_peak_q16=32000`, `final_rms_q16=17888`）：

    | ms | samples | played | peak_q16 | rms_q16 |
    | --- | --- | --- | --- | --- |
    | 35 | 0 | 0 | null | null |
    | 143 | 24000 | 1161 | 32000 | 22627 |
    | 251 | 24000 | 3570 | 32000 | 22627 |
    | 361 | 24000 | 6210 | 32000 | 22633 |
    | 470 | 24000 | 8834 | 32000 | 22629 |
    | 578 | 24000 | 11475 | 32000 | 22141 |
    | 687 | 24000 | 14114 | 32000 | 20687 |
    | 795 | 24000 | 16769 | 32000 | 19596 |
    | 907 | 24000 | 19418 | 32000 | 18742 |
    | 1017 | 24000 | 22054 | 32000 | 18054 |
    | 1129 | 24000 | 24000 | 32000 | 17888 |

    用例断言：进度次数 ≥3 且跨越播放（首条距完成 ≥500ms、末条距首条 ≥400ms）；`samples`/`played` 单调且 `played ≤ samples`；存在播放中（0 < played < 24000）且带电平的进度；末条与 `Report` 的峰值/ RMS 一致；峰值在 30000..=32768；整段 RMS 17888 < 峰值且第一半幅早期 RMS 22627 > 最终 17888（随较安静的第二半幅播放而下降）。
  - 将实测首条/中段进度值代入 `level-model.ts`：`deviceSamples` → 「设备采样 已播 1161 / 24000」(4.8%)、`deviceLevel` → 「设备电平 峰值 -6.2 dBFS · RMS -11.3 dBFS」（中段 `played=11475` 时为 47.8% 与 RMS -9.4 dBFS），确认既有界面模型可直接消费进度事件字段。
- **前端单测**：`node --test tests/v561/device-level-ui.test.cjs` 7/7；全量 `NAI_CONTRACT_PYTHON=... node --test tests/v561/*.test.cjs` → **38 passed / 0 failed**（上一轮 37 + 本轮 1）。
- **门控**：
  - `cargo clippy --offline -p nai-workbench-engine --all-targets -- -D warnings` 通过（31.40s）。
  - 桌面串行 `cargo test --offline --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-v561-voice-workbench` → **165 passed / 0 failed / 6 ignored**（首次运行 `v561_danmaku_bridge::subscription_reconnect_revokes_stale_candidates` 偶发失败，单测与整轮复跑均通过；与本次引擎改动无关）。
  - `cargo xtask schema --check` → **35 capabilities / 327 protobuf messages 无漂移**；`cargo xtask check --secrets` → **4054 文件 0 诊断**；`node scripts/check-v561-registry.mjs` → **34 ACC 2/1/31 未改**；OpenSpec `validate --all --strict` → **205 passed / 0 failed**；`git diff --check` CLEAN。
  - 未改界面源码与前端产物，未重编桌面 exe、未重跑双宿主走查/视口脚本（沿用上一轮 `v61-pages-level2` 32/32、`v61-night-ui-both10` 36/36 读数）。
- **未验证**：真实声卡 + TTS/数字人全链路的桌面 UI 播放截图（实时 dBFS 数值在界面上的实机画面）；本轮只验证了引擎层进度事件与真实输出设备电平，不升级任何 ACC。

## 5. 遗留与下一步

- 带 TTS/数字人/授权内容的全链路实机播放中，桌面界面显示实时电平与采样进度的截图/操作员证据（仍属操作员真机项）。
- 其余剩余项不变：操作员真机证据（总规格 3.2、4.x、5.x、6.x、7.x、8.2、9.2、9.3、v60 房间证据、故事/无人值守真机场次）、运行中修订对比/生效点后端契约、实施包归档；34 ACC 仍 2/1/31。

## 6. 提交与 CI

- 提交 `622aac5 feat(v61): report live output level progress during device playback`（10 文件 +689 −14）已推送 `00d7509..622aac5`，40 位 `head_sha=622aac5efc8f074ba3c9e1c10484fc070fb285aa` 与本地一致。
- CI run `52070274964` 双平台 `completed/success`（`created_at=2026-12-27T06:41:11Z`、`updated_at=2026-12-27T07:04:44Z`）：Ubuntu `06:41:15Z→06:49:45Z`、Windows `06:41:15Z→07:04:44Z`，两 job 各 22 步 `BAD []`；step 12「Workbench engineering scope」双平台 success（Ubuntu `06:42:38Z→06:48:41Z`、Windows `06:42:53Z→06:56:50Z`）。观测窗口 `06:41:18Z→07:14:16Z`（约 33 分钟，4 分钟稀疏轮询，带 `cb=` 与 `Cache-Control: no-cache`；`06:49:48Z`、`07:06:05Z`、`07:10:11Z` 三次匿名 API 配额提示不据此判态；`07:14:13Z` 读到 `completed/success`，随后 `/jobs` 明细确认）。
