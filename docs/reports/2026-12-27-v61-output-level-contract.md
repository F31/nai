# 2026-12-27 V6.1 输出电平聚合契约：设备回执峰值/RMS 与事件上报

## 1. 范围与结论

补齐上一轮 [设备电平与设备采样回报](2026-12-27-v61-device-level.md) §5 登记的遗留：「真实设备电平（输出峰值/RMS）聚合契约仍未建立」。

本轮在**不新增命令、不改权限、不改 OpenSpec 需求**的前提下，补齐了从输出设备到界面的真实电平数据链路：

- **契约**：`schemas/v561/stream_audio.proto` 的 `Receipt` 增加 `optional uint32 output_peak_q16 = 14` 与 `optional uint32 output_rms_q16 = 15`（受回执 HMAC 覆盖）；`schemas/v561/live_session.proto` 的 `Event` 增加 `optional uint32 output_peak_q16 = 15` 与 `optional uint32 output_rms_q16 = 16`。两处改动均只新增字段，protobuf 消息数量未变（仍 327 条消息），四种语言生成物已同步（Rust/TS/C++/Python）。
- **测量点**：在 `adapters/audio-cpal/src/stream_device.rs` 的 WASAPI 回调中，对**实际写给输出设备的 PCM 帧**（成功 `write_to_device` 的 `samples`，不含欠载填充的静音）累计峰值与能量，换算为 q16 线性满刻度（65535 = 1.0）。测量是设备会话累计值：峰值取最大绝对值样本，RMS 取全部实际样本的能量均值。
- **传输**：`apps/public-output-keeper/src/v561_stream_audio_output.rs` 把累计值写入每个回执并参与 MAC；引擎侧 `authenticate_receipt` 与 `v561_continuous_session::exchange` 校验「成对出现或成对缺失、≤65535、RMS ≤ 峰值」；`Report`、脚本/预备计划/回复汇总报告与 `Event` 逐级携带并按已播样本数加权汇总。
- **界面**：`level-model.ts` 新增 `deviceLevel(view)`，只接受合法的 `outputPeakQ16`/`outputRmsQ16` 对（缺失、半对、越界、非整数、RMS > 峰值均显示「设备电平不可用」）；`live.tsx` 在舞台占位与底部状态行显示「设备电平 峰值 X dBFS · RMS Y dBFS」，有值时在状态行画一条**静态**聚合电平条（无动画），无值时仍显示「设备电平不可用」。不新增假表计、不恢复装饰波形。

**边界说明**：电平随设备回执/状态事件更新（与既有 `samples`/`played_samples` 相同节奏，在本次设备会话完成时给出该段累计峰值/RMS），不是逐帧刷新的实时表计；界面不把缺失值补零。本环境的自动化走查没有真实声卡播放，故界面仍读到「设备电平不可用」；真实声卡上数值随回执进入界面需在带音频设备的环境/真机场次取证。

## 2. 设计与字段口径

### 2.1 契约字段

| 消息 | 字段 | 类型 | 含义 |
| --- | --- | --- | --- |
| `nai.v561.streamaudio.v1.Receipt` | `output_peak_q16 = 14` | `optional uint32` | 本设备会话内实际写入设备样本的最大绝对值，q16 线性满刻度（65535 = 1.0），四舍五入 |
| 同上 | `output_rms_q16 = 15` | `optional uint32` | 同一批样本的能量均值开方，q16 线性满刻度；恒 ≤ 峰值 |
| `nai.v561.live.v1.Event` | `output_peak_q16 = 15` | `optional uint32` | 最近一次回执上报的播放聚合峰值 |
| 同上 | `output_rms_q16 = 16` | `optional uint32` | 最近一次回执上报的播放聚合 RMS |

- 两个回执字段在设备尚未写出任何真实样本时**成对缺失**；一旦写出首帧样本即出现并累计整个设备会话（所以即使最后一次交换发生在停止边沿，累计值仍保留）。MAC 覆盖新增字段，篡改会被认证拒绝。
- 事件字段同样成对出现或成对缺失；`v561_live_validation::event` 增加范围与成对校验，非法事件在写出前被拒绝。
- 事件只在既有发送点（`PLAYING_PREPARED`、`PLAYING`、`REPLY_ANSWER_PLAYED` 等带报告的事件）携带，`Event` 仍沿用 `v561_live_status` 编码的同一视图；工作台宿主与 `v561_live_status` 无需改动命令面。

### 2.2 设备侧测量（`stream_device.rs`）

```rust
struct LevelMeter { peak: u32, energy: u128, count: u64 }
```

