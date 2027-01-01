# ADR 0225：TTS 流式在线分位统计探针——固定脚本与指标/分位口径

- 日期：2027-01-01
- 状态：已采纳
- 关系：兑现 [ADR 0224](0224-tts-stream-leadin-prefill.md) 遗留的「在线分位统计脚本」；采样对象与请求形状沿用 [ADR 0223](0223-tts-streaming-sse.md) 的 SSE 契约，预填重放沿用 ADR 0224 的设备 `prefill_ready` 规则

## 背景

ADR 0223/0224 的在线读数来自一次性 `/tmp` 探针：临时脚本、打印 `SEQ`、手工汇总，换一次会话就不可复现，也无法给出分位与失败计数。ADR 0224 把「在线分位统计脚本」列为未做项。本轮把探针固化为仓库内脚本，并先定清楚指标与分位口径，避免下次读数各写各的。

现状约束：本机两个服务中只有 `127.0.0.1:50004` 的 `qwen3-base-stream` 声明 `mode: streaming`（`8080` 的 `cosyvoice3` 为 `mode: offline`，流式请求被服务端以 HTTP 500 拒绝）；上一轮同一服务、同一请求体在系统负载不同时实测出现两种工况（慢速 0.83–1.74× 与快速 5.77–6.30×），所以统计必须带逐轮到达序列，不能只记汇总值。

## 决策

1. **新增只读脚本** `scripts/probe-tts-streaming-stats.mjs`：只调用 `GET /v1/models` 与 `POST /v1/audio/speech`，不写配置/数据根/生产代码/验收台账，不播放音频、不重试、不落盘 PCM 内容；JSON 证据写入 `--out`（默认 `target-windows/tmp/tts-streaming-stats-<时间戳>`）。
2. **请求形状与适配器同形**：`model`、`voice: ""`、`input`、`language: "chinese"`、`response_format: "pcm"`、`stream_format: "sse"`、`max_tokens`，不带 Authorization；先读 `GET /v1/models` 找同 id 条目，`mode != "streaming"` 直接拒绝采样并报错（与 `audiocpp::check` 的声明核对同口径）。
3. **指标定义**（固定 24 kHz）：
   - `ttftMs`：请求发出 → 首个 `speech.audio.delta` 到达；
   - `sealMs`：请求发出 → `speech.audio.done`；`wallMs`：直到流结束；`lastDeltaMs`：最后一个 delta；
   - `audioMs`：累计样本 / 24；`rtFactor = audioMs / (sealMs - ttftMs)`；
   - `deltas`：delta 数；`leadSamples`：从首块起的连续零样本数（首块全零则顺延累计）；
   - `immediateDryMs`：从首块立即起播时，相邻到达之间缓冲见底的最大毫秒数；
   - 每个 `--prefill` 目标值（默认 2 400 / 28 800 / 48 000 样本，即 0.1 / 1.2 / 2 s）按 `nai_media_core::stream_pcm::prefill_ready` 重放：`received >= target`、`距首包 >= target/24000 s` 或 `已封口` 先到者起播（`startMs`、`leadInMs`），其后同法算 `dryMs`。
4. **分位口径**：最近秩序统计量（升序第 `ceil(p/100 * n)` 个，1 起，不插值）；报告 `min/p50/p90/p95/max`，另记 `dryRuns`（干涸轮数）与 `failed`（失败轮数）。失败轮次（HTTP 非 2xx、`content-type` 非 `text/event-stream`、非 JSON 事件、奇数/空 delta、`DONE` 早于回执、回执前无音频、EOF 无回执、事件 `error`、超时）单独计数，不混入分位。
5. **证据可重放**：每轮 JSON 保留 `arrivals`（`[毫秒, 累计样本]`）、`firstBlockSamples`、`samples`、`leadSamples` 与失败原文（截断 200 字节），并记录 `modelMode`/`family` 与起止 Unix 时间；默认 12 次、`max_tokens 120`、超时 60 s，边界 1–60 次、1–2 048 tokens、预填 1–96 000 样本。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| 给适配器写 Rust bench 调 `run_stream` | 需要编译与进程内 `Operation` 脚手架；统计要的是服务端到达时序，脚本直连更接近线上请求且不绑定编译产物 |
| 把采样做成 `cargo xtask` 子命令 | 给门控面加一个依赖本机 WSL 服务的入口；探针是有界只读工具，不应进门控 |
| 只存汇总分位、不存逐轮到达序列 | 慢/快工况不可区分，也无法重放不同预填；ADR 0224 的预填结论正是靠逐块序列重放得出的 |
| 分位用线性插值 | 小样本（12–16 次）下插值会给出未观测到的值；最近秩序统计量只报实测量级，更保守 |
| 让脚本顺便校验 `max_samples` 预算 | 与采样目的无关，且会把「模型不生成 EOS」记成脚本失败；预算截断由适配器的 `ResourceExhausted` 路径覆盖 |

## 后果

- 读数可复现：`node scripts/probe-tts-streaming-stats.mjs`（默认指向 `127.0.0.1:50004/v1` 的 `qwen3-base-stream`）。
- 本轮两次采样（16 次 `max_tokens=120` + 12 次 `max_tokens=275`）均落在快速工况：`ttft` p50 33–35 ms、`rtFactor` 5.62–6.05×、28/28 轮首块后不干涸，2 s 预填起播约 0.42–0.45 s；模型自然结束不稳定（`max_tokens=120` 的 16 轮中 3 轮音频为 5.84–6.64 s 而非 9.52 s，`max_tokens=275` 的 12 轮中 1 轮为 15.6 s），与 ADR 0223 的 EOS 观察一致。
- 脚本不判工况类别，只如实记录；慢速工况需在系统有负载时重跑才能采到（本轮未人为制造负载）。
- 残余：不做自动 CI 化、不采样 8080 离线服务、不校验听感与预算截断；`streaming` 投递下预准备是否开放、`p3-*` 真机与 30 项 ACC 真实场次仍未做。
