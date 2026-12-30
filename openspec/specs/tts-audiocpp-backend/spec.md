# tts-audiocpp-backend Specification

## Purpose
为 V5.6.1 基线的本地语音主链路提供 audiocpp（OpenAI 兼容 `/v1/audio/speech`）后端：以 `audiocpp_local` 服务端档案校验约束回环端点、模型、语言与 voice；一次性合成严格校验 RIFF WAVE PCM16 单声道 24000Hz、上限、期限与取消；语音预热、直播播报与试听统一派发到该 profile 并退役 cosyvoice multipart 旧协议（旧配置解析期拒绝，不提供迁移层）；协议与派发只由桩服务器与回环实测验证，正式 ACC 登记必须以 audiocpp 实机合成与设备回执证据为准。

## Requirements

### Requirement: audiocpp_local 服务端档案校验

TTS 配置 SHALL 通过 `audiocpp_local` profile 选择本地 OpenAI 兼容语音服务。endpoint MUST 为 `http://127.0.0.1` 或 `http://[::1]` 回环地址且路径为 `/v1`；model MUST 非空且不超过 128 字符、无控制字符；language MUST 在既有 QWEN_LANGUAGES 白名单内；voice 允许为空，空值表示服务端默认 voice preset。非空 voice MUST 在 `GET /v1/audio/voices` 返回表中注册；当前空表下任何非空 voice MUST 拒绝。

#### Scenario: 非回环或错误路径拒绝

- **WHEN** endpoint 为远程地址、非 http 方案或路径不是 `/v1`
- **THEN** 配置校验 SHALL 拒绝且不发起任何合成请求。

#### Scenario: 空 voice 采用服务端默认 preset

- **WHEN** 配置的 voice 为空且服务在线
- **THEN** 合成请求 SHALL 携带空 voice，由服务端 `default_voice_preset` 提供克隆条件；NAI SHALL 不合成请求级参考音频或 prompt_text。

#### Scenario: 空 voices 表下非空 voice 拒绝

- **WHEN** `GET /v1/audio/voices` 返回空表而配置携带非空 voice
- **THEN** 健康/保存校验 SHALL 拒绝并报告声音未注册。

### Requirement: 一次性合成与严格格式校验

语音合成 SHALL 使用 JSON POST `/v1/audio/speech`，响应 MUST 为 RIFF WAVE：PCM 16bit、单声道、24000Hz，且 RIFF 长度字段与实体一致。音频 MUST 不超过 `MAX_AUDIO_BYTES` 与配置 `max_samples`；期限、取消与单飞沿既有 `Operation` 传播。一次性结果 SHALL 按流式形状回调分块交付给播报链路，播放、插播与归位语义不变。

#### Scenario: 非合规响应拒绝

- **WHEN** 响应不是合法 RIFF、采样率/位深/声道不符或超过上限
- **THEN** SHALL 以协议错误拒绝，不交付任何样本给设备。

#### Scenario: 取消优先于网络与设备

- **WHEN** 下载或播放期间收到停止
- **THEN** SHALL 放弃未完成下载并停止设备输出；服务端不可取消时记录为客户端丢弃，不冒充服务端取消。

### Requirement: 语音主链路派发与旧协议退役

provider 为 audiocpp 变体时，备播预热、直播播报与试听 SHALL 使用该 profile 的一次性合成。cosyvoice multipart `/inference_zero_shot` 客户端 SHALL 从主线移除；`provider` 为外部 tag 枚举（`audiocpp`/`qwen` 互斥），旧形状配置文件 SHALL 拒绝解析，不提供迁移层。

#### Scenario: 旧配置文件拒绝

- **WHEN** 数据根中存在仅含 `endpoint:/inference_zero_shot`+`reference_file`+`prompt_text` 或缺失 `provider` 的 TTS 配置
- **THEN** SHALL 在解析期以配置无效拒绝，不静默回退到旧协议。

#### Scenario: 健康检查分类保持

- **WHEN** `GET /health` 不可达或返回非 ok
- **THEN** SHALL 报告离线类错误；服务忙碌时的后续合成按既有单飞/排空规则处理。

### Requirement: 实机证据边界

协议与派发的工程验证 SHALL 使用桩服务器与回环实测；正式 ACC 登记 SHALL 要求 audiocpp 实机合成与设备回执证据。模拟桩不授予 ACC-V561-TTS-01..04 通过。

#### Scenario: 桩服务器不冒充实机

- **WHEN** 集成测试使用本机桩 `/v1/audio/speech` 返回固定 WAV
- **THEN** 测试 SHALL 只断言协议/校验/派发行为，不登记任何 ACC 证据。
