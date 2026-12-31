# V6.1 TTS 投递策略 P0+P1：配置驱动句级/流式自适应与能力声明（含 P2 结论）

日期：2026-12-31　·　范围：`crates/nai-runtime-core/src/tts.rs`、`adapters/llm-openai/src/{cosyvoice,qwen,audiocpp}.rs`、`apps/workbench-engine/src/speech/{tts,prepared_asset}.rs`、`apps/workbench-engine/src/live/control.rs`、`apps/workbench-desktop/src/bin/tts_settings/mod.rs` 及 6 处测试夹具
决策：[ADR 0216](../adr/0216-tts-delivery-mode-and-streaming-capability.md)　·　规划：TTS 双链路方案 A（P0 配置与契约 + P1 释放策略）

## 1. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| 投递配置 | 无：所有合成恒走句级 floor-hold + 重试 | `nai_runtime_core::tts::{Delivery, DeliveryMode}`：`Delivery{Auto,Sentence,Streaming}`（默认 `auto`，serde `snake_case`），`Delivery::resolve(streaming_supported) -> Result<DeliveryMode, Error>` 纯策略 |
| provider 能力 | 无声明；`qwen.rs` 注释称 HTTP 非流式、`audiocpp.rs` 整段合成 | `qwen::STREAMING = false`、`audiocpp::STREAMING = false`；`cosyvoice::ProviderSpec::supports_streaming()` 按变体读取；`Config` 增 `#[serde(default)] delivery` 与 `Config::delivery_mode()` |
| 合成入口 | `speech::tts::stream_observed` 内联 floor-hold + `verified` 重试 | 按 `delivery_mode()` 分派：`sentence_release` 原样保留；`direct_release` 逐块直通，按实际转发样本终局 `verify_duration`（不信任 provider 自报长度），失败显式上报不重试；注入式 `direct` 供单测 |
| 配置加载 | `live/control.rs` 只校验 `max_samples`/`prefill` | 增 `tts.delivery_mode().map_err(\|_\| ())?`，非法投递请求启动前失败关闭 |
| 预准备缓存 | `prepared_asset::identity` 只要求单句切分 | 显式拒绝 `DeliveryMode::Streaming`（按句 `assets`/`keys` 与流式互斥，`InvalidArgument`） |
| 桌面配置 | `tts_settings::Draft` 仅 `endpoint`/`provider` | 增 `#[serde(default)] delivery`，`config()` 输出 `delivery` 字段；旧存储缺省解析为 `auto` |
| 测试夹具 | `Config` 字面量无 `delivery` 字段 | 4 个集成测试文件 + 3 个引擎内置测试模块补 `delivery: Default::default()`，行为不变 |

`cosyvoice::stream_observed` 在进入 provider 分支前先校验 `config.delivery_mode()?`，使强制 `streaming` 在没有增量能力时不会启动任何合成工作。未新增 crate、未改 `Cargo.lock`/proto/命令面/权限表/前端/34 ACC。

## 2. 判断规则与语义保持

| 配置值 | provider 支持流式 | provider 不支持流式 |
|---|---|---|
| `auto`（默认，含旧配置缺省） | `Streaming` | `Sentence` |
| `sentence` | `Sentence` | `Sentence` |
| `streaming` | `Streaming` | `InvalidArgument`（不静默降级） |

- 句级路径：代码与放行时机逐字未变（`verified` + floor-hold + `MAX_ATTEMPTS=5`）。
- 流式路径：不 hold、不重试；逐块转发即已交付，终局按实际转发字节 `verify_duration`，短尾仅返回 `Truncated` 并保留已交付块（不可回滚）；sink 错误原样传播。
- 当前两个本地 provider 均声明 `STREAMING=false`，因此 `auto`/`sentence` 行为与改造前完全一致，`streaming` 会失败关闭。**流式直通路径目前只由单测注入的生产者验证**，尚无真实流式 provider 触发。

## 3. 证据

