## 协议证据（2026-12-08 实测，值已脱敏无关内容）

- `POST /v1/audio/speech` body `{"model":"cosyvoice3","input":"你好，这是数字人直播。","response_format":"wav"}` → 200，293804 字节，RIFF PCM 16bit mono 24000Hz（≈6.12s），墙钟 1.11s。
- body 附加 `"voice":""` 或 `"language":"chinese"` 均 200；`"voice":"default"` → 500 `CosyVoice3 requires reference audio`（未注册具名 speaker 时拒绝）。
- `GET /v1/audio/voices` → `{"voices":[]}`（空表：唯一可用声音是服务端 `default_voice_preset`）；`GET /health` → `{"status":"ok",...}`。
- 服务端配置 `/opt/audiocpp/config/cosyvoice3.json`：`default_voice_preset` 持有 `voice_ref`（与工作台现行参考音频同源）与 `reference_text`，zero_shot 克隆条件完全服务端化。

## 首声与资源对比（Amdahl 口径，先上限后实测）

- 旧 Python 容器实测 `first_pcm_ms=2363`（NAI_FIRST_PCM_TRACE），6 块/436800 样本总合成 13.45s；常驻 13.2GB 镜像 + CUDA/Python 运行时。
- audiocpp 一次性整句：6.12s 音频 1.11s 墙钟（RTF≈0.18）。≤256 字预算内最长文本按 RTF 线性外推约 2–5s，仍不劣于旧首 PCM；代价是放弃渐进流式播放（先合成后播）。
- 停止/取消语义：合成段由 `Operation` 取消传播（一次性请求可放弃下载），播放段由设备层既有 Stop 完成，`SOFTWARE_STOPPED` 分类不变；服务端不可取消时记录为客户端丢弃，不冒充服务端取消。

## 依赖方向与实现点

- `nai-runtime-core::tts`：`protocol()` 增 `"audiocpp_local"`；`validate_profile` 对该 profile 要求回环 host + `/v1` 路径 + 语言白名单（沿用 QWEN_LANGUAGES），返回 local=true。
- `adapters/llm-openai`：`tts.rs` 本地 profile 的 voice 非空校验对 `audiocpp_local` 放宽为空；`qwen.rs` 合成为该 profile 复用（`crate::tts::run`），`discover` 空 voices 表时仅校验 model 存在。cosyvoice.rs 的 multipart 客户端（stream/wait_idle/probe_health）全部删除；**偏差说明**：共享类型 `Config`/`QwenVoice`/`Summary` 保留在 cosyvoice.rs 作为单一宿主（避免约 20 个文件的纯类型迁移），模块名保留不代表旧协议存活。
- **tagged ProviderSpec（并入本轮，workbuddy 评审采纳项）**：`Config.provider: ProviderSpec` 为外部 tag 枚举（`{"provider":{"audiocpp":{...}}}` / `{"provider":{"qwen":{...}}}`），编译期互斥——并列 `Option` 的「两个都填时按派发顺序静默选一个」隐患在出生前消除；`reference_file`/`prompt_text` 字段从 `Config` 删除，旧形状配置在解析期即拒（`deny_unknown_fields` + 缺失 `provider`）。prepared_asset 的 identity 绑定整个 provider 变体序列化（不再哈希参考文件）。
- `apps/workbench-engine`：`v561_voice_preparation`/`v561_stream_audio`/`v561_audition_control` 的派发在 provider 为 audiocpp 变体时使用一次性合成，包装为流式形状回调（单次/分块交付 PCM，Summary 的 first_pcm_ms=一次性完成墙钟）。
- `apps/workbench-desktop`：`v561_tts_settings` Draft 改为 `endpoint` + `provider: Option<ProviderSpec>`（参考音频/prompt 字段与 PickReference 动作删除）；默认配置写入点（voice-only 与 live 两处）改为新形状。
- 验收 harness `v561_same_room_acceptance.rs`：覆盖 endpoint 改为写完整新配置（endpoint+audiocpp 变体+空 reference/prompt）。**拓扑修正（run06 实证）**：libtest 下 `current_exe()` 是测试二进制，嵌入试听子进程校验（`current_exe() == engine`）永不成立、`--private-audition-control` 被 libtest 拒绝 → `cfg(test)` 下 `voice_output` 改读 `NAI_SAME_ROOM_PROGRAMS` 目录的真实 `nai-v561-audition-control`/`nai-v561-stream-audio-output`（`new_private_trial`，生产同款非嵌入拓扑）；每阶段评论等待 150s→600s（操作员协调实测过短）。

## 验证命令

- `cargo test -p nai-runtime-core -p nai-llm-openai`（profile 校验/一次性解码/取消）。
- Windows：`cargo test --manifest-path apps\workbench-desktop\Cargo.toml --offline --bin nai-v561-voice-workbench`（设置页/桥/收件回归）。
- `cargo test -p nai-workbench-engine -p nai-workbench-host`（派发/试听/回执，桩服务器按 `/v1/audio/speech` 形状）。
- 实机：`--ignored v561_same_room_acceptance::real_same_room_voice_receipt_and_stop`（两条评论，需预建 NAI_SAME_ROOM_ROOT，并设 NAI_SAME_ROOM_PROGRAMS 指向含 `nai-v561-audition-control`/`nai-v561-stream-audio-output` 的构建输出目录）。

## 环境边界

- audiocpp 为用户部署的 WSL 服务（`/opt/audiocpp`，`start-cosyvoice3.sh`），端口 50000；WSL localhostForwarding 提供 Windows 回环可达。模型权重 `/root/models/audio-cpp/CosyVoice3-GGUF/cosyvoice3-q8_0.gguf` 的许可/指纹不在本变更核验范围。
- 旧 Python 容器 cosyvoice3-api 退出后不再属于主线部署；其报告只读。
- GPU/显存归 audiocpp 自身管理；本变更不承诺与 FlashHead 同机共存的长稳证据（属 HEAD 组验收）。
