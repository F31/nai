# V6.1 TTS 流式句首缓冲：试听按投递选用 2 秒设备预填

日期：2027-01-01　·　范围：`apps/workbench-engine/src/audio/stream_audio.rs`、`apps/workbench-engine/src/live/audition_control.rs`；新增 [ADR 0224](../adr/0224-tts-stream-leadin-prefill.md)
前序：[TTS 流式接通](2027-01-01-v61-tts-streaming-sse.md)（[ADR 0223](../adr/0223-tts-streaming-sse.md)）、[TTS P3 入口收口](2027-01-01-v61-tts-p3-entry-closeout.md)（[ADR 0222](../adr/0222-tts-sealed-entries.md)）

## 1. 先核现状（只读测量）

ADR 0223 之后 `DeliveryMode::Streaming` 的实时入口（`speech::tts::stream` → `direct_release`）把到达的块立刻交给 sink。遗留项「句首缓冲/前缀 trim 策略」先做只读测量：直连 `127.0.0.1:50004`（`qwen3-base-stream`，`response_format: pcm` + `stream_format: sse`、`voice: ""`、`max_tokens: 120`），14 次采样：

| 项 | 读数 |
|---|---|
| 前导静音 | 20 次采样恒为 **2 样本**（0.08 ms）→ 前缀 trim 没有可去的量 |
| 增量形状 | 首块 1 920（80 ms），随后 3 840 / 7 680 / 15 360，稳定后 23 040（960 ms） |
| 慢速工况（首次 6/14 + 3 段完整序列重放） | 实时倍率 0.83–1.74×、ttft 146–2 372 ms；立即释放干涸 67 / 805 / 1 969 ms；0.1 s 预填干涸 0 / 574 / 1 574 ms；最早连续起点需 240 / 1 200 / 2 160 ms 首段缓冲 |
| 快速工况（其余 8 次 + 复测 6 次） | 实时倍率 5.77–6.30×、ttft 32–429 ms；立即释放与 0.1 s 预填均不干涸；2 s 预填起播 397–828 ms（0.1 s 预填 82–494 ms） |

说明：慢速/快速两种工况在同一机器上按系统负载切换（同一服务、同一请求体）；重放按设备 `prefill_ready` 规则用保存的逐块到达序列计算（`buffer = received − elapsed×24 000`）。

设备链路核对：`audio/stream_audio.rs` 中 `Options::default().prefill_samples = 2400`（0.1 s），设备启动条件为 `prefill_ready`（收到 ≥ 预填，或距首个 PCM 超过预填时长，或已 seal）；未启动/启动后短读由 `validate_device_pull` 拒绝，设备回调打印 `NAI_STREAM_DEVICE_UNDERRUN reason=PCM_SUPPLY` 并失败。试听入口（`live/audition_control.rs` 非封存分支，`audition_plan_in_task(..., Options::default(), ...)`）是唯一无 `PcmGate` 的流式入口；数字人/脚本路径先用 `PcmGate::new(maximum, prefill, …)`（现场 `setup.rs` 写 48 000 = 2 s）与视频帧覆盖门控，设备侧 0.1 s 足够。

## 2. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| 设备选项（`audio/stream_audio.rs`） | 只有 `Options::default()`（capacity 96 000 / prefill 2 400） | 新增 `STREAMING_PREFILL_SAMPLES = 48_000` 与 `Options::for_delivery(DeliveryMode)`：`Sentence → 默认 2 400`，`Streaming → 48 000`（capacity 不变），注释写明实测依据 |
| 试听入口（`live/audition_control.rs`） | 非封存分支固定 `Options::default()` | 先 `config.delivery_mode()` 再 `Options::for_delivery`；解析失败退回默认，由 `speech::tts::stream` 继续报原投递错误 |
| 前缀 trim | 无 | **明确不做**：前导静音恒 2 样本 |
| `direct_release` / `PcmGate` / `run_source` | — | 未改（不新增第二层缓冲，不加字段、不改协议） |

未改：`adapters/llm-openai`（SSE 通路与能力声明）、`speech/tts.rs`、`live/stream_output.rs`、`live/continuous_session.rs`、配置 schema、桌面、命令面、权限表、前端与 34 ACC。

## 3. 证据

