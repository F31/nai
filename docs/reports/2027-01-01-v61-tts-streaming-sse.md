# V6.1 TTS 流式接通：按配置声明的 SSE 增量通路与样本预算

日期：2027-01-01　·　范围：`adapters/llm-openai/src/{sse,tts,qwen,audiocpp,cosyvoice,lib}.rs`、`adapters/llm-openai/tests/audiocpp_stream.rs`、`apps/workbench-engine/src/speech/{tts,prepared_asset,script_source,voice_preparation}.rs`、`apps/workbench-engine/tests/{cosyvoice_audition,narration}.rs`、两份 `Cargo.lock`；新增 [ADR 0223](../adr/0223-tts-streaming-sse.md)
前序：[TTS P3 入口收口](2027-01-01-v61-tts-p3-entry-closeout.md)（[ADR 0222](../adr/0222-tts-sealed-entries.md)）、[TTS 投递策略 P0+P1](2026-12-31-v61-tts-delivery-mode.md)（[ADR 0216](../adr/0216-tts-delivery-mode-and-streaming-capability.md)）

## 1. 先核现状（只读）

本机 WSL 的 audio.cpp 上实有两个模型：

| 端口 | 模型 | `/v1/models` 的 `mode` | 说明 |
|---|---|---|---|
| `127.0.0.1:50004` | `qwen3-base-stream` | `streaming` | `/opt/audiocpp/start-qwen3.sh` 启动，`/v1/audio/voices` 为空数组 |
| `127.0.0.1:8080` | `cosyvoice3` | `offline` | 流式请求被服务端拒绝 |

对 `8080` 发流式请求（`response_format: "pcm"` + `stream_format: "sse"`）实测 HTTP **500**：`speech streaming requires a model configured with mode=streaming`；对 `50004` 同样的体正常流式返回，事件为 `speech.audio.delta`（base64 PCM16 24 kHz 单声道，首帧 1 个 codec frame = 80 ms = 1 920 样本，随后 2/4/8/12 帧递增）、`speech.audio.done`（带 `timing.ttft_ms`）、`data: [DONE]`。阶段 0 基线同时给出两条硬事实：首块 0.028–0.052 s 对比整段约 0.68 s；模型约 3/12 次才自然生成 EOS，其余生成到上限，客户端中途断开会令服务 CPU 长时间繁忙。

因此不能沿用类型级 `STREAMING: bool` 常量：同一 `Audiocpp` provider 同时服务 streaming 与 offline 两个模型，全局置真会让 `auto` 对 `cosyvoice3` 发流式请求并得到 500。

## 2. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| 能力声明 `AudiocppVoice`（`audiocpp.rs`） | 模块常量 `STREAMING = false` | 删常量；增 `streaming: bool`（`serde(default, skip_serializing_if = "is_false")`，旧配置默认 `false` 且不回写）；`supports_streaming(voice)`；`check()` 在声明后经 `GET /models` 核对 `id == model` 且 `mode == "streaming"`，否则 `CapabilityUnavailable` |
| 句级传输 `audiocpp::sentence_observed` | 原名 `stream_observed` | 仅更名与抽取 `voice_of`/`validate`，整段 WAV、`trim_silence`、2 400 样本分块释放不变 |
| 流式传输 `audiocpp::streaming_observed` | 无 | 新增：要求已声明 streaming（否则 `InvalidArgument`）；`max_tokens = stream_frames(max_samples)`；`accept` 内校验偶数长度并累计样本，超 `max_samples` 置 `over_budget` 返回 `ResourceExhausted` 并记 `TTS_SAMPLE_LIMIT`；`delivered != samples → ProtocolError` |
| SSE 解码 `sse::Decoder` | 无（新增 `sse.rs`，121 行） | 有界行式（`MAX_LINE_BYTES = 2 MiB`），只取 `data:` 负载，跨 chunk 缓冲，容忍注释/`event:`/`id:`/空行；坏 UTF-8/超长行 → `ProtocolError` |
| SSE 传输 `tts::run_stream` | 无 | 请求体加 `response_format: "pcm"`、`stream_format: "sse"`、`max_tokens`；不重试、禁重定向、`no_proxy`；三路 select（网络 / 20 ms `cancel.check()` / `network_ms`）；`content-type` 必须 `text/event-stream`；每 chunk 先 `cancel.check()?` 再解析；非 2xx → `OutcomeUnknown`（经 `failure::response` 丢弃体） |
| 回执与顺序 `stream_event`/`StreamState` | 无 | `[DONE]` 需先有 `done`；`done` 前至少一个 delta；`done` 后禁 delta；`error` 事件、EOF 无回执、空流、base64 失败、奇数长度、超 `MAX_SAMPLES` 均失败关闭 |
| 适配器入口 `cosyvoice::stream_observed` | 恒 `sentence_observed` | 按 `delivery_mode()` 分派：`Sentence → sentence_observed`，`Streaming → Audiocpp::streaming_observed`（Qwen 无流式，`InvalidArgument`）；`sealed_observed` 仍恒句级 |
| 引擎侧 `speech::tts::sentence_release` | 直接引用 `config` | 改为注入 `synth` 闭包与 `issue` 回调，供 `sentence_release`/`sealed_observed` 复用；`stream` 的句级分支与封存路径行为不变 |
| 依赖 | — | `adapters/llm-openai/Cargo.toml` 加 `base64 = "=0.22.1"`（工作区已有 0.22.1，离线可达）；两份 `Cargo.lock` 同步 |