- 仅在 `write_to_device(count, ...)` 成功之后对本次写出的 `samples` 调用 `observe`，因此欠载填充的零、未获准/未开始的回调不计入 RMS。
- `peak = min(65535, round(max_abs * 65535 / 32768))`（`-32768` 映射到 65535）；`rms = round(sqrt(energy / count) / 32768 * 65535)`，并夹到峰值以内。
- `Observation` 新增 `output_peak_q16`/`output_rms_q16` 两个 `Option<u32>`，在每个回调更新 `played_samples` 时一并发布；未写出样本前为 `None`。

### 2.3 引擎侧汇总

- `v561_stream_audio::receipt_level(&Receipt) -> Result<(Option<u32>, Option<u32>), ()>`：集中校验成对/范围/关系；`authenticate_receipt`（既覆盖 `play_external_with_clock` 的单句路径，也覆盖连续会话的交换）与 `v561_continuous_session::exchange` 均调用它。
- `v561_stream_audio::Report` 增加同名字段；`v561_continuous_session::segment` 完成报告取自认证回执的累计值。
- `v561_stream_audio::LevelAggregate`：跨句汇总时峰值取最大，RMS 以各句 `samples` 加权（缺失或非法项跳过）；`v561_prepared_plan`/`v561_stream_script`/`v561_reply_playback`（回答 + 续播两段合并）使用它。
- `v561_stream_output::play_inner` 报告写入 `output_peak_q16`/`output_rms_q16`；`v561_live_control` 的两个带报告的 `Event` 发送点（`send()` 与 `REPLY_ANSWER_PLAYED`）从报告读取并写入事件。

### 2.4 界面

- `level-model.ts`：`deviceLevel(view)` 返回 `{available, peakQ16, rmsQ16, peakPercent, text}`；`text` 为「设备电平 峰值 X dBFS · RMS Y dBFS」（0 显示 `-∞ dBFS`），非法输入返回「设备电平不可用」。
- `live.tsx`：`const level = deviceLevel(view);`；舞台占位 `.levelTag` 与底部 `.deviceLine` 的 `.levelTag` 显示 `level.text`；仅 `level.available` 时渲染 `.levelMeter`（静态条形，宽度为 `peakPercent`，无 `animation`）。
- `v561-voice.css`：追加 `.levelMeter`（64×6px 轨道与实心条，无动画）。
- 走查/视口脚本原有断言不变：无真实回执时两宿主仍读到「设备电平不可用」，且 `.meter, .waves` 计数为 0。

## 3. 改动文件

- 契约：`schemas/v561/stream_audio.proto`、`schemas/v561/live_session.proto`（源定义）及 `cargo xtask schema` 生成物（Rust `crates/nai-contracts/src/generated/nai.v561.{live,streamaudio}.v1.rs`、TS `packages/contracts-ts/src/generated/v561/{live_session,stream_audio}.ts`、C++ `native/contracts/generated/v561/{live_session,stream_audio}.pb.{h,cc}`、Python `packages/contracts-python/src/generated/v561/{live_session,stream_audio}_pb2.py`）。
- 校验与测量：`crates/nai-contracts/src/v561_live_validation.rs`、`adapters/audio-cpal/src/stream_device.rs`、`apps/public-output-keeper/src/v561_stream_audio_output.rs`。
- 引擎：`apps/workbench-engine/src/v561_stream_audio.rs`、`v561_continuous_session.rs`、`v561_stream_output.rs`、`v561_prepared_plan.rs`、`v561_stream_script.rs`、`v561_reply_playback.rs`、`v561_live_control.rs`。
- 界面：`apps/workbench-desktop/ui/night/level-model.ts`、`live.tsx`、`apps/workbench-desktop/ui/v561-voice.css`。
- 测试：`tests/v561/device-level-ui.test.cjs`（4 → 6 项）；Rust 内联测试（`stream_device.rs` 的 `level_tests`、`v561_stream_audio.rs` 的回执电平/汇总测试、`v561_live_validation.rs` 的事件电平测试）。
- 文档：本报告、走查 §2/§4/§7、`docs/development-plan.md` 顶部、runbook §8、`.workbuddy/memory/2026-12-27.md`。
- 未改动：Tauri 命令注册/权限清单、`v561_live_status` 命令面、OpenSpec 规格与任务勾选、`tests/v561/registry.yaml`（34 ACC 仍 2 passed / 1 blocked / 31 pending）。

## 4. 验证