| 项 | 读数 |
|---|---|
| 代码改动 | 2 文件 **+71 / −8**（`stream_audio.rs` +61：常量、`for_delivery`、3 条单测；`audition_control.rs` +10/−8） |
| 引擎库 `cargo test -p nai-workbench-engine --lib --offline` | **140 passed / 2 failed / 7 ignored**（较上轮 +3 条新单测；2 项 `native_*` 仍为缺 `NAI_AVATAR_PYTHON` 的既有边界） |
| `audio::stream_audio` 过滤 | **7/0**（新增 `a_buffered_clip_keeps_the_short_default_prefill`、`an_incremental_stream_starts_on_the_two_second_prefill`、`the_default_options_are_not_changed_by_the_streaming_prefill`） |
| 引擎集成 | `narration` 7/0/7 ignored；`cosyvoice_audition` 0/0/6 ignored |
| `nai-workbench-host --lib` | 23/0 |
| 宿主全包（带 `NAI_WORKBENCH_ENGINE`/`NAI_FOUNDATION_ENGINE`/`NAI_PUBLIC_OUTPUT_KEEPER`，`-j 1 --offline`） | **40 passed / 0 failed / 36 ignored**（19 个测试二进制；重新构建 `nai-workbench-engine.exe` 后运行） |
| clippy | `-p nai-workbench-engine --all-targets -- -D warnings` 0 |
| 改动文件 rustfmt | 通过（2 文件） |
| 架构守卫 | 通过（38 命令 / 490 历史路径）；自测 **17/17** |
| 依赖边界 | `cargo xtask check-deps` 18 包通过 |
| 契约 + 平台矩阵 | `tests/contracts` **278/278**；`tests/platform` **23/23** |
| 34 ACC | `check-acceptance-registry` **3 passed / 1 blocked / 30 pending**（未改） |
| OpenSpec | **207 passed / 0 failed** |
| 凭据扫描 | `cargo xtask check --secrets` 3,982 文件 0 诊断 |
| 前端门控 | `node scripts/frontend-gate.mjs` 通过 |
| 桌面工程可编译 | `cargo check --manifest-path apps/workbench-desktop/Cargo.toml --offline` 通过 |
| `git diff --check` | 干净 |

在线测量读数（只读；逐块重放按设备 `prefill_ready` 规则）：

| 序列（228 480 样本 = 9.52 s） | 实时倍率 | ttft | 立即释放干涸 | 0.1 s 预填 | 1.2 s 预填 | 2 s 预填 |
|---|---|---|---|---|---|---|
| 慢速 A | 1.60× | 2 372 ms | 67 ms | 0 | 0 | 0 |
| 慢速 B | 0.92× | 146 ms | 805 ms | 574 ms | 0 | 0 |
| 慢速 C | 0.83× | 231 ms | 1 969 ms | 1 574 ms | 227 ms | 0（起播 2.16 s 缓冲） |
| 快速（14 次） | 5.77–6.30× | 32–429 ms | 0 | 0 | 0 | 0 |

首段缓冲需求：慢速 A/B/C 最早连续起点分别需 240 / 1 200 / 2 160 ms；2 s 预填因 960 ms 块粒度落在 2.16 s，覆盖 3/3 段。快速工况 14 次下 2 s 预填起播 397–828 ms，0.1 s 预填 82–494 ms（+310–340 ms），仍远早于整段合成。

**未运行（不宣称通过）**：真实声卡上的试听连续听感（本机无音频设备）；`cargo xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）；验收 Python 套件；`p3-*` 真机；数字人端到端；CI；桌面工程自身单测。

## 4. 结论与未做

- 前缀 trim 无依据：前导静音恒 2 样本；不新增释放层缓冲，改为把试听的设备启动预填按投递解析结果选为 2 s（与现场数字人路径的 `prefill_samples: 48000` 同量），句级/封存保持 2 400 不变。
- 慢速工况下试听流式不再以 `PCM_SUPPLY` 失败；快速工况首声增加约 0.32 s，仍远早于整段合成。
- 残余：句段长于约 10 s 且持续 0.83× 实时（赤字 D×(1/r−1) 超过约 2.16 s 首段缓冲），2 s 预填仍可能尾段耗尽；分层水位或自适应预填未做。
- 未做：在线分位统计脚本；`streaming` 投递下预准备是否开放；`p3-*` 真机与 30 项 ACC 真实场次。
