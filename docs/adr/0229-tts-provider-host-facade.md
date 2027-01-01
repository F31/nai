# ADR 0229：S2 第二块摘除——TTS 设置与音色探测进 host `tts_provider` 门面

- 日期：2027-01-01
- 状态：已采纳
- 关系：继续 [ADR 0228](0228-voice-recorder-host-facade.md) 的例外清单摘除；沿用 [ADR 0227](0227-desktop-adapter-redline.md) 的红线与只减不增清单

## 背景

例外清单 9 文件 41 处中，`nai_llm_openai` 占 35 处，分布为：TTS 设置（`tts_settings`，15 处，另有 2 处在同文件测试里）、setup 解析（3 处）、voice_library 的 audiocpp 探测（2 处）、FAQ 语义检索（13 处）。本簇（前 22 处）的用法分两类：

1. **serde 数据类型**：`cosyvoice::{Config, ProviderSpec}`——桌面在 `Draft`/`Catalog` 里反序列化、模式匹配、取字段、再序列化写回设置存储；引擎读同一 JSON schema。这些形状是与引擎共享的持久化 schema，不应镜像复制（会漂移）。
2. **活体 HTTP 探测**：`qwen::discover`、`audiocpp::{health, list_voices}` 与内层 `QwenVoice`/`AudiocppVoice` 的 `.config()`/`.check()`——桌面目前逐 provider 手写分派。

## 决策

1. **host 新增 `tts_provider` 门面**：
   - `pub use cosyvoice::{Config, ProviderSpec}`：数据类型原样再导出——单一 schema 来源，桌面与引擎读同一 serde 定义，无镜像漂移。
   - 封装全部探测：`validate(endpoint, deadline, provider)`（不触网的规格校验）、`list_voices(endpoint, Option<&ProviderSpec>)`（逐 provider 分派 + discover/list_voices）、`check(endpoint, deadline, Option<&ProviderSpec>)`（先 validate 后活体检查）、`audiocpp_health`/`audiocpp_voices`（voice_library 重启轮询）、`check_config(&Config)`（setup 用，返回适配器 `WorkbenchError` 让调用方映射 setup 码）。
   - 错误字符串逐字保留命令面既有代码：`TTS_CONFIG_INCOMPLETE`/`TTS_CONFIG_INVALID`/`TTS_QWEN_CHECK_FAILED`/`TTS_AUDIOCPP_CHECK_FAILED`；`Result<_, &'static str>` 由桌面逐字转发，探测顺序与错误优先级不变。
2. **桌面替换**：`tts_settings` 的类型路径全部改 `nai_workbench_host::tts_provider::ProviderSpec`，`Draft::{config, health, list_voices}` 三个方法体改调门面（含 `#[cfg(test)]` 的 5 条离线用例路径）；`setup.rs` 改 `tts_provider::Config` + `check_config`（`SETUP_TTS_*` 映射不变）；`voice_library` 轮询改 `audiocpp_health`/`audiocpp_voices`。
3. **例外清单收紧**：`tts_settings/mod.rs` 与 `setup.rs` 摘出（9 → 7 文件，41 → 19 处）；`voice_library/mod.rs` 是双违规文件（llm 2 处已摘、sqlite 仍在），保留在册。
4. **FAQ 语义留待下一块**：`faq/semantic.rs` 13 处（LLM 运行 + 凭据保险库）是独立簇，另轮推进。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| 把 `Config`/`ProviderSpec` 迁入 `nai-runtime-core` 再让适配器引用 | 跨引擎/适配器的大搬迁，超出 S2「桌面去直连」的范围；数据类型经 host 再导出已切断桌面源码对适配器的命名 |
| host 自有镜像 struct + 双向转换 | 与引擎共享 schema 的类型做镜像必漂移，序列化行为可能分叉 |
| 探测函数留在桌面、只 re-export 子模块 | 等于给桌面开了适配器后门，红线名存实亡 |

## 后果

- 桌面源码对 `nai_llm_openai` 的引用从 35 降到 13（仅 FAQ 语义簇）；例外清单 7 文件 19 处（`nai_llm_openai` 13 / `nai_foundation_sqlite` 6）。
- host 增 `nai-llm-openai` 依赖与 `tts_provider` 模块；TTS 设置编辑、探测、setup 检查、voice_library 轮询的对外行为（命令面、错误码、JSON 形状、探测顺序）全部不变；tts_settings 的 5 条离线单测经门面逐字通过。
- 数据类型再导出意味着 host 与适配器同生命周期演进；若未来类型迁往更底层 crate，再导出点单处可改。
