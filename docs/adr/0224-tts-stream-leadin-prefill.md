# ADR 0224：TTS 流式句首缓冲——试听按投递选用 2 秒设备预填，不新增前缀 trim

- 日期：2027-01-01
- 状态：已采纳
- 关系：补完 [ADR 0223](0223-tts-streaming-sse.md) 遗留的「句首缓冲/前缀 trim 策略」；`direct_release` 的释放语义与 ADR 0216/0222 不变

## 背景

ADR 0223 接通 SSE 增量通路后，`DeliveryMode::Streaming` 的实时入口（`speech::tts::stream` → `direct_release`）把每个到达的 PCM 块立刻交给 sink。上轮遗留的问题是「句首缓冲/前缀 trim 策略」。本轮先只读测量 `qwen3-base-stream`（`127.0.0.1:50004`，`response_format: pcm` + `stream_format: sse`，`voice: ""`，`max_tokens: 120`，14 次采样）：

| 指标 | 读数 |
|---|---|
| 前导静音（首块起连续零样本） | **恒 2 样本（0.08 ms）**（20 次采样） |
| 增量形状 | 首块 1 920（80 ms），其后 3 840 / 7 680 / 15 360，稳定后每块 23 040（960 ms） |
| 慢速工况（首次采样 6/14 次 + 3 段完整序列重放） | 实时倍率 0.83–1.74×，ttft 146–2 372 ms；逐块重放（`prefill_ready` 规则）：立即释放干涸 67 / 805 / 1 969 ms，0.1 s 预填干涸 0 / 574 / 1 574 ms，最早连续起点需 240 / 1 200 / 2 160 ms 首段缓冲 |
| 快速工况（其余 8 次 + 复测 6 次） | 实时倍率 5.77–6.30×，ttft 32–429 ms；立即释放与 0.1 s 预填均不干涸；2 s 预填把起播从 82–494 ms 推到 397–828 ms（+约 0.33 s） |

再看设备侧：试听（`live/audition_control.rs` 非封存分支 → `audio::stream_audio::audition_plan_in_task`）是唯一没有 `PcmGate` 的流式入口，设备环的启动预填取 `Options::default().prefill_samples = 2400`（0.1 s），且有界等待也就是 0.1 s。断供时 `validate_device_pull` 失败，设备回调返回 `NAI_STREAM_DEVICE_UNDERRUN reason=PCM_SUPPLY`，试听**直接失败**（不是补静音续播）。数字人/脚本实时路径由 `PcmGate::new(maximum, prefill, …)` 按现场配置预填（`setup.rs` 写 `prefill_samples: 48000` = 2 s）并叠加视频帧覆盖，设备侧 0.1 s 足够。

所以：前缀静音没有可 trim 的量；真正的缺口是试听流式入口的设备启动预填比首块节奏所需的最高 2.16 s 小一个数量级。3 段完整慢速序列逐块重放显示：2 s 预填（受 960 ms 块粒度落到 2.16 s）覆盖 3/3 段不干涸，0.1 s 预填 3/3 干涸。

## 决策

1. **投递感知的预填**（`apps/workbench-engine/src/audio/stream_audio.rs`）：新增 `STREAMING_PREFILL_SAMPLES = 48_000`（24 kHz 下 2 s，与 `setup.rs` 现场值同量）与 `Options::for_delivery(DeliveryMode)`：`Sentence → Options::default()`（2 400，行为不变），`Streaming → prefill 48 000`、`capacity_samples` 仍 96 000。
2. **试听入口按解析结果取预填**（`live/audition_control.rs` 非封存分支）：`config.delivery_mode().map(Options::for_delivery).unwrap_or_default()` 传给 `audition_plan_in_task`；解析失败时保留默认，让 `speech::tts::stream` 继续报原有投递错误（错误语义不变）。
3. **不新增前缀 trim**：前导静音恒 2 样本，去掉首块只会破坏 80 ms 对齐且无可节省延迟。
4. **不在 `direct_release` 加释放层缓冲**：设备预填（`prefill_ready` / `authorized_prefill_ready`，上界等待 = 预填时长）就是同一机制；释放层再等会推迟 `PcmGate` 的帧覆盖（`frame()` 依赖已收 PCM），把音画口径绑到 TTS 传输上。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| 在 `speech::tts::direct_release` 里加「攒够 N 样本再放」 | 与设备预填重复；live 数字人路径已有 `PcmGate` 按视频帧门控，释放层再等会推迟帧覆盖，改变音画时序口径 |
| 把 `Options::default()` 整体调成 2 s | 句级/封存（整段已就绪）的试听会被无谓推迟：首 PCM 一到就该起播 |
| 前缀 trim（丢弃首个静音块） | 实测前导静音 2 样本（0.08 ms），没有可去的量 |
| 调大设备环 `capacity_samples` | 上限 96 000（4 s）由 `run_source` 准入，2 s 预填已在容量内；容量变化不在本轮问题范围 |
| 试听入口在 streaming 投递下退回句级 | 违背 ADR 0216「显式 streaming 不静默降级」；有低成本的正确做法（2 s 预填） |
| 把预填做成配置项 | 现场已有 `prefill_samples`；试听是内部子进程，没有配置面需求，单常量加实测注释足够 |

## 后果

- 流式试听在「攒到 2 s 音频」或「首个 PCM 后 2 s」先到者启动（`prefill_ready` 的既有上界）；慢速工况 3/3 段逐块重放不再干涸（含需 2.16 s 首段缓冲的 0.83× 段）。快速工况首声由 82–494 ms 延后到 397–828 ms（约 +310–340 ms），仍远早于整段合成（9.5 s 音频整段需 1.6–10.8 s 视工况）。
- 句级与封存路径 `Options::default()` 未改（2 400），行为逐字不变；`direct_release`、`PcmGate`、`run_source` 准入与协议字段不动。
- 残余：句段长于约 10 s 且持续 0.83× 实时时，2 s 预填仍可能在尾段耗尽（赤字 D×(1/r−1) 超过约 2.16 s 首段缓冲）；本机无音频设备，未做真实声卡连续听感与 `p3-*` 真机证据。
- **未做**：动态水位/自适应预填；前缀 trim；流式投递下预准备是否开放；在线分位统计脚本。
