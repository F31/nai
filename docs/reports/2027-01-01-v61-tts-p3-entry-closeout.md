# V6.1 TTS P3 入口收口：封存入口恒句级验证（`Delivery::sealed`）

日期：2027-01-01　·　范围：`crates/nai-runtime-core/src/tts.rs`、`adapters/llm-openai/src/cosyvoice.rs`、`apps/workbench-engine/src/speech/{tts,stream_synthesis,voice_preparation,prepared_asset}.rs`、`apps/workbench-engine/src/live/audition_control.rs`、新增 [ADR 0222](../adr/0222-tts-sealed-entries.md)
前序：[TTS 投递策略 P0+P1](2026-12-31-v61-tts-delivery-mode.md)（[ADR 0216](../adr/0216-tts-delivery-mode-and-streaming-capability.md)）、[试听/预览收口](2027-01-01-v61-audition-preview-closeout.md)

## 1. 先核现状（只读）

TTS 投递策略 P0+P1 之后，实时入口按 `delivery_mode()` 分派，但三类「封存」入口（先拿全整句/整段再播放、落盘或丢弃）仍被同一策略带着走：

| 入口 | 形态 | 投递分派落点 |
|---|---|---|
| 试听封存 `live/audition_control.rs::sealed_audition` | 每句 PCM 追加进 `assemble_reply` 缓冲，全句成后 `play_audition_pcm` | `speech::tts::stream_observed`（按 `delivery_mode()`） |
| 预准备资产 `stream_output::prepare_content` → `stream_synthesis::generate_media` | 整句合成后封入资源文件，不做边播边放 | `speech::tts::stream`（按 `delivery_mode()`） |
| 预热 `voice_preparation::prepare` | 静音丢弃，只用样本数判句长 | `verified` + `cosyvoice::stream`（无显式投递校验） |
| 预准备身份 `prepared_asset::identity` | 键与单句约束 | `delivery_mode()?` 后再判 `Streaming` → `InvalidArgument` |

问题：provider 一旦声明可流式且配置为 `auto`，试听封存与预准备资产都会落入 `direct_release`——丢掉句长地板与重试保护，却拿不到任何首包收益（它们本来就要整段拿到才用）；`identity` 更会把 `auto` 解析成 `Streaming` 直接拒绝，使预准备链随全局偏好一起失效。此外 `stream_synthesis::generate`（只回帧不收 PCM 的包装）全仓零调用方。

本机真实 TTS 服务探测：`http://127.0.0.1:50000/health` 与 `http://127.0.0.1:8000/v1/models` 均无监听，取不到真实流式证据；两个适配器仍整段合成（`audiocpp::STREAMING=false`、`qwen::STREAMING=false`，见 ADR 0216）。因此本轮只做入口收口，不宣称接入流式 provider。

## 2. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| 策略 `Delivery`（`nai-runtime-core::tts`） | `resolve(supported)`：`Auto` 按能力选，`Streaming` 无能力报错 | 保留 `resolve`；新增 `sealed()`：`Auto\|Sentence -> Sentence`，`Streaming -> InvalidArgument`（封存面拿不到增量收益，显式要求流式失败关闭） |
| `cosyvoice::Config` | `delivery_mode()` | 增 `sealed_mode()`（读 `delivery.sealed()`，与 `delivery_mode()` 并列） |
| `speech::tts` | `stream` / `stream_observed`（带 `issue`）/ `sealed` 之前无 | `stream` 直接在 `delivery_mode()` 分派（`sentence_release` / `direct_release`）；新增 `sealed` / `sealed_observed`（先 `sealed_mode()?` 再 `sentence_release`）；删原 `stream_observed` 包装与 `direct_release` 的 `issue` 参数（仅试听诊断曾用） |
| 试听封存 | `stream_observed` | `sealed_observed`（`assemble_reply` 单句回调保持诊断 `issue` 捕获） |
| 预准备合成 | `generate_media` 用 `tts::stream` | 用 `tts::sealed`（封存资产恒句级验证） |
| 预热 | 无显式投递校验 | `prepare` 入口 `config.sealed_mode()?`（在任何 provider 工作之前） |
| 预准备身份 | `delivery_mode()? == Streaming` 拒绝 | `sealed_mode()?`（`auto` 不再因可流式 provider 报错，显式 `streaming` 仍拒） |
| 零调用 API | `stream_synthesis::generate` + `FramesOnly` | 删除 |
| 实时入口 | `stream` / `live/control.rs` 启动校验 `delivery_mode()?` | 不变（`narration`、`script_source::Pipeline`、`gpu_producer`） |

