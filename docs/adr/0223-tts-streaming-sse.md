# ADR 0223：TTS 流式接通——按配置声明的 SSE 增量通路、回执校验与样本预算

- 日期：2027-01-01
- 状态：已采纳
- 关系：兑现 [ADR 0216](0216-tts-delivery-mode-and-streaming-capability.md) 与 [ADR 0222](0222-tts-sealed-entries.md) 遗留的「真实流式 provider」；`audiocpp::STREAMING` 常量退役，能力改为每配置显式声明

## 背景

ADR 0216/0222 落好了投递策略与封存入口，但两个适配器都声明 `STREAMING = false`，真实流式通路没有代码。本轮先只读核清本机服务：

- WSL 的 `/opt/audiocpp/start-qwen3.sh` 在 `127.0.0.1:50004` 起 `qwen3-base-stream`，`/v1/models` 返回 `mode: "streaming"`；`127.0.0.1:8080` 起 `cosyvoice3`，`mode: "offline"`。
- audio.cpp 的 `/v1/audio/speech` 只有模型的 `mode == "streaming"` 才接受流式请求。对 `cosyvoice3` 发流式请求实测 HTTP 500：`speech streaming requires a model configured with mode=streaming`。
- 契约：请求体加 `response_format: "pcm"` 与 `stream_format: "sse"`（仍需 `language: "chinese"` 透传与 `max_tokens` 设界）；响应 `text/event-stream`，事件 `speech.audio.delta`（`audio` 为 base64 PCM16，24 kHz 单声道，首帧 1 个 codec frame = 80 ms = 1 920 样本，随后 2/4/8/12 帧递增）、`speech.audio.done`（带 `timing.ttft_ms`）、终止行 `data: [DONE]`。
- 阶段 0 基线：流式首块 0.028–0.052 s 对比整段约 0.68 s；但模型约 3/12 次才自然生成 EOS，其余会一直生成到上限——客户端若不带 `max_tokens` 或中途断开，会让服务端 CPU 长时间繁忙。

由此有两个设计约束：能力不能再用类型级常量（同一 `audiocpp` 类型同时挂 streaming 与 offline 两个模型）；增量通路必须自己带界，不能依赖模型自发结束。

## 决策

