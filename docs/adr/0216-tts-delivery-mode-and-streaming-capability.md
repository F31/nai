# ADR 0216：TTS 投递策略与 provider 流式能力声明

日期：2026-12-31　·　状态：Accepted（随 [TTS 投递策略报告](../reports/2026-12-31-v61-tts-delivery-mode.md) 落地）
相关：V6.1 设计方案 §12 音频管线、[ADR 0209](0209-audiocpp-official-tts-backend.md)（单 provider 标签枚举）、`docs/v561-streaming-cache-optimization-plan.md` §5.1

## 背景

当前语音只有非流式句级链路：两个本地 provider（Qwen3-TTS 与 audiocpp CosyVoice3）都是整段 WAV 合成后再切块，`speech/tts.rs` 在放行前等待句长下界（floor）并在塌缩时重试。操作员要求投递方式能随 TTS 配置自适应句级/流式，同时不得把「整段生成再拆包」伪装成推理流式（流式缓存优化方案 §5.1 明令禁止）。

## 决策

1. **策略集中在 `nai-runtime-core::tts`**：新增 `Delivery { Auto, Sentence, Streaming }`（默认 `auto`，snake_case）与 `DeliveryMode { Sentence, Streaming }`，纯函数 `Delivery::resolve(streaming_supported)`：
   - `auto`：provider 有真实增量能力 → `Streaming`，否则 `Sentence`；
   - `sentence`：恒 `Sentence`（与今天完全一致）；
   - `streaming`：无真实增量能力 → `Err(InvalidArgument)`，**不静默降级**。
2. **能力声明在 provider**：`cosyvoice::ProviderSpec::supports_streaming()` 读取各 provider 模块的 `STREAMING` 常量；当前 `qwen::STREAMING = false`（HTTP API 整段 WAV）、`audiocpp::STREAMING = false`（整段合成后切块）。`cosyvoice::Config` 增 `#[serde(default)] delivery`，`Config::delivery_mode()` 为唯一解析入口。
3. **释放策略在 `speech::tts`**：`stream_observed` 按 `delivery_mode()` 分派——`sentence_release` 保持原 floor-hold + 重试语义；`direct_release` 逐块直通，按实际到达 sink 的样本做终局 `verify_duration`，失败不重试、显式上报（已放行不可回滚）。注入式 `direct` 使释放规则不依赖真实流式 provider 也能单测。
4. **校验面**：`live/control.rs` 启动前校验 `delivery_mode()?`；`prepared_asset::identity` 拒绝 `Streaming`（按句预准备缓存与流式互斥）；`cosyvoice::stream_observed` 与 `speech::tts::stream_observed` 进入前校验，不把非法请求带入 provider 工作。
5. **配置面**：桌面 `tts_settings::Draft` 增 `delivery` 字段并输出到配置；旧存储缺该字段时默认 `auto`。前端未暴露开关。

## 后果

- **行为零变化**：当前两个 provider 下 `auto`/`sentence` 均解析为句级，输出、重试与放行时机不变。
- 显式 `streaming` 在无增量能力时于配置加载/合成前失败关闭，不会产生半真半假的流式。
- 新增流式 provider 只需在其模块声明 `STREAMING = true` 并真正逐块产出 PCM，策略与释放代码不改。
- **释放模式进报告**：`stream_script` 的 `script.json` 顶层增 `delivery_mode`（`sentence`/`streaming`），与描述预取时序的 `source_mode` 区分开，验收首包收益时有据可查。
- **P2 结论（不新增 `ScriptSchedule`）**：原设想的 `ScriptSchedule{Sentence(Pipeline), Streaming(StreamSchedule)}` 被评估为投机抽象——句级/流式只改变 `speech::tts::stream_observed` 的释放规则，切句、预取许可与 GPU 生产者的形状两者完全相同，现有 `Pipeline` 已对两种投递一致生效；在真实流式 provider 出现前，`Streaming` 变体没有生产者，只会是第二份无消费者的代码。触发条件：某 provider 声明 `STREAMING = true` 且需要「不切句、整段连续流」时，再引入调度枚举。
- **未做**：P3 预准备/试听入口的调度收口；接入真实流式 provider 前流式链路无首包收益。

## 备选

- 运行期 `dyn TtsProvider` 端口 + 注册表（方案 B）：当前仅 2 个本地 provider、单进程，穷尽枚举 + 能力位已足够；等真有「运行时装 provider」需求再演进。
