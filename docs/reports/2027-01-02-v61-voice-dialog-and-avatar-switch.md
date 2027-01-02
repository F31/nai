# V6.1 工作台安全控制下沉、语音对话与数字人切换提速（2027-01-02）

## 背景与需求

本轮按操作员三条要求继续打磨工作台：

1. **右上角的静音、接管、结束按钮移除**；舞台下方的**扬声器图标**可静音与恢复；点**左侧麦克风图标**可开启/关闭麦克风，开启时**可以与数字人对话**（要求调用语音对话功能，若不能闭环则参考业界方案实现）。
2. **切换数字人时弹出很多次命令行窗口**，需优化：不显示命令行弹窗，可考虑「正在加载」提示；在「没有宽高比」的情况下提供更高效的加载方式。
3. （追加）舞台右下角的 16:9 / 9:16 **比例切换按钮不显示文字，只显示一个切换图标**（参考业界最佳实现）。

## 实施

### 一、安全控制下沉到舞台

- `ui/night/shell.tsx`：顶栏 `headtools` 移除「恢复自动 / 静音 / 接管 / 结束」整组 `<div className="row safety" role="group" aria-label="安全控制">` 与前置分隔线；`体验指南` 文案改为指向舞台下方图标；通知中心「安全闭锁」说明同步调整。`aria-label="安全控制"` 迁移到舞台 `.rightops` 组，安全键 `Alt+M` 保留在 `session.tsx`。
- `ui/night/live.tsx` 的 `.rightops`（`role="group" aria-label="安全控制"`）：
  - 扬声器按钮 `mutedNow ? applySafety('resume') : applySafety('mute')`，静音后图标切 `mute`、`aria-label="恢复声音"`，恢复后回到 `sound` / `静音`；接管状态下同样由扬声器恢复自动。
  - 保留文字「插播」入口（`aria-label="文字插播"`）打开既有问答弹层；新增麦克风按钮（`aria-label="开启麦克风"`，文案「语音提问」）用于开/关麦克风。
- `ui/night/session.tsx`：`applySafety` 的静音/接管回执文案改指向舞台扬声器，未知回执文案去掉「结束」入口；静音/接管（非 resume）时调用 `cancelMicRecording()`；`live_stop` 与组件卸载时取消在途录音。`applySafetyEnd` 仍保留供既有流程调用，但顶栏不再暴露。

### 二、语音对话：级联式 pipeline（VAD 边界 → ASR → LLM → TTS）

采用业界通行的**级联语音对话**形态（麦克风分段录音 → Whisper 兼容转写 → 文本问题进入既有 `controller.ask` / LLM 回答 → TTS 播报后回到原稿游标），对应 OpenAI 公布的 cascaded speech pipeline（VAD→ASR→LLM→TTS）。用户提及的「OpenAI Skydive / DeskDive」未检索到对应的公开官方项目，故未引用其具体接口，只按可核实的级联形态实现，避免编造 API。

- **录音**（复用既有命令，不新增命令/权限）：`commands/runtime.rs` 的 `VoiceRecordAction` 扩展 `AskStart` / `AskStop` / `AskCancel`。
  - `AskStart` 检查 `TRIAL_ACTIVE`、`LIVE_VOICE_ACTIVE`（`voice_mode`/`voice_busy`/`narration`）、录音槽占用，然后 `voice_recorder::start_default()`；不自动开始。
  - `AskStop` 取槽停止，返回 `{duration_ms, overflowed, audio}`，**不落盘**（与声音克隆 `Stop` 写 `cache/voice-recording.wav` 区分）；`AskCancel` 丢弃在途录音。
  - `workbench.rs::live_stop` 释放录音槽，防止结束后残留采集。