未改：配置 schema、桌面 `tts_settings`、协议、命令面、权限表、前端、`live/control.rs`、`narration.rs`、`script_source.rs`、`gpu_producer.rs`、操作员配置与旧根 `nai.db`。

## 3. 证据

| 项 | 读数 |
|---|---|
| 代码改动 | 7 文件 **+139/−48**（各文件改动行数：`speech/tts.rs` 72、`speech/prepared_asset.rs` 23、`speech/stream_synthesis.rs` 34 含删 `generate`/`FramesOnly`、`live/audition_control.rs` 2、`speech/voice_preparation.rs` 18、`crates/nai-runtime-core/src/tts.rs` 22、`adapters/llm-openai/src/cosyvoice.rs` 16） |
| `cargo test -p nai-runtime-core --lib` | **81 passed / 0 failed**（新增 `sealed` 矩阵 1 条；此前 80） |
| `cargo test -p nai-llm-openai --lib` | **33 passed / 0 failed**（新增 `sealed_mode` 1 条；此前 32） |
| 引擎库 `cargo test -p nai-workbench-engine --lib` | **135 passed / 2 failed / 7 ignored**（较基线 +2；2 项 `native_*` 为缺 `NAI_AVATAR_PYTHON` 的既有环境边界）；`speech::` 过滤 39/0 |
| 引擎集成 | `narration` 7/0/7 ignored、`cosyvoice_audition` 0/0/6 ignored、`foundation` 25/0/10 ignored、`media_pipe` 1/0/1 ignored |
| `nai-studio --lib` / `nai-composer --lib` | 112/0、23/0 |
| `nai-workbench-host` 全包（带 `NAI_WORKBENCH_ENGINE` / `NAI_FOUNDATION_ENGINE` / `NAI_PUBLIC_OUTPUT_KEEPER`） | **40 passed / 0 failed / 36 ignored**（23 lib + 1 `audition` + 2 `engine` + 10 `foundation` + 3 `public_output` + 1 `review`；其中 `engine` 2 项直接拉起本轮重建的引擎二进制） |
| clippy | `-p nai-workbench-engine -p nai-runtime-core -p nai-llm-openai --all-targets -- -D warnings` 0 |
| 改动文件 rustfmt | 通过（7 文件） |
| 架构守卫 | 通过（38 命令 / 490 历史路径）；自测 **17/17** |
| 依赖边界 | `cargo xtask check-deps` 18 包通过 |
| 契约 + 平台矩阵 | `tests/contracts`（22 文件）**278/278**、`tests/platform` **23/23** |
| 文档链接 | `tests/contracts/doc-links.test.mjs` **22/22** |
| 34 ACC | `check-acceptance-registry` **3 passed / 1 blocked / 30 pending**（未改） |
| OpenSpec | **207 passed / 0 failed**（`--all --strict --no-interactive`） |
| 凭据扫描 | `cargo xtask check --secrets` 3,979 文件 0 诊断 |
| 前端门控 | `node scripts/frontend-gate.mjs` 通过 |
| `git diff --check` | 干净（含换行规范化） |

**未运行（不宣称通过）**：`cargo xtask test --suite contracts` 与 `schema --check`（本机缺 protoc 3.21.12）；`cargo xtask test --suite kernel`（`nai-contracts --test avatar_stream_contract` 缺 `NAI_AVATAR_PYTHON`）；`xtask test --suite hosts` 原样调用不注入引擎路径（补齐三个环境变量后全包 40/0，见上表）；验收 Python 套件；`p3-*` 真机；数字人端到端场次；CI 结果；真实 TTS 服务（本机 `127.0.0.1:50000` 与 `127.0.0.1:8000` 均无监听，无法测首包/整段）。

## 4. 结论与未做

- P3 入口收口落地：封存入口（试听封存、预准备资产、预热、预准备身份）不再被全局 `delivery` 偏好带着走，策略收敛到 `Delivery::sealed`/`Config::sealed_mode`/`speech::tts::sealed{,_observed}` 一处；实时入口不变。
- 当前两个 provider 下行为零变化（`STREAMING=false` 时 `auto`/`sentence` 在两侧都解析为句级；显式 `streaming` 仍在入口失败关闭）。
- 真实流式 provider 仍未接入，且不是纯代码工作：需要可用的增量 TTS 服务、`stream=true` 的 Rust 有界 HTTP 消费与首包/整段证据；在此之前不把 `audiocpp::STREAMING`/`qwen::STREAMING` 置真。
