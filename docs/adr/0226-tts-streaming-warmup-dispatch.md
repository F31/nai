# ADR 0226：TTS 流式投递下的预准备——warmup 跟随解析投递，prepared assets 维持封存拒绝

- 日期：2027-01-01
- 状态：已采纳
- 关系：兑现 [ADR 0224](0224-tts-stream-leadin-prefill.md) 遗留的「`streaming` 投递下预准备是否开放」；细化 [ADR 0216](0216-tts-delivery-mode-and-streaming-capability.md) 的「显式 streaming 不静默降级」与 [ADR 0223](0223-tts-streaming-sse.md) 的传输分派

## 背景

只读核对预准备两条链路在 `Delivery::Streaming` 配置下的现状：

| 链路 | 入口 | 现状 |
|---|---|---|
| 静默预热（`tts_warmup_text`） | `voice_preparation::prepare` → `discard` → `cosyvoice::stream` | 门是 `sealed_mode()`：显式 `Streaming` 在任何 provider work 前报 `InvalidArgument`（`TTS_PREPARATION_FAILED`，attempts=0）；但门后调用的是 **live 分派**——`Auto` + 声明流式的 provider 预热时已经在走 SSE 增量传输 |
| 内容预生成（`prepared_cache`） | `stream_output::prepare_content` → `generate_media` → `tts::sealed`、缓存键 `prepared_asset::identity` | 真·封存面：整段传输、按封存句缓存、消费端带 `VerifiedFrames` 与帧门控；显式 `Streaming` 在 identity 处被拒 |

矛盾在于：对声明流式的 provider，`Auto` 预热与显式 `Streaming` 预热会走**完全相同的增量传输进丢弃 sink**，前者放行、后者拒绝——拒绝没有保护任何东西，只让流式操作员失去预热能力（单机 audio.cpp 服务是单飞预热目标，流式会话恰恰最需要预热）。

## 决策

1. **warmup 跟随解析投递**：`prepare` 的门从 `config.sealed_mode()?` 改为 `config.delivery_mode()?`，传输继续由 `cosyvoice::stream` 的既有分派决定。效果：`Auto`/`Sentence` 行为逐字不变；显式 `Streaming` + 声明流式的 provider 与 `Auto` 同路（增量传输）；`Streaming` + 无增量能力（Qwen 在线、未声明流式的 audiocpp）仍在任何 provider work 前报 `InvalidArgument`——错误与现状相同，不产生静默降级。
2. **`prepare` 拆出可注入的 `prepare_with`**：公开 `prepare` 传真实 `cosyvoice::wait_idle` 与 `cosyvoice::stream`；`wait`/`synth` 可注入让单测能证明「Streaming + 能力声明到达合成」而无需网络。
3. **prepared assets 维持拒绝**：`prepared_asset::identity` 的 `sealed_mode()` 不变。理由：整段产物 + 帧门控消费无法兑现流式偏好，且流式 live 路径消费的是 `script_source` 预取槽（`tts::stream` 直放），根本不读整段缓存；开放只放宽缓存键、没有收益。
4. **语义澄清**：ADR 0216 的「显式 streaming 不静默降级」约束的是**有释放面的入口**——投递偏好决定监听方听到什么的地方。预热 sink 丢弃一切、没有监听方，投递偏好对预热只意味着「预热你将要用的那条传输路径」。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| warmup 恒走整段封存传输（`sealed_observed`） | 会改变 `Auto` + 可流式 provider 的既有行为（今天已在走增量），且预热不了流式会话真正要用的 SSE 路径 |
| prepared assets 一并开放 | 流式偏好无法被整段产物兑现；流式 live 路径不消费它们；缓存键放宽只增加误用面 |
| 维持现状（都不开放） | 显式 `Streaming` 永远 `TTS_PREPARATION_FAILED`，与 `Auto` 的实际行为矛盾；不一致本身是缺陷 |
| 在配置 schema 层禁止 `streaming + prepared_cache` 组合 | 内容预生成失败已在 `prepare_plan`/`identity` 有明确错误；启动面校验改动会波及 `control.rs` 的既有校验顺序，超出本轮问题范围，先以文档约束 |

## 后果

- 流式配置的操作员恢复预热能力；`tts-warmup.json` 报告字段不变。
- 无 EOS 模型（如 `qwen3-base-stream`）在预热文本上生成到预算上限（`discard` 的 bounded `max_samples = min(config, 144000)`）会被判 `ResourceExhausted` + `TTS_SAMPLE_LIMIT`——与 `Auto` + 能力声明今天的行为一致，不是回归。
- 引擎库单测净增 1（删 `sealed_warmup_refuses_forced_streaming_before_provider_work`，增 `an_unhonourable_streaming_request_is_refused_before_provider_work` 与 `a_streaming_warmup_follows_the_live_dispatch_into_the_discard_sink`）。
- 残余：`streaming` + `prepared_cache` 组合仍在内容预生成处失败（既有错误面，文档约束）；真实机器 warmup 场次与听感未跑。