- **转写适配器**：新增 `adapters/llm-openai/src/transcribe.rs`（`lib.rs` 注册），以手工构造 `multipart/form-data` 请求 `POST {base_url}/audio/transcriptions`（`model=whisper-1`、`response_format=json`、`file=question.wav`），因工作区未启用 reqwest 的 `multipart` feature，故不新增依赖。约束：音频 ≤ 2 MiB、RIFF/WAVE 头校验、超参数上限 15 s、`redirect none`、无自动重试、密钥 `Zeroizing` 且不进错误与日志、回环/代理走既有 `endpoint`/`validate_proxy`。
- **门面与桌面接线**：`nai-workbench-host::llm_provider` 再导出 `transcribe`/`TranscribeRequest`/`AUDIO_MAX_BYTES`；`faq/semantic.rs::Config::transcribe()` 复用激活文本模型的 `base_url`、凭据（解封或 `keyring:`）、代理与 `deadline_ms`；新增 `transcribe_error` 分类（`HTTP_401/403→LLM_AUTH_FAILED`、`402→LLM_PAYMENT_REQUIRED`、`404/405/501→VOICE_TRANSCRIBE_UNAVAILABLE`、`400/413/415/422→VOICE_TRANSCRIBE_REJECTED`、`429→LLM_RATE_LIMITED`、空文本→`VOICE_TRANSCRIBE_EMPTY`、超时→`LLM_TIMEOUT`）。
- **提问入口**：`workbench.rs::live_ask` 增加可选 `audio: Option<String>`（base64 16 kHz mono WAV）。有音频时先 `spawn_blocking(transcribe_clip)` 转写，转写文本作为问题走**既有** `live_action` → `controller.ask`，成功后返回转写文本；转写失败或空白不入队、不打断播报。无音频时行为完全不变（文字问答、已确认 FAQ 分支保持）。`commands/runtime.rs::transcribe_clip` 先校验 base64 长度/魔数再解码，避免畸形输入触发网络。
- **前端流程**：`session.tsx` 新增 `micRecording`/`micBusy`/`micNotice`/`micAlert`/`toggleMic` 与 `canAskRef`/`micStopRef`；`startMic` 在 `canAsk`（播报已备内容中）为假时给出可解释提示；`TIMING.voiceAskLimit`（20 s）自动收尾；`stopMic` 结束录音 → `voiceAsk` 调 `live_ask { audio }` → 转写文本回填 `#question`、显示「已识别：…」并记录日志。`live.tsx` 麦克风按钮 `on/off` 态与 `.micNotice` 提示；`api.ts` / `core.tsx` 补齐 `VOICE_*`、`LLM_*` 错误文案。
- **命令面约束**：39 条命令、`permissions/workbench.toml` 4 组权限、OpenSpec 与 34 项 ACC 均未改；仅把 `schemas/workbench/commands.json` 中 `voice_record.ui` 增加 `ui/night/live.tsx`、`live_ask.ui` 保持不变（调用文件未变），守卫 `uiDeclarationErrors` 零漂移。

### 三、切换数字人：隐藏控制台窗口 + 加载提示 + 更高效的探测

- `src/bin/setup.rs`：
  - `probe()` 改为 `probe_layers()`：每个候选 Python **只启动 1 个解释器进程**（原为 wire/runtime/accelerator 三次），由脚本一次性打印 `111` 形式的三层判定；`stdin(null)`、`stderr(null)`、`stdout(piped)`。
  - Windows 下加 `creation_flags(0x08000000)`（CREATE_NO_WINDOW）——`python.exe` 是控制台子系统程序，这是切换肖像时反复闪出命令行窗口的根因；`env_clear` 透传少量变量的隔离语义不变。
  - `resolve_executable()` 增加**进程内成功结果缓存**（`OnceLock<Mutex<HashMap<key, PathBuf>>>`，key 由 root、env 覆盖、候选列表、探测脚本、PATH 组成），命中且文件仍存在时直接返回；失败不缓存以便环境修复后自愈。`default_config_for_portrait` / `blocker` / `activate` 反复调用 `worker_runtime` 时不再重复探测。
- `scripts/avatar_windows_compiler.py`：`vswhere` 回退路径的 `subprocess.run` 补 `creationflags=CREATE_NO_WINDOW`（`_local_installations` 注册表分支失败时也不闪窗）；`flashhead_rust_transport.py` 已有该标志。
- `session.tsx` 新增 `visualPending`：切肖像/应用配置时置「正在切换数字人…」；`live.tsx` 舞台叠加 `.stageLoading`（转圈 + 「正在加载数字人资源，请稍候…」，`prefers-reduced-motion` 降级），`visualBusy` 时禁用切换箭头与比例按钮；弹层内也显示进行中提示。
- 「没有宽高比的情况下更高效」按**不重复探测/不重复激活**落地：切换肖像与无预置比例变化都不再触发多次解释器启动，比例切换（`set_output_ratio`）走同一缓存；E2E 中「1 次比例切换 + 2 次数字人切换」全程只产生 1 行 `[avatar-probe]`。

### 四、比例切换按钮改为纯图标（业界最佳实现）