1. **能力按配置声明**（`adapters/llm-openai/src/audiocpp.rs`）：删除 `pub const STREAMING: bool`，`AudiocppVoice` 增 `#[serde(default, skip_serializing_if = "is_false")] pub streaming: bool`；旧配置不写该字段即 `false` 且序列化时不产生新字段。`supports_streaming(voice)` 读该字段；`AudiocppVoice::check` 在声明后经 `GET {endpoint}/models` 找到 `id == model` 的条目，`mode != "streaming"` 返回 `CapabilityUnavailable`。`qwen::STREAMING = false` 保留（在线 Qwen 不支持 SSE）。
2. **两条传输并列**（`cosyvoice.rs` / `audiocpp.rs`）：原 `audiocpp::stream_observed` 更名 `sentence_observed`（整段 WAV、`trim_silence`、2 400 样本块释放，行为不变）；新增 `streaming_observed`（SSE 增量、不 trim、不缓冲）。`cosyvoice::stream_observed` 按 `delivery_mode()` 分派：`Sentence → sentence_observed`，`Streaming → audiocpp::streaming_observed`（Qwen 无流式，`InvalidArgument`）；`sealed_observed` 恒走句级（延续 ADR 0222，显式 streaming 在网络前 `InvalidArgument`）。
3. **有界行式 SSE 解码**（新增 `adapters/llm-openai/src/sse.rs`）：`Decoder::{push,next_data}` 只取 `data:` 负载，跨 chunk 缓冲未完成行，容忍注释与 `event:`/`id:`/空行；未终止行超 `MAX_LINE_BYTES = 2 MiB` 或坏 UTF-8 报 `ProtocolError`。
4. **SSE 传输**（`tts::run_stream`，`qwen::stream_protocol` 转调，`allow_loopback = true`）：请求体 `{"model","voice","input","language","response_format":"pcm","stream_format":"sse","max_tokens"}`；不重试、禁重定向、`no_proxy`；`tokio::select!` 三路（网络、20 ms 轮询 `cancel.check()`、`network_ms` 上限）；响应 `content-type` 必须以 `text/event-stream` 开头；每收到一个 transport chunk 先 `cancel.check()?` 再解码。非 2xx 经 `failure::response` 丢弃体后返回 `OutcomeUnknown`。
5. **回执与顺序校验**（`stream_event` + `StreamState`，均报 `ProtocolError`）：`[DONE]` 必须先有 `speech.audio.done`；`speech.audio.done` 前至少一个 delta；`done` 后禁再 delta；`"type":"error"` 即协议错误；未知类型事件忽略并继续；EOF 未见回执即失败；delta 的 `audio` 需为字符串、长度不超 `MAX_AUDIO_BYTES`、base64 解码成功且字节数为偶数；`StreamState::complete` 要求 `done && samples > 0`。
6. **`max_tokens` 界**：`stream_frames(max_samples) = ceil(max_samples / 1920) + 25`，clamp 到 `[1, STREAM_TOKEN_CEILING = 2048]`，保证请求帧数覆盖预算并留 25 帧余量（2 s），同时不超过服务端上限。
7. **预算执行在 `streaming_observed`**：`accept` 回调内校验偶数长度并累计样本数，超 `max_samples` 置 `over_budget` 并向调用方返回 `ResourceExhausted`；随后记 `TTS_SAMPLE_LIMIT` issue；`delivered != samples` 报 `ProtocolError`。不静默截断为「成功」。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| 直接用全局常量 `audiocpp::STREAMING = true` | 同一类型同时服务 streaming 与 offline 两种模型，全局置真会让 `auto` 对 `cosyvoice3` 发流式请求并被服务端 500 拒绝 |
| 启动时查 `/v1/models` 自动决定能力 | 隐式改变投递行为，配置不可解释、不可审；改为显式声明 + `check()` 核对，能力来自操作员配置 |
| 用 `stream: true` 参数或别的字段开流 | audio.cpp 的实际契约是 `response_format: "pcm"` + `stream_format: "sse"`（实测），不按想象的字段实现 |
| 流式也 `trim_silence` 或缓冲到整句再释 | 丢掉首包收益；句长判定与地板重试已是调用方 `direct_release` 的职责（ADR 0216），不重复实现 |
| 不带 `max_tokens`，让服务端自然结束 | 模型不可靠生成 EOS（约 3/12），会一直生成到服务上限；预算超限改为显式 `ResourceExhausted` 而不是静默接受长音频 |
| 用 `tiny_http` 做分块测试替身 | 其 `SequentialWriter`/`BufWriter` 直到响应结束才 flush，无法构造「首个 delta 先到」的时序；分块语义用裸 `TcpListener` 分两次写并等客户端 ack 证明 |

## 后果

- 声明 `streaming: true` 且 `check()` 通过 `mode == "streaming"` 的 audiocpp 配置：实时入口 `auto` 解析为 `Streaming`，走 `direct_release` 的 SSE 增量；封存入口（试听封存、预准备资产、预热、预准备身份）保持句级（ADR 0222）。未声明或离线模型上强制 streaming 在入口 `InvalidArgument`（不伪装流式）。
- 旧配置不含 `streaming` 字段，默认 `false` 且不回写，行为逐字不变。
- 在线实测（`127.0.0.1:50004`，`qwen3-base-stream`）：增量到达 7–11 段 / 76 800–172 800 样本，首包 99–1 322 ms 对比整段 1 349–4 843 ms；模型不生成 EOS 的轮次在累计 466 560 样本后被预算截断为 `ResourceExhausted`（`TTS_SAMPLE_LIMIT`），不产出半截「成功」音频。`check()` 在线接受 streaming 模型、对 offline 声明报 `CapabilityUnavailable`。
- 新增依赖 `base64 0.22.1`（工作区已有、离线可达）；`Cargo.lock` 与 `apps/workbench-desktop/Cargo.lock` 同步；`AudiocppVoice` 字面量在引擎侧 6 处补 `streaming: false`。
- 不改配置 schema 字段名（仅新增可选键）、命令面、权限表、proto、前端契约与 34 ACC。
- **未做**：句首缓冲/前缀 trim 策略；`streaming` 投递下预准备是否开放（当前仍拒）；真实服务的首包/整段分位统计；`p3-*` 真机与数字人端到端。
