# 2027-01-02 V6.1 模型配置新增「ASR 语音识别」页签（P0-A 落地）

## 需求

模型配置页新增 ASR 语音模型页签，可配置语音转文本模型参数（语音闭环方案 P0-A：ASR 配置解耦）。

## 实现

- **后端新模块 `apps/workbench-desktop/src/bin/asr_settings.rs`**：与 LLM 文本模型目录（`faq/semantic.rs`）同构但相互独立——`Config { base_url, model, deadline_ms, api_key_ref?, credential_cipher? }`（`deny_unknown_fields`）、`Settings` 动作（read/save/activate/check/test_model）、`Catalog`（上限 8、名称规则同文本模型、`view()` 永不暴露凭据材料）。凭据沿用 `llm::vault::seal_model_key/open_model_key` 与 Windows 凭据库；校验：拒绝 `/chat/completions` **与 `/audio/transcriptions`** 后缀（防止拼接出双重端点）、deadline 3000–15000 ms（转写适配器硬上限 15 s，超限会被 `InvalidArgument` 打回）。`transcribe()` 走同一 `llm::transcribe` multipart 通道（自有 base_url/model/凭据/代理，无重试）；`test_model()` 发送 0.5 s 16 kHz 静音 WAV 探测真实端点，空转写视为成功。
- **转写链路解耦**：`runtime::transcribe_clip` 改为「优先 ASR 配置 → 未保存任何 ASR 条目时回退文本模型网关（固定 whisper-1）」，既有行为保持不变；`active_asr_model`/`asr_model_state` 镜像文本模型读取路径。
- **持久化**：`WorkbenchSetting::AsrModels => "workbench.asr_models"`（storage-sqlite 新枚举项），与文本/语音模型同走 `setting_state/persist_setting_state` 乐观并发（`MODEL_SETTINGS_CHANGED` 防他窗覆盖）。
- **命令面**：新增第 40 条命令 `asr_settings`（domain=settings，permission=allow-voice-control），`commands.json` 登记于 `semantic_settings` 之后、`workbench.toml` 经 `node scripts/workbench-commands.mjs --write` 同步、`workbench.rs` 注册 handler；UI 侧 `api.ts COMMANDS` 同名登记。
- **前端**：`panels-settings.tsx` 新增 `AsrSettings` 卡片（已保存模型选择/设为默认、服务预设：自定义 + OpenAI Whisper、显示名称、服务地址、模型名称、API Key、检查凭据/测试语音转写/保存），`ASR_*` 错误码本地化文案表；`pages-ops.tsx` `MODEL_TABS` 插入 `['asr', 'ASR 语音识别']`（位于 TTS 与 LLM 之间）。

## 门控

- 桌面 `cargo test`：96 passed / 0 failed / 7 ignored（新增 ASR 模块 8 项单测：校验、目录保存/激活/重名、view 脱敏、转写音频边界、错误码映射、probe WAV 结构、环回服务器三态探测——离线 `LLM_REQUEST_FAILED`/404→`VOICE_TRANSCRIBE_UNAVAILABLE`/200 空转写→Ok）。
- `nai-foundation-sqlite`：212 passed / 1 failed（`rejects_symlink_escape_when_parent_exists` 因 Windows 符号链接特权缺失（Os error 1314）环境性失败，与本次改动无关）。
- clippy 0 警告、fmt 全绿；验收测试 81 pass / 0 fail / 3 skip（`task-routing-settings-ui` 新增 ASR 页签断言）；前端门控通过（vite 构建产物已更新）；架构守卫通过：命令目录 40 条（注册 40 / manifest 40 / 授权 40 / 前端字面量 39）。
- exe 已重编：`target-windows/build/debug/nai-workbench.exe`（含前端新 bundle）。

## 后续

- P1：电平 VAD 自动断句（复用 `voice_record level` 数据面，≥900 ms 静音自动提问）。
- P2 半双工门控 + 打断；P3 连续多轮对话。
- whisper.cpp 本地兜底（P0-B）如需完全离线再评估。