- `ui.tsx` 新增 `ratioWide`（横框 + 双向箭头）/ `ratioTall`（竖框 + 双向箭头）两个路径：**图标形状反映当前比例，箭头表示可切换**，符合视频平台「icon reflects current state, tooltip states the action」的通行做法。
- `live.tsx` 的 `.ratioBtn` 移除 `<b>16:9</b>` 与 `<span>适应电脑或电视</span>`，只渲染 `<Icon>`；新增 `data-ratio` 状态属性；完整信息保留在 `aria-label` / `title`（`当前 16:9（适应电脑或电视），点击切换为 9:16（适应手机）`），可访问性与可发现性不丢失。
- `panels.css` 将胶囊文字按钮改为紧凑方形图标按钮，删除 `b`/`span` 及窄屏隐藏文字的旧规则；hover、disabled、竖屏与窄容器尺寸沿用 `.meta .plain` 体系。

## 门控与验证

| 项目 | 结果 |
|---|---|
| 前端门控 `frontend-gate.mjs`（tsc + vite 4 步） | 通过 |
| `cargo test -p nai-llm-openai --lib --locked` | **46/0/0**（新增 13 项转写/multipart/错误码单测） |
| `cargo test -p nai-workbench-desktop --locked` | **86/0/6**（新增 `speech_transcription_maps_gateway_failures_and_rejects_empty_audio`） |
| `cargo test -p nai-workbench-engine --lib --locked`（本轮未改引擎，复核基线） | **150/0/7** |
| `cargo clippy`（llm-openai / workbench-host lib / desktop bins，`-D warnings`） | 0 |
| `workbench-commands.mjs --check` / `check-workbench-architecture.mjs` | 39 条命令、4 组权限零漂移；守卫通过（前端字面量 38；桌面适配器直连例外 0） |
| `node --test tests/acceptance/*.test.cjs` | **84/0/0**（`live-workbench-ui`、`standby-stop-ui` 断言随顶栏迁移更新） |
| `cargo fmt --check` | 仅 2 处**既有**历史差异（`adapters/audio-cpal`），本轮新增行零重叠 |
| 隔离数据根真机 CDP 端到端（`target-windows/tmp/voice-switch-e2e`） | **15/15** |

E2E 关键证据：顶栏无安全控制组与静音/接管/结束；舞台 `.rightops` 有麦克风与扬声器；点击扬声器 `live_inbox.status.muted` 由 `false→true→false` 且回执文案正确；畸形音频被 `VOICE_AUDIO_INVALID` 拦在网络之前；比例按钮为空文本 + SVG 图标、tooltip 完整、点击后 `data-ratio` 与舞台 `data-ratio` 同为 `9:16` 且图标切为 `ratioTall`；两次切肖像均出现「正在切换数字人…」并改变选中肖像（3.3 s → 0.33 s）；全流程 `[avatar-probe]` 仅 1 行。

## 遗留与待验证（如实记录，未伪造通过）

- **语音转写端到端未闭环**：E2E 用真实语音片段（`target-windows/audio-check-1.wav`，101,804 字节）调用 `live_ask { audio }` 返回 `VOICE_TRANSCRIBE_UNAVAILABLE`。该码由适配器的 `HTTP_404/405/501` 映射而来，说明当前激活网关 `https://apihub.agnes-ai.com/v1` 未开放 `/audio/transcriptions`（`whisper-1`）；凭据解封、请求构造、代理与错误分类链路均已真实执行并给出确定错误码，但**没有得到转写文本**，因此无法在这里宣称「可与数字人语音对话」已端到端通过。需服务方开放转写端点（或配置支持该端点的兼容网关 / 本地 ASR 运行时）后复测；本机 Python 环境无 whisper/faster-whisper/sherpa/vosk 等运行时。
- 「播放已备内容中」是既有 `controller.ask` 的准入条件（引擎 `REPLY_NOT_AVAILABLE`），因此麦克风在该状态前给出明确提示；空闲态自由对话仍受引擎问答游标约束，未在本轮改动引擎。
- 未观测到命令行窗口这一项以代码证据（`creation_flags`、单进程探测、Python `vswhere` 补标志）+ 进程探测日志计数 + 切换耗时与加载提示 DOM 断言组合验证，CDP 本身无法直接断言桌面窗口显隐。
- 操作员侧遗留不变：30 分钟混合场、TTS-02 听感、OBS 推流、账户 500；ACC 保持 **3 passed / 1 blocked / 30 pending**。

## 结论

需求 1、2 的代码实施、门控与真机验证已完成；需求 3（比例图标化）本轮补齐并纳入同一 E2E。命令名、权限表、protobuf、OpenSpec 与 34 项 ACC 均未改动。唯一未闭环的是**服务端转写能力缺失导致的语音对话端到端**，已按实际错误码登记为待验证项。