| 项 | 读数 |
|---|---|
| `cargo test -p nai-runtime-core` | **15 passed / 0 failed**（新增 `Delivery::resolve` 能力矩阵与 serde 反序列化测试） |
| `cargo test -p nai-llm-openai --lib` | **32 passed / 0 failed**（新增 `cosyvoice::tests` 2 条：当前 provider 不宣称流式并拒绝强制流式；旧配置缺 `delivery` 仍解析为句级） |
| `cargo test -p nai-workbench-engine --lib speech::tts` | **3 passed / 0 failed**（直通转发全块、短尾终局拒绝且已放行保留、sink 失败传播） |
| 引擎库全量 `--lib` | **154 passed / 2 failed / 10 ignored**（2 项 `native_*` 为既有环境边界，缺 `NAI_AVATAR_PYTHON`；较上刀 151 passed +3） |
| 讲稿集成 `--test narration` | **7 passed / 0 failed / 7 ignored** |
| 桌面 `--bins`（`--manifest-path apps/workbench-desktop/Cargo.toml`） | **78 passed / 0 failed / 6 ignored**（+1 `delivery_defaults_to_auto_and_is_preserved_from_stored_config`） |
| `cargo test -p nai-composer` / `-p nai-workbench-host --lib` | **23 passed / 0 failed** / **23 passed / 0 failed** |
| `cargo test -p nai-xtask --lib`、`cargo xtask check-deps` | **64 passed / 0 failed**；`dependency boundaries passed: 20 workspace packages` |
| 架构守卫 / 自测 | 通过（38 命令 / 490 历史路径）；**17/17** |
| 34 ACC `check-acceptance-registry` | **3 passed / 1 blocked / 30 pending**（未改） |
| 契约 + 平台矩阵 | **306/306**（含 `descriptor` 5） |
| 验收脚本 | **99 pass / 0 fail / 3 skip** |
| OpenSpec | **207 passed / 0 failed** |
| clippy | workspace 默认目标、桌面 `--bins` 均 `-D warnings` 0 |
| git diff | 14 文件 +311/−6（仅本轮相关改动，无格式化噪声） |

**未验证**（不宣称）：真实流式 provider 首包收益；P3；数字人端到端与 `p3-*` 真机；CI 结果未观测。

## 4. P2 结论与未做

- **P2 调度统一（不采纳原设想）**：`ScriptSchedule{Sentence(Pipeline), Streaming(StreamSchedule)}` 被判定为投机抽象。投递模式只改变 `speech::tts::stream_observed` 的释放规则（hold+重试 vs 逐块直通），切句、预取许可、`gpu_producer`/`stream_output::gpu_script` 的生产者形状在两种模式下相同，现有 `Pipeline` 已对两种投递一致生效；在真实流式 provider（`STREAMING = true`）出现前，`Streaming` 变体没有生产者。仅落地可观测部分：`script.json` 顶层增 `delivery_mode`（`sentence`/`streaming`），避免与描述预取时序的 `source_mode` 混淆。触发条件：某 provider 真正逐块产出 PCM 且需要「不切句连续流」时，再引入调度枚举。
- **P3 入口收口（未做）**：`PrepareContent`/`content_keys` 已由 `prepared_asset::identity` 拒绝流式；试听与即时回复改走统一调度；完整流式缓存留给 `v561-streaming-cache-pipeline` 的 SC-05/06。
- **配置 schema**：`schemas/studio/tts-settings.schema.json` 仍为契约测试登记的「不加载的数据格式文档」，且其 `$defs/preset` 仍是已退役的 `endpoint/reference_file/prompt_text/qwen` 形态、未含 `provider`/`delivery`；本轮未改该陈旧文件，列为文档清理项（前端未暴露 `delivery` 开关）。
- 本轮未触碰：`frame_scheduler`、`stream_output` 播放时钟、默认值常量、proto、命令面、权限表、前端、操作员配置与真实 TTS 服务配置。
