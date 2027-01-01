# ADR 0222：TTS P3 入口收口——封存入口恒句级验证，显式流式在封存面失败关闭

- 日期：2027-01-01
- 状态：已采纳
- 关系：补完 [ADR 0216](0216-tts-delivery-mode-and-streaming-capability.md) 遗留的「P3 预准备/试听入口的调度收口」；真实流式 provider 仍未接入（见「后果」）

## 背景

ADR 0216 把投递分成两层：实时入口按 `Config::delivery_mode()`（`Delivery::resolve(provider.supports_streaming())`）在 `speech::tts::stream` 里分派 `sentence_release` / `direct_release`；`prepared_asset::identity` 则直接拒绝 `Streaming`。核对全仓入口后发现三类「封存」入口（先把整句/整段音频拿全，再播放、落盘或丢弃）仍按实时策略分派，与它们自身形态不符：

| 入口 | 本轮之前 | 问题 |
|---|---|---|
| 试听封存 `live/audition_control.rs::sealed_audition` | 调 `speech::tts::stream_observed`（按投递策略分派），每句 PCM 全部追加进缓冲后才 `play_audition_pcm` | provider 一旦可流式且配置为 `auto`，会切到 `direct_release`：丢掉句长地板与重试保护，首包也不会提前（仍整段组装后才播） |
| 预准备资产 `stream_output::prepare_content` → `stream_synthesis::generate_media` | 用 `speech::tts::stream`（按投递策略分派） | `identity` 以句级封存为前提，真正的合成调用却按流式直通，两处口径不一 |
| 预热 `voice_preparation::prepare`（静音丢弃） | 用 `verified` + `cosyvoice::stream` 句级规则，但入口不校验投递 | 靠下游 `stream_observed` 间接拒绝，语义没写在入口 |
| 预准备身份 `prepared_asset::identity` | `tts.delivery_mode()?` 后再判是否 `Streaming` | `auto` 遇到可流式 provider 会解析成 `Streaming` 并让整条预准备链直接 `InvalidArgument` |

另有一处零调用残留：`stream_synthesis::generate`（只回帧不收 PCM 的包装）全仓无调用方，只服务它的 `FramesOnly` 随之孤立。

## 决策

1. **策略层区分两种入口**（`crates/nai-runtime-core/src/tts.rs`）：`Delivery::resolve(supported)` 保持原义（实时入口）；新增 `Delivery::sealed()`：`Auto | Sentence -> Sentence`，`Streaming -> InvalidArgument`。封存入口拿不到增量收益，`auto` 因此在封存面落到句级；显式 `streaming` 不能在封存面兑现，失败关闭而不静默降级（延续 ADR 0216「不伪装流式」）。
2. **`Config::sealed_mode()`**（`adapters/llm-openai/src/cosyvoice.rs`）：读 `delivery.sealed()`，与 `delivery_mode()` 并列；两者都不看 provider 能力（封存面不需要）。
3. **`speech::tts` 增加封存入口** `sealed` / `sealed_observed`：先 `config.sealed_mode()?` 再走 `sentence_release`；实时入口 `stream` 直接在 `delivery_mode()` 上分派。删去原 `stream_observed` 包装与 `direct_release` 的 `issue` 参数——那个回调只被试听诊断使用，试听改走封存入口后没有消费者。
4. **三处封存入口改走封存策略**：`sealed_audition` → `sealed_observed`；`generate_media` → `sealed`；`prepare` 入口显式 `sealed_mode()?`；`identity` 改用 `sealed_mode()?`，于是 `auto` 不再因 provider 可流式而让预准备失败。
5. **删除零调用 `stream_synthesis::generate` 与 `FramesOnly`**。
6. **实时入口不变**：`speech::tts::stream`（`narration`、`script_source::Pipeline`、`gpu_producer` 的使用面）与 `live/control.rs` 启动校验 `delivery_mode()?` 保持原样。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| 维持现状（封存入口也按 `delivery_mode()` 分派） | provider 一旦可流式，预准备与试听封存会集体丢掉句长地板/重试保护或整链报错，而两者都拿不到首包收益 |
| 把 `Streaming` 也映射成句级（静默降级） | 违反「强制 streaming 不静默降级」；显式要求流式却得到句级会让操作员误判已启用流式 |
| 每个入口自行把 `config.delivery` 改成 `Sentence` 再调用 | 复制策略并隐去显式 `streaming` 的错误；`Delivery::sealed` 单点表达 |
| 本轮接入真实流式 provider | 本机 `127.0.0.1:50000`（audiocpp）与 `127.0.0.1:8000`（Qwen）均无监听，取不到首包/整段证据；两个适配器仍整段合成（`STREAMING = false`） |

## 后果

- 当前两个 provider 均 `STREAMING = false`，`auto`/`sentence` 行为逐字不变；显式 `streaming` 在封存与实时入口都在任何 provider 工作之前失败关闭。
- 将来某 provider 声明 `STREAMING = true` 后：实时播讲与流式试听（`narration`/`Pipeline`）走流式；试听封存、预准备资产、预热保持句级验证；`auto` 不再让预准备失败，显式 `streaming` 在封存面继续失败关闭。
- `delivery` 不进入 `identity` 的键：封存面释放规则固定为句级，键仍由文本、provider、形象与切句参数决定。
- 不新增 crate，不改配置 schema、桌面、协议、命令面、权限表、前端与 34 ACC。
- **未做**：真实流式 provider（需可达的增量服务与首包/整段证据）；`streaming` 投递下预准备是否要另行开放（当前语义是显式拒绝）。
