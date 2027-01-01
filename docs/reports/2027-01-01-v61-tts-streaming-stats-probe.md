# V6.1 TTS 流式在线分位统计：固化只读探针脚本

日期：2027-01-01　·　范围：新增 `scripts/probe-tts-streaming-stats.mjs`；新增 [ADR 0225](../adr/0225-tts-streaming-stats-probe.md)
前序：[TTS 流式句首缓冲](2027-01-01-v61-tts-stream-leadin-prefill.md)（[ADR 0224](../adr/0224-tts-stream-leadin-prefill.md)）、[TTS 流式接通](2027-01-01-v61-tts-streaming-sse.md)（[ADR 0223](../adr/0223-tts-streaming-sse.md)）

## 1. 先核现状

ADR 0224 把「在线分位统计脚本」留作未做项：前两轮的在线读数来自 `/tmp/tts_probe*.mjs` 与 `/tmp/sim_*.mjs` 一次性脚本（手抄 `SEQ`、手工汇总分位），换会话即不可复现；`scripts/` 下已有的 `diagnose-tts-collapse.mjs`（CosyVoice3 整段塌缩诊断）与 `check-tts-longtext-real.mjs`（长句真机取证）都是整段 WAV 口径，不覆盖流式增量到达。

本机服务现状（只读）：`127.0.0.1:50004` 的 `qwen3-base-stream`（`family: qwen3_tts`，`mode: streaming`，`loaded/configured: true`）；`127.0.0.1:8080` 的 `cosyvoice3`（`mode: offline`）。同一服务、同一请求体在上一轮曾出现慢速 0.83–1.74× 与快速 5.77–6.30× 两种工况，因此统计必须保留逐轮到达序列。

## 2. 做了什么

新增 `scripts/probe-tts-streaming-stats.mjs`（313 行，零依赖 ESM，只读）：

| 面 | 内容 |
|---|---|
| 请求形状 | 与 `audiocpp::streaming_observed → qwen::stream_protocol → tts::run_stream` 同形：`POST {endpoint}/audio/speech`，`{model, voice: "", input, language: "chinese", response_format: "pcm", stream_format: "sse", max_tokens}`，无 Authorization |
| 服务端核对 | 先 `GET {endpoint}/models` 找同 id 条目，`mode != "streaming"` 拒绝采样并报错（与 `audiocpp::check` 同口径）；同时校验响应 `content-type` 以 `text/event-stream` 开头 |
| 指标 | `ttftMs`（请求→首个 delta）、`sealMs`（→`speech.audio.done`）、`wallMs`、`lastDeltaMs`、`audioMs`、`rtFactor = audioMs/(seal−ttft)`、`deltas`、`firstBlockSamples`、`leadSamples`（首块起连续零样本，跨块累计）、`immediateDryMs` |
| 预填重放 | 每个 `--prefill`（默认 2 400 / 28 800 / 48 000）按 `prefill_ready`（`received >= target` 或 `距首包 >= target/24000 s` 或已封口）求 `startMs`/`leadInMs`，再按 `buffer = received − elapsed×24000` 求 `dryMs` |
| 分位口径 | 最近秩序统计量（升序第 `ceil(p/100·n)` 个，1 起，不插值），输出 `min/p50/p90/p95/max`、`dryRuns`、`failed` |
| 失败隔离 | 非 2xx、非 `text/event-stream`、非 JSON 事件、奇数/空 delta、`DONE` 早于回执、回执前无音频、EOF 无回执、`error` 事件、超时各记原文（截断 200 字节），单独计数不混入分位 |
| 证据 | `--out` 落 `tts-streaming-stats.json`：请求参数、模型条目信息、每轮 `arrivals`（`[毫秒, 累计样本]`）、失败原文、汇总分位；不落 PCM 字节、不写配置/数据根/台账 |
| 边界 | `--attempts` 1–60（默认 12）、`--max-tokens` 1–2 048（默认 120）、`--timeout` 1–600 s（默认 60）、`--prefill` 1–96 000、`--text` ≤ 1 024 字节、`--endpoint` 须为无凭据/查询串的 HTTP 地址 |

未改：`adapters/llm-openai`、`apps/`、`crates/`、配置 schema、命令面、权限表、前端、契约、34 ACC。

## 3. 证据

脚本自检（本机）：