未改：配置 schema 字段名与校验范围（只新增可选键）、命令面、权限表、proto、前端契约、桌面设置界面、`qwen::STREAMING = false`、`narrator`/`script_source`/`gpu_producer` 入口、操作员配置与旧根 `nai.db`。

## 3. 证据

| 项 | 读数 |
|---|---|
| 代码改动 | 16 文件 **+1 278 / −104**（含新 `sse.rs` 121 行；主要：`tts.rs` +248/−49、`audiocpp_stream.rs` +526/−17、`audiocpp.rs` +173/−19、`cosyvoice.rs` +96/−6、`speech/tts.rs` +65/−11、`qwen.rs` +30、两份 `Cargo.lock` +10/−2、引擎侧字面量补 `streaming: false` 共 6 处 +7） |
| `cargo test -p nai-llm-openai --offline` | lib **40/0**；`audiocpp_stream` **13/0 / 2 ignored**；`owner_cancellation` 2/0；`tts` 10/0 |
| 引擎库 `cargo test -p nai-workbench-engine --lib --offline` | **137 passed / 2 failed / 7 ignored**（较上轮 +2；2 项 `avatar::raw::tests::native_*` 为缺 `NAI_AVATAR_PYTHON` 的既有环境边界）；`speech::` 过滤 **41/0** |
| 引擎集成（逐 `--test`） | `narration` 7/0/7 ignored、`cosyvoice_audition` 0/0/6 ignored、`foundation` 25/0/10、`media_pipe` 1/0/1、`saved_llm` 0/0/2、`tts_preparation_native` 0/0/1、`bootstrap` 6/0 |
| `nai-runtime-core --lib` | 81/0（未改） |
| `nai-workbench-host --lib` | 23/0 |
| 宿主全包（带 `NAI_WORKBENCH_ENGINE`/`NAI_FOUNDATION_ENGINE`/`NAI_PUBLIC_OUTPUT_KEEPER`，`-j 1 --offline`） | **40 passed / 0 failed / 36 ignored**（19 个测试二进制） |
| clippy | `-p nai-llm-openai -p nai-workbench-engine --all-targets -- -D warnings` 0 |
| 改动文件 rustfmt | `rustfmt --edition 2024 --check` 全过（含新 `sse.rs`） |
| 架构守卫 | `check-workbench-architecture` 通过（38 命令 / 490 历史路径）；自测 17/17 |
| 依赖边界 | `cargo xtask check-deps` 18 包通过 |
| 契约 + 平台矩阵 | `tests/contracts` **278/278**；`tests/platform` **23/23** |
| 文档链接 | `tests/contracts/doc-links.test.mjs` **22/22**（含本轮新增 ADR/报告） |
| 34 ACC | `check-acceptance-registry` **3 passed / 1 blocked / 30 pending**（未改） |
| OpenSpec | **207 passed / 0 failed**（`--all --strict --no-interactive`） |
| 凭据扫描 | `cargo xtask check --secrets` 3,982 文件 0 诊断（含本轮新增 ADR/报告） |
| 前端门控 | `node scripts/frontend-gate.mjs` 通过 |
| 桌面工程可编译 | `cargo check --manifest-path apps/workbench-desktop/Cargo.toml --offline` 通过 |
| `git diff --check` | 干净 |

