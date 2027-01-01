# V6.1 TTS 流式投递下的预准备：warmup 跟随解析投递

日期：2027-01-01　·　范围：`apps/workbench-engine/src/speech/voice_preparation.rs`；新增 [ADR 0226](../adr/0226-tts-streaming-warmup-dispatch.md)
前序：[TTS 流式在线分位统计](2027-01-01-v61-tts-streaming-stats-probe.md)（[ADR 0225](../adr/0225-tts-streaming-stats-probe.md)）、[TTS 流式句首缓冲](2027-01-01-v61-tts-stream-leadin-prefill.md)（[ADR 0224](../adr/0224-tts-stream-leadin-prefill.md)）

## 1. 先核现状（只读分析）

ADR 0224 遗留项「`streaming` 投递下预准备是否开放」。只读核对两条链路：

| 链路 | 现状 |
|---|---|
| 静默预热（`voice_preparation::prepare`） | 门 `sealed_mode()` 拒绝显式 `Streaming`（`InvalidArgument`，attempts=0 → `TTS_PREPARATION_FAILED`）；但门后调用 `cosyvoice::stream`（live 分派）——`Auto` + 声明流式 provider 的预热**已经在走 SSE 增量传输** |
| 内容预生成（`prepared_cache` → `tts::sealed` / `prepared_asset::identity`） | 真·封存面：整段传输、封存句缓存键、`VerifiedFrames` + 帧门控消费；显式 `Streaming` 被拒 |

矛盾：对声明流式的 provider，`Auto` 预热与显式 `Streaming` 预热走完全相同的路径，前者放行后者拒绝；流式操作员失去预热（单飞 audio.cpp 服务恰是最需要预热的目标）。`Delivery::Streaming` + 无增量能力在 `delivery_mode()` 即拒绝（任何 provider work 前），无静默降级面。

## 2. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| warmup 门（`voice_preparation.rs`） | `config.sealed_mode()?`（显式 `Streaming` 一律拒绝） | `config.delivery_mode()?`：只拒绝不可兑现的请求（`Streaming` + 无增量能力），传输由 `cosyvoice::stream` 既有分派决定；`Auto`/`Sentence` 行为逐字不变 |
| 可注入性 | `prepare` 内联 `wait_idle`/`stream` | 拆出 `prepare_with(config, text, parent, attempts, wait, synth)`；公开 `prepare` 传真实实现，单测可注入 |
| prepared assets | `identity` 的 `sealed_mode()` 拒绝显式 `Streaming` | **不变**：整段产物 + 帧门控消费无法兑现流式偏好，流式 live 路径不消费缓存产物 |
| 注释 | 「warmup 是封存入口」 | 改为「预热无释放面，投递偏好只意味着预热将要用的传输路径」 |

未改：适配器（`adapters/llm-openai`）、`speech/tts.rs`、`script_source.rs`、`prepared_asset.rs`、`stream_output.rs`、`control.rs`、配置 schema、命令面、权限表、前端、契约与 34 ACC。

## 3. 证据

| 项 | 读数 |
|---|---|
| 代码改动 | 1 文件 +79/−26（门、`prepare_with` 拆分、注释、单测） |
| 引擎库 `cargo test -p nai-workbench-engine --lib --offline` | **141 passed / 2 failed / 7 ignored**（净 +1：删 `sealed_warmup_refuses_forced_streaming_before_provider_work`，增 `an_unhonourable_streaming_request_is_refused_before_provider_work`、`a_streaming_warmup_follows_the_live_dispatch_into_the_discard_sink`；2 failed 仍为缺 `NAI_AVATAR_PYTHON` 的既有 `native_*` 边界） |
| `voice_preparation` 过滤 | **6/0** |
| 引擎集成 | `narration` 7/0/7 ignored；`cosyvoice_audition` 0/0/6 ignored |
| `nai-workbench-host --lib` | 23/0 |
| 宿主全包（带三环境变量、`-j 1 --offline`） | **40 passed / 0 failed / 36 ignored**（19 个测试二进制；重建 `nai-workbench-engine.exe` 后运行） |
| clippy | `-p nai-workbench-engine --all-targets -- -D warnings` 0 |
| 改动文件 rustfmt | 通过 |
| 架构守卫 | 通过（38 命令 / 490 历史路径）；自测 **17/17** |
| 依赖边界 | `cargo xtask check-deps` 18 包通过 |
| 契约 + 平台矩阵 | `tests/contracts` **278/278**；`tests/platform` **23/23** |
| 34 ACC | `check-acceptance-registry` **3 passed / 1 blocked / 30 pending**（未改） |
| OpenSpec | **207 passed / 0 failed** |
| 凭据扫描 | `cargo xtask check --secrets` 3,989 文件 0 诊断 |
| 前端门控 | `node scripts/frontend-gate.mjs` 通过 |
| `git diff --check` | 干净 |

新增单测证明两件事：显式 `Streaming` + 未声明流式仍在任何 provider work 前被拒（attempts=0）；显式 `Streaming` + 声明流式到达合成（calls=1、attempts=1、bounded `max_samples=144000`、样本数过 `minimum_samples` 判据）。

**未运行（不宣称通过）**：真实机器上的 warmup 场次（`Prepare` 命令 + `tts-warmup.json`）与听感；`cargo xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）；验收 Python 套件；`p3-*` 真机；数字人端到端；CI；桌面工程自身单测。

## 4. 结论与未做

- warmup 跟随解析投递：`Auto`/`Sentence` 行为不变，显式 `Streaming` + 能力声明恢复预热（与 `Auto` 同路），不可兑现请求仍在 provider work 前失败——「显式 streaming 不静默降级」约束的是有释放面的入口，预热没有释放面。
- prepared assets 维持封存拒绝：流式 live 路径消费预取槽而非整段缓存，开放无收益。
- 未做：`streaming` + `prepared_cache` 组合的启动面校验（现为文档约束）；真实机器 warmup 场次；`p3-*` 真机与 30 项 ACC 真实场次。
