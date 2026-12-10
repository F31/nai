# WSL audio.cpp Qwen3-TTS 流式输出实测（2026-12-08）

## 结论

在 WSL2 + audio.cpp v0.9.7（CUDA）中安装 `qwen3_tts_0_6b_base_q8_0` 并启动独立服务后，
**模型级真流式可用**：SSE `speech.audio.delta` 逐块返回 PCM，热态首块 **26–46 ms**，
且同文本 + 固定 seed 的输出字节数/时长/RMS **完全一致**（确定性）。

这补上了上一轮 `cosyvoice3` 只能 offline 整句返回的缺口：Qwen3-TTS Base 既支持参考音克隆，
又支持真正的增量音频事件。它是实验轨结论，**未替换生产 50000 服务、未改任何 ACC/V5.6.1/V6.0 基线**。

## 安装与构建

| 项 | 值 |
|---|---|
| 引擎版本 | audio.cpp v0.9.7（源码树 6509 文件 / 247 MB，已校验） |
| 模型包 | `qwen3_tts_0_6b_base_q8_0`（Base = 参考音克隆变体） |
| 模型文件 | 1,991,217,728 B，sha256 与 HuggingFace 官方清单一致 |
| 本地路径 | `/root/audio-cpp-models/Qwen3-TTS-12Hz-0.6B-Base-GGUF/qwen3-tts-12hz-0.6b-base-q8_0.gguf` |
| 构建 | CUDA / native arch / `cosyvoice3` + `qwen3_tts` 两族，`BUILD_RC=0` |
| 二进制 | `/root/audio-cpp-v097/build/linux-cuda-release/bin/audiocpp_server` |

选 0.6B Base Q8 的理由：覆盖现有「参考音克隆」路径，体积最小（约 2 GB），
且官方文档 `docs/models/qwen3_tts.md` 对 Base/CustomVoice/VoiceDesign 三变体均标注
`Modes: offline, streaming`。1.7B / CustomVoice 未测。

## 服务与协议

- 独立端口 `50004`，`/health` = `ok / cuda / models=1`。
- `/v1/models` 注册条目 `qwen3-base-stream` = `family=qwen3_tts, task=tts, mode=streaming, loaded=true`。
- 请求：`POST /v1/audio/speech`，`stream_format: "sse"`，`Accept: text/event-stream`；
  Base 变体必须带 `voice_ref`（参考音）+ `reference_text`。
- 事件：`speech.audio.delta`（`audio` 字段为 base64 PCM，24 kHz / 16 bit / 单声道），
  结束为 `speech.audio.done`。
- 增长策略默认 `grow`：每事件帧数 1 → 2 → 4 → 8 → …（上限 `stream_frames_per_event`，默认 12），
  一帧 = 80 ms @ 24 kHz。文档说明最终音频恰为各块拼接。

## 实测数据

同机、同参考音、固定 `seed=42`，3 文本 × 3 次（grow 策略）：

| 文本 | 首块（热态） | 总耗时 | delta 数 | PCM | 时长 | RMS |
|---|---:|---:|---:|---:|---:|---:|
| 你好，这是数字人直播。 | 29.9–38.2 ms | 369–376 ms | 5 | 80640 B | 1.68 s | 1216.3 |
| 今天天气很好，适合出门散步。 | 31.4–46.0 ms | 1220–1253 ms | 10 | 330240 B | 6.88 s | 1347.1 |
| 人工智能正在改变我们的生活方式。 | 30.2–35.5 ms | 2667–2717 ms | 19 | 748800 B | 15.6 s | 1050.9 |

- **首块与文本长度无关**（30–46 ms）：首块只依赖说话人 embedding + 第一个 codec 帧；
  换不同文本首块仍快，排除了「同文本缓存命中」假象。
- 首次冷启动首块 684 ms（首个请求需建立说话人编码/图），之后进入热态。
- **确定性**：同一文本同一 seed，三次的 delta 数、PCM 字节数、时长、RMS 完全相同。
  这对 `nai` 的 completion receipt / samples / hash 契约很有价值，且与 CosyVoice3 的抖动形成对比。

fixed 单帧策略（`stream_chunk_policy=fixed, stream_frames_per_event=1`）：
短句首块 26.5–45.4 ms、21 个 delta、总 561–574 ms；中句首块 25.8–32.3 ms、86 个 delta、
总 2292–2385 ms。**首块并未进一步降低，事件数与总开销反而显著上升**，
默认 grow 策略更合适。

## 客观音频检查

对保存的 13 个 WAV 按 0.25 s 分帧检查静音占比（RMS<120）与近重复帧对（相隔≥1 s、余弦>0.9）：

| 文本 | 静音帧 | 静音占比 | 近重复帧对 |
|---|---:|---:|---:|
| 短句 1.68 s | 1/6 | 16.7% | 0 |
| 中句 6.88 s | 2/27 | 7.4% | 0 |
| 长句 15.6 s | 22/62 | 35.5% | 0 |

- 近重复帧对为 0，排除上一轮 CosyVoice3 长输出「循环朗读」类问题。
- 长句静音占比 35.5% 偏高，但属真实停顿而非静音填充（RMS 均值 755，非静音段有语音）；
  **不能替代真人听感**，长句自然度仍需人工确认。

## 资源占用

- Qwen3 常驻服务 RSS ≈ 1.88 GiB（1,970,576 KB）。
- GPU 显存 ≈ 1.77 GiB（`nvidia-smi` 总用量 1770 MiB / 24463 MiB，利用率 0%）。
- 对比上一轮：audio.cpp CosyVoice3 Q8 常驻 RSS ≈1.51 GiB、显存增量 ≈2.1 GiB；
  当前 WSL 容器（CosyVoice3）RSS ≈4.36 GiB、显存 ≈3.95 GiB。

## 对 nai 链路的意义与限制

- 若走 audio.cpp 路线，**Qwen3-TTS Base 可同时满足「参考音克隆 + 真流式」**，
  不像 CosyVoice3 那样被 offline 整句返回限制；现有「地板 + 5 次重试 + 越过地板即交付」
  契约可继续用于下游消费，只是音频来源从「整句 WAV 切块」变为真实增量 delta。
- 仍需验证：真人听感与音色一致性、同一段参考音在两引擎间的说话人相似度、
  取消/GPU 停止、并发限额、completion receipt 契约对接、长稳与句间 gap。
- 真流式是否「必须」的判据不变（见 `2026-12-08` 工作记忆）：先看非脚本实时问答 3 s P95
  时间线是否卡在 TTS 首段；Qwen3 首块 30 ms 已远优于目标，瓶颈大概率不在 TTS 首段。

## 收尾状态

- 生产 50000 容器全程 `ok / idle`，未受影响；实验服务（50004）在本轮收尾时停止。
- 本轮只新增本报告与 `target-windows/` 下的实验脚本/音频（均未提交）；
  仓库 tracked 源码、34 ACC、V5.6.1/V6.0 基线均未改动。
- 复现脚本：`target-windows/qwen3-model-fetch.py`、`qwen3-build.sh`、`qwen3-server.sh`、
  `qwen3-stream-matrix.py`；音频样本：`target-windows/qwen3-audio/`。