| 项 | 读数 |
|---|---|
| `node --check` | 通过 |
| 离线声明拒绝 | `--endpoint http://127.0.0.1:8080/v1 --model cosyvoice3` → `Error: model cosyvoice3 reports mode=offline; streaming requests need mode=streaming, refusing to measure` |
| 参数边界 | `--attempts 61`、`--max-tokens 2049`、`--prefill 0`、带凭据 `--endpoint` 均按预期报错退出 |
| 单次冒烟（`--attempts 1 --max-tokens 24`） | `ok=1/1`、`ttft=259ms`、`seal=663ms`、`audio=1840ms`、`rt=4.56`、5 段增量 |

在线采样（只读，`qwen3-base-stream`，`voice: ""`，`language: chinese`）：

| 采样 | 结果 |
|---|---|
| `--attempts 16 --max-tokens 120` | **16/16 成功**；`ttft` min 30 / p50 33 / p90 40 / p95 42 / max 42 ms；`seal` 1 019/1 638/1 712/1 731/1 731 ms；`audio` 5 840–9 520 ms（12 轮 9 520，3 轮 5 840–6 640 为模型提前结束，1 轮 6 000）；`rtFactor` 5.62/5.89/6.02/6.05/6.05×；`deltas` 9–13；`leadSamples` 恒 2；立即释放与三个预填干涸 **0/16**；预填起播 p50 为 86 / 273 / 423 ms |
| `--attempts 12 --max-tokens 275`（按 `max_samples=480000` 得出的生产预算） | **12/12 成功**；`ttft` 31/35/40/44/44 ms；`seal` 2 795/3 763/3 814/3 833/3 833 ms；`audio` 15 600–21 920 ms（1 轮提前结束）；`rtFactor` 5.65/5.86/5.92/5.96/5.96×；`deltas` 19–26；立即释放与三个预填补均 **0/12**；预填起播 p50 为 86 / 274 / 427 ms |

两轮共 28 次均落在快速工况（本轮机器空闲，未人为制造负载）；慢速工况读数仍以 ADR 0224 的 6 次采样与 3 段重放为准。证据落 `target-windows/tmp/tts-streaming-stats-2027-01-01T02-02-42-176Z/tts-streaming-stats.json` 与 `target-windows/tmp/tts-streaming-stats-budget275/tts-streaming-stats.json`。

模型自然结束仍不稳定：`max_tokens=120` 的 16 轮中 3 轮音频短于上限（5.84–6.64 s 而非 9.52 s），`max_tokens=275` 的 12 轮中 1 轮为 15.6 s 而非 21.92 s；与 ADR 0223 的 EOS 观察一致，脚本按原样记录（不判预算截断，`ResourceExhausted` 由适配器路径覆盖）。

门控读数（脚本为新增文件，无 Rust 改动）：

| 项 | 读数 |
|---|---|
| 架构守卫 | 通过；自测 **17/17** |
| 契约 + 平台矩阵 | `tests/contracts` **278/278**（含 doc-links）；`tests/platform` **23/23** |
| 依赖边界 | `cargo xtask check-deps` 18 包通过 |
| 34 ACC | `check-acceptance-registry` **3 passed / 1 blocked / 30 pending**（未改） |
| OpenSpec | **207 passed / 0 failed** |
| 前端门控 | `node scripts/frontend-gate.mjs` 通过 |
| 凭据扫描 | `cargo xtask check --secrets` 3,987 文件 0 诊断 |
| `git diff --check` | 干净 |

**未运行（不宣称通过）**：未跑 Rust 测试套件（本轮无 Rust 改动）；未跑慢速工况定向复采（需系统负载）；`cargo xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）；验收 Python 套件；真实声卡听感；`p3-*` 真机；数字人端到端；CI。

## 4. 结论与未做

- 在线分位统计从一次性 `/tmp` 探针固化为 `scripts/probe-tts-streaming-stats.mjs`：请求形状与适配器同形、先核对 `mode == "streaming"`、保留逐轮到达序列、按最近秩序统计量给分位、失败单列。
- 本轮快速工况读数：首包 p50 33–35 ms、p95 42–44 ms；实时倍率 5.6–6.1×；`max_tokens=120` 的 9.52 s 音频整段 1.6–1.7 s 完成；所有预填目标下 28/28 不干涸。
- 未做：慢速工况自动分桶、脚本 CI 化、`streaming` 投递下预准备是否开放、`p3-*` 真机与 30 项 ACC 真实场次。
