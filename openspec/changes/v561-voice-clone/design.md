## 技术选择

- **音色注册走服务端预设，不走请求级参考音频**：ADR 0209 已禁止 audiocpp profile 的
  请求级 `voice_ref`/`prompt_text`，本轮不变。克隆 = 把参考音频注册为服务端具名预设，
  请求只携带预设名。预设与请求分离，便于审计与撤销。
- **音色库由 NAI 拥有**：`<数据根>/voice-library/<id>/`（reference.wav + voice.json 元数据：
  名称、来源 upload/record、参考文本、SHA256、时长、权属确认时间）。audiocpp 配置中的
  `voice_presets` 只是库的投影；库是事实来源。
- **配置合并 + 受控重启**：audiocpp 的 `voice_presets` 挂在 `models[]` 各模型下、启动时读取
  （已实证：改配置须重启）。目标模型取当前默认 TTS 配置的 audiocpp model（单模型配置可省略）。
  操作员在设置中提供 audiocpp 配置文件路径与重启命令（可选）；NAI 合并预设（保留其它键）、
  执行重启命令并轮询 `/health` + `/v1/audio/voices` 直到恢复。未配置管理信息时，NAI 只入库
  并给出手工注册指引，状态标「待重启」，绝不谎报已生效。
- **WAV 手工读写**：参考音频要求 WAV（PCM）；解析 RIFF 头校验编码/采样率/时长，
  写出为 16-bit PCM。不引入 hound/symphonia 等新依赖。
- **录制走 audio-cpal**：新增有界录制（最长 60 秒，16kHz 单声道 WAV 落盘），
  与 microphone.rs 的实时 relay（设计上不落盘）分开，是新消费者而非改动既有路由。
  设备缺失/占用如实报错。
- **预设名映射**：服务端预设名限 `[a-z0-9-]` 安全子集（由库 id 生成），中文显示名只存
  NAI 库元数据，不进服务端配置。

## 依赖方向

workbench-desktop（命令/UI） → adapters/audio-cpal（录制） 与 adapters/llm-openai
（voices 探测，已有）；audiocpp 配置仅通过操作员显式提供的路径写入。不反向依赖引擎会话。

## 验证命令

- `cargo test -p nai-audio-cpal --offline`（录制单元）
- `cargo test --manifest-path apps\workbench-desktop\Cargo.toml --offline --bin nai-v561-voice-workbench -- --test-threads=1`（Windows 串行）
- `node scripts\build-v561-voice.mjs`（前端）
- 实机：上传一条授权音频 → 注册 → 重启 → 下拉出现 → 合成冒烟；录制 → 保存 → 注册同链。

## 环境边界

- audiocpp 当前运行于本机（开发环境 /opt/audiocpp）；Windows 生产包的 audiocpp 部署
  不在本变更内，管理命令按本机实际配置。
- 上传/录制的是声音素材，权属确认不免除操作员的法律责任；UI 文案如实说明。
