# ADR 0209：正式 TTS 后端改为 audiocpp（GGUF CosyVoice3）

日期：2026-12-08。状态：Accepted，依据用户「把 audiocpp 作为正式 TTS 后端」的明确指令。取代 ADR0195 中的协议条款（"接入协议以实际服务探测为准，不是 Qwen 的 /v1/audio/speech"）：127.0.0.1:50000 当前实际服务即 OpenAI 兼容 `/v1/audio/speech`，协议选择随之确定。ADR0195 的其余约束（单视觉引擎/独立媒体进程/M0）不变。

## 决策

- 正式本地 TTS 部署为 audiocpp C++ 服务（`/opt/audiocpp`，GGUF `cosyvoice3-q8_0`，CUDA），OpenAI 兼容 `POST /v1/audio/speech`，一次性 WAV 响应（实测 RIFF PCM 16bit mono 24kHz）。Fun-CosyVoice3-0.5B Python 容器退出主线部署，其 multipart `/inference_zero_shot` 客户端从主线移除，不保留兼容层；回滚方式为 git revert。
- 语音克隆条件服务端化：audiocpp `default_voice_preset` 持有与工作台现行参考音频同源的 `voice_ref` 与 `reference_text`；NAI 配置面不再上传 reference_file/prompt_text。voice 为空=默认 preset；空 voices 表下拒绝任何非空 voice。
- 协议新增 `audiocpp_local` profile（`nai-runtime-core::tts`）：回环 `/v1` 边界、语言白名单、model 非空。一次性合成替代流式渐进播放；停止/取消语义在设备层不变，服务端不可取消记录为客户端丢弃。
- 动机：用户指令 + 释放主机内存/GPU（旧容器 13.2GB 镜像与 CUDA/Python 常驻；实测 first_pcm_ms=2363、6 块 13.45s）。实测对比：audiocpp 6.12s 整句 1.11s 墙钟（RTF≈0.18），首声延迟在 ≤256 字预算内不劣于旧首 PCM。资源与 FlashHead 共存的长稳证据不在本决策范围。

## 边界

- ACC-V561-TTS-01..04 保持 pending，按 OpenSpec `v561-tts-audiocpp-backend` 实测证据另行登记；本 ADR 不授予任何验收通过。
- audiocpp 服务本体由用户部署维护；其模型权重许可/指纹不在本次核验。健康检查为 `GET /health`。
- qwen_local profile 语义不变；Qwen 移除结论不变（ADR0195）。