- **契约与 Rust 测试**：
  - `cargo test --offline -p nai-audio-cpal` → **8 passed**（含新增 `level_tests` 2 项：空会话/全零静音与半幅/累计峰值加权 RMS/满幅）。
  - `cargo test --offline -p nai-contracts`（带 `NAI_V561_PYTHON`）→ 全部通过（lib **22 passed**，含新增 `device_level_fields_are_a_bounded_or_absent_pair`）。
  - `cargo test --offline -p nai-workbench-engine --lib`（带 `NAI_V561_PYTHON`）→ **142 passed / 0 failed / 9 ignored**（含回执电平 MAC 覆盖/非法对拒绝/汇总测试）。
  - `cargo test --offline -p nai-public-output-keeper` → 全部通过（0 failed）。
- **前端与单测**：`node --test tests/v561/device-level-ui.test.cjs` **6/6**；`NAI_CONTRACT_PYTHON=... node --test tests/v561/*.test.cjs` → **37 passed / 0 failed**（上一轮 35 + 本轮 2）。
- **前端构建**：`node scripts/build-v561-voice.mjs` → 69 模块，css **41.12 kB** / js **423.20 kB**（`v561-voice-Dq_Y1PTz.css`、`v561-voice-bvIIYoa-.js`，5.08s）；`node scripts/workbench-frontend.mjs` 通过（5.87s）。
- **双宿主 16 页走查**（`check-v561-pages.mjs --host both --out target-windows/tmp/v61-pages-level2`）：**32/32 clean**，browser/webview2 均 `completed`、运行期异常 0；直播页两宿主 `level.fake=0`、`level.tags=['设备电平不可用','设备电平不可用']`、`level.samples=['设备采样未回报']`、`level.track=1`（无真实播放时保持不可用）；`guard`/`ledger`/`skills`/`policy trial` 回归通过；截图 `webview2-00.png`。
- **双宿主视口**（`check-v561-viewports.mjs --host both --out target-windows/tmp/v61-night-ui-both10`）：**36/36**，两宿主 `completed`、异常 0，18 个直播页场景 `live level unavailable without fake meters` 全通过（`level.fake=0`、`level.unavailable=true`）。
- **门控**：受影响 Rust 包 `cargo clippy ... --all-targets -- -D warnings` 通过（31.58s）；桌面 `cargo clippy --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-v561-voice-workbench --tests -- -D warnings` 通过（12.34s）；桌面串行 **165 passed / 0 failed / 6 ignored**（19.86s）；`cargo xtask schema --check` → **35 capabilities / 327 protobuf messages 无漂移**；`cargo xtask check --secrets` → **4053 文件 0 诊断**；`check-v561-registry.mjs` → **34 ACC 2/1/31**（未改）；OpenSpec `validate --all --strict` → **205 passed / 0 failed**；`git diff --check` CLEAN。
- **未验证**：本环境没有真实声卡播放路径的自动化取证，未读到真实回执电平进入界面的实机截图；该数值显示与真实场次的峰值/RMS 一致仍待带设备环境的真机/混合场证据（不据此升级任何 ACC）。

## 5. 遗留与下一步

- 真实声卡播放下界面显示出非零设备峰值/RMS 的读数，以及其与外部声卡环回测量的比对，需在带音频设备的环境/操作员场次取证。
- 电平目前是设备会话累计值且只在状态事件（带报告）更新；如需逐帧实时表计，需在播放循环中周期性上报（会影响 `v561_continuous_session` 到 `v561_live_control` 的进度通道），本轮未做。
- 其余剩余项不变：操作员真机证据（总规格 3.2、4.x、5.x、6.x、7.x、8.2、9.2、9.3、v60 房间证据、故事/无人值守真机场次）、实施包归档；34 ACC 仍 2/1/31。

## 6. 提交与 CI

- 提交 `a9ef2b0 feat(v61): carry device output level through signed receipt and live status`（30 文件 +983 −94）已推送 `a207e6c..a9ef2b0`。
- CI run `52064037283` 双平台 `completed/success`：Ubuntu `05:40:10Z→05:50:55Z`、Windows `05:40:10Z→06:12:37Z`，两 job 各 22 步 `BAD []`；step 12「Workbench engineering scope」双平台 success（Ubuntu `05:41:30Z→05:49:31Z`、Windows `05:42:06Z→06:01:25Z`），`head_sha` 为 `a9ef2b022242f670aa9020e34f9912e5e3afe2d4`。观测窗口 `05:40:08Z→06:17:22Z`（4 分钟稀疏轮询，带 `cb=` 与 `Cache-Control: no-cache`；`05:40:08Z` 一次匿名 API 配额提示不据此判态；`06:16:36Z` 读到完成态，随后 jobs 明细确认）。