**阶段 1/2 的 fake-server 契约测试**（`adapters/llm-openai/tests/audiocpp_stream.rs`，`tokio` 外的裸 `TcpListener` 分片写）：
- `a_declared_streaming_entry_delivers_each_delta_before_the_receipt`：先写头 + 第一个 delta，等客户端 ack 后再写第二个 delta + 回执 + `[DONE]`；断言请求体含 `response_format: pcm`、`stream_format: sse`、`max_tokens: 275`、无 `Authorization`；`summary.samples == 3840` 且两段落入正确偏移。
- `a_forced_streaming_request_on_an_undeclared_entry_is_refused_before_the_provider`；`an_offline_server_rejection_returns_no_audio`（HTTP **500**，与真机一致）；`malformed_or_truncated_streams_fail_closed`（10 例表）；`a_non_event_stream_response_is_a_protocol_fault`；`exceeding_the_configured_sample_budget_reports_the_fixed_issue_code`（3×1920 帧、预算 1920 → `ResourceExhausted` + `TTS_SAMPLE_LIMIT` + 只接受 2 帧）；`a_sealed_entry_keeps_the_complete_clip_transport_when_streaming_is_declared`（请求 `wav`、无 `stream_format`/`max_tokens`）；`check_verifies_the_declared_streaming_model_mode`（`/health` → `/v1/audio/voices` → `/v1/models`，`offline` → `CapabilityUnavailable`）。
- 单测：`stream_frames_cover_the_budget_with_a_margin_below_the_server_ceiling`（144 000→100、480 000→275、1→26、`u64::MAX`→2048）；`streaming_declaration_is_optional_and_only_serialized_when_true`。
- 引擎侧：`a_forced_streaming_preference_is_refused_without_a_capable_provider`；`a_sealed_entry_refuses_forced_streaming_even_when_the_provider_can_stream`；适配器侧 `a_declared_streaming_entry_resolves_auto_to_streaming_but_stays_sealed`、`a_sealed_entry_never_uses_the_incremental_transport`。

**阶段 3 在线实测**（`127.0.0.1:50004`，`qwen3-base-stream`，`--ignored --nocapture`）：
- `live_check_accepts_the_streaming_model_and_rejects_an_offline_declaration`：1 passed（streaming 模型 `check` = Ok；`cosyvoice3` 不声明 streaming = Ok；`cosyvoice3` 声明 streaming → `CapabilityUnavailable`）。
- `live_streaming_entry_yields_pcm_before_completion` 多次运行读数：
  - 完整结束：`parts=10 samples=145920 first_pcm_ms=1322 complete_ms=4584`；`parts=11 samples=172800 first_pcm_ms=220 complete_ms=4843`；`parts=8 samples=117120 first_pcm_ms=216 complete_ms=2652`；`parts=9 samples=130560 first_pcm_ms=351 complete_ms=2868`；`parts=7 samples=76800 first_pcm_ms=99 complete_ms=1349`；`parts=7 samples=76800 first_pcm_ms=118 complete_ms=1588`；`parts=7 samples=78720 first_pcm_ms=104 complete_ms=1624`。
  - 预算截断（模型不生成 EOS）：4 次 `Err(ResourceExhausted)`，已接受部分 `parts=23 samples=466560 audio_ms=19440 first_delta_at_ms=1110/222/216/607 wall_ms=17028/21161/21895/23634`（配置 `max_samples = 480000`，下一帧迫使累计越界）。
  - 说明：首包毫秒数随服务冷热波动（99–1 322 ms），但均显著早于整段结束；预算截断是设计内的显式失败，不产出半截「成功」。

**未运行（不宣称通过）**：`cargo xtask test --suite contracts`、`schema --check`（本机缺 protoc 3.21.12）；`xtask test --suite kernel`（缺 `NAI_AVATAR_PYTHON`）；`xtask test --suite hosts` 原样调用不注入三个环境变量引擎路径；验收 Python 套件；`p3-*` 真机；数字人端到端场次；CI；桌面工程自身单测。

## 4. 结论与未做

- 真实流式 provider 接通且**按配置显式声明**：`AudiocppVoice.streaming` 是唯一开关，`check()` 用 `/v1/models` 的 `mode` 核对，声明与模型不符即 `CapabilityUnavailable`；旧配置零变化。
- 增量通路自带有界与失败关闭：`max_tokens` 覆盖预算 + 25 帧余量并夹在 2048 以内；SSE 行缓冲 2 MiB 上限；回执顺序（`done` 前有 delta、`[DONE]` 前有 `done`）全部校验；超预算在消费端显式 `ResourceExhausted` + `TTS_SAMPLE_LIMIT`。
- 语义分界保持：实时 `Streaming` 不 trim 不缓冲，句长判定归 `direct_release`；封存入口仍恒句级（ADR 0222），显式 streaming 在网络前失败关闭。
- 未做：句首缓冲或前缀 trim 策略；`streaming` 投递下预准备的开放决策；在线首包/整段的分位统计（需多次采样脚本）；`qwen::STREAMING` 仍为 `false`（在线 Qwen 不支持 SSE）；`p3-*` 真机与 30 项 ACC 真实场次。
