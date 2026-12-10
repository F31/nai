## Why

ADR0195 选定的当前 TTS 部署是 Fun-CosyVoice3-0.5B Python 容器（multiparty `/inference_zero_shot`）。用户已把 127.0.0.1:50000 的实际服务换成 audiocpp（GGUF CosyVoice3 q8_0 C++ 服务，OpenAI 兼容 `/v1/audio/speech`，参考音频改为服务端 `default_voice_preset`），以释放主机内存/GPU 给 FlashHead 主线。工作台语音链路仍写死 cosyvoice multipart 协议：2026-12-08 run05 实测 `/inference_zero_shot` 返回 404 → `PROCESS_FAILED`，评论→审核→播报链路在 TTS 段断开。语音主链路必须切换到 audiocpp 才能恢复。

## What Changes

- `nai-runtime-core::tts` 新增 `audiocpp_local` profile：仅回环 `http://127.0.0.1|::1` + `/v1` 路径；语言白名单；model 非空；**voice 允许为空**，空值表示服务端默认 preset（`GET /v1/audio/voices` 当前为空表，任何非空 voice 拒绝）。
- 语音合成走 `adapters/llm-openai` 既有 OpenAI 兼容一次性客户端：JSON POST `/v1/audio/speech`，严格 RIFF 校验（24kHz/16bit/mono），`MAX_AUDIO_BYTES`/`MAX_SAMPLES` 上限、期限与取消传播不变。一次性结果按现有流式形状回调分块交付，播报/停止/插播语义在设备层不变。
- TTS 配置面：endpoint 改为 `http://127.0.0.1:50000/v1` 并携带 audiocpp 变体 `{model, voice, language}`；`reference_file`/`prompt_text` 退出配置面（克隆条件在服务端 preset 维护）。旧 cosyvoice multipart 配置文件拒绝解析，不提供迁移。
- cosyvoice multipart 客户端（`adapters/llm-openai/src/cosyvoice.rs`）及其夹具随派发移除一并删除；回滚方式为 git revert，历史报告只读。
- 健康检查由 `/inference_zero_shot` 探测改为 `GET /health`（离线/忙碌分类保持）；同场验收 harness 的 endpoint 覆盖同步为新配置形状。

## Impact

适用 V5.6.1 基线，沿用 tests/v561/registry.yaml。ACC-V561-TTS-01..04 保持 pending；本变更交付并实测后仅按证据登记，不预先升级。ADR 0209 记录本决策并取代 ADR0195 的协议条款（部署形态变化，其余单引擎/M0 约束不变）。qwen_local profile 语义不变。不新增第三方依赖（reqwest/serde_json 既有）。无数据库/表结构变化；无平台侧变化。
