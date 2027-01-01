# 报告：S2 第二块摘除——TTS 设置与音色探测进 host `tts_provider` 门面（2027-01-01）

对应 [ADR 0229](../adr/0229-tts-provider-host-facade.md)。执行 ADR 0228 之后例外清单的第二块摘除。

## 实施

- `crates/nai-workbench-host/src/tts_provider.rs`（新增约 85 行）：
  - `pub use nai_llm_openai::cosyvoice::{Config, ProviderSpec}`——与引擎共享的 serde schema 单一来源，无镜像漂移；
  - 探测封装：`validate`（不触网规格校验）、`list_voices`（Qwen→`discover`、Audiocpp→`list_voices`，先 `.config()` 校验）、`check`（先 validate 后活体检查）、`audiocpp_health`/`audiocpp_voices`（voice_library 重启轮询）、`check_config(&Config) -> Result<(), WorkbenchError>`（setup 用）；
  - 错误码逐字保留：`TTS_CONFIG_INCOMPLETE`/`TTS_CONFIG_INVALID`/`TTS_QWEN_CHECK_FAILED`/`TTS_AUDIOCPP_CHECK_FAILED`。
- 桌面：`tts_settings/mod.rs`（15 处类型路径 + `config`/`health`/`list_voices` 方法体，含测试路径）、`setup.rs`（`Config` 解析 + `check_config`，`SETUP_TTS_*` 映射不变）、`voice_library/mod.rs`（轮询改门面）。
- 守卫：`tts_settings/mod.rs`、`setup.rs` 摘出例外清单（9 → 7 文件）；红线测试冻结值 9 → 7。

## 库存变化

| 指标 | 摘除前 | 摘除后 |
|---|---|---|
| 例外文件 | 9 | **7**（摘出 `tts_settings/mod.rs`、`setup.rs`；`voice_library` 双违规保留） |
| 桌面引用总数 | 41 | **19**（`nai_llm_openai` 35 → **13**（仅 FAQ 语义），`nai_foundation_sqlite` 6，`nai_audio_cpal` 0） |

## 门控读数

| 门控 | 读数 |
|---|---|
| host 编译 + `--lib` | 23/0 |
| 桌面 `cargo check` / 单测 | 通过 / **79/0/6**（tts_settings 的 5 条离线错误码用例经门面逐字通过） |
| clippy（host/桌面全目标 `-D warnings`） | 0 |
| 改动文件 rustfmt | 通过 |
| 架构守卫 | 通过（38 命令 / 例外 **7** / 490 历史路径） |
| 红线自测 | 20/20 |
| 依赖边界 | 18 包 |
| 契约 / 平台 | 278/278、23/23 |
| ACC | `3 passed / 1 blocked / 30 pending` 未改 |
| OpenSpec | 207/0 |
| 凭据扫描 | 3,995 文件 0 诊断 |
| `git diff --check` | 干净 |

两份 `Cargo.lock` 同步（根 lock 增 host→llm-openai 边）。

## 残余与未运行

- 残余：例外清单 7 文件 19 处——`faq/semantic.rs` 13 处（LLM 运行 + 凭据保险库，下一块）与 `nai_foundation_sqlite` 6 处（端口化单独记账）；双 lock 未合并；ADR 0226 的真实机器 warmup 场次、ADR 0225 的慢速工况复采仍遗留。
- 未运行：对真实 TTS 服务的设置探测（本轮改的是传输路径包装，tts_settings 离线用例覆盖错误码与顺序；本机 50004/8080 服务可用但桌面命令未真机点按）、`xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）、验收 Python、`p3-*` 真机、数字人端到端、CI。

## 下一步

`faq/semantic.rs` 的 13 处（LLM 运行 + 凭据保险库 → host 门面），摘出后清单剩 sqlite 6 处；随后 `nai_foundation_sqlite` 端口设计与单 lock 合并。
