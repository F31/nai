# V6.1 工作台语音交互 UI 调整与语音对话闭环方案（2027-01-02）

## 背景与需求

操作员提出三项：

1. 移除工作台「插播」按钮；
2. 麦克风按钮去掉「语音提问」文字；麦克风开启时原位置显示麦克风电平；点麦克风图标做开启/关闭切换，图标同步变化；
3. 用户与数字人语音沟通的前后端闭环尚未完整，结合当前代码分析并给出完整闭环方案。

## 实施

### 1. 移除「插播」按钮

`live.tsx` 舞台下方操作组删除「文字插播」按钮（`setModal('insert')` 的唯一入口）。`互动提问与插播` 弹窗组件暂保留（不再可达），供语音闭环后续的「文字提问」入口复用；`live_ask` 文字路径与其余命令面不受影响。

### 2. 麦克风纯图标 + 实时电平

- 图标状态化：关闭态显示 `micOff`（麦克风+斜杠，ui.tsx 新增图标路径），开启态显示 `mic`（激活态沿用 `.on` 配色）；`aria-label`/`aria-pressed`/`title` 保留完整动作描述。
- 电平数据面（此前录音器不暴露任何电平）：
  - `audio-cpal::recorder` 增加峰值追踪：音频回调内对每块样本求 `max(|sample|)`（i16 标度）经 `AtomicU32::fetch_max` 上报——**不触碰采集互斥锁**，实时线程零阻塞；
  - `Recorder::input_peak()` 读取并自清零（swap(0)）：前端每 150 ms 轮询一次，读到的即「自上次轮询以来的峰值」，天然形成衰减窗口；
  - host `voice_recorder::input_peak` 转发；
  - `voice_record` 命令新增 `level` action（serde `deny_unknown_fields` 面内扩展，命令目录仍 39 条）：录音中返回 `{"recording":true,"peak":u16}`，未录音返回 `{"recording":false,"peak":null}`；
  - `session.tsx` 录音期间 150 ms 轮询（`TIMING.micLevelPoll`）暴露 `micPeak`；`live.tsx` 开启态在原「语音提问」位置渲染电平条（`.micLevel/.micLevelBar`，绿色条，开启态主题色变红），带 `role="img"` 电平百分比 aria。
- 交互语义不变：点击开启→录音→再点关闭并触发识别回答（`toggleMic`→`ask_stop`→`voiceAsk`）。
- 提示文案同步：shell.tsx 安全键说明更新「开启时显示麦克风电平」。

### 3. 语音对话闭环分析

**当前链路（已实现部分）**

```
麦克风按钮 toggleMic
  → voice_record ask_start   （cpal 默认输入，≤60s 16kHz 单声道 WAV，溢出有标记）
  → 再点 ask_stop            （返回 base64 WAV）
  → live_ask {audio}
      → transcribe_clip      （校验 RIFF/WAVE + 尺寸上限 → active_text_model 网关
                                POST {base}/audio/transcriptions，multipart，15s deadline）
      → controller.ask(text)  （引擎 Command::Ask → LLM 生成回答）
      → reply_text(q, a)     （插播队列：回答播报后自动继续原稿）
  → 引擎 cosyvoice TTS + 数字人口播
```

**缺口（阻断闭环的点）**

| # | 缺口 | 现状 |
|---|---|---|
| G1 | **ASR 断点（阻塞级）** | Agnes 网关未开放 `/audio/transcriptions`（404/405/501 → `VOICE_TRANSCRIBE_UNAVAILABLE`），语音→文本不可用，闭环卡在第一步 |
| G2 | 半自动交互 | 需手动二次点击结束录音；无 VAD 静音检测，不是「说完自动答」 |
| G3 | 入场门槛 | `canAsk` 限定「开播且播放已备内容」，不能脱离播报独立提问 |
| G4 | 无打断策略 | 播报中开麦被 `voice_busy`/`narration` 拒绝（BUSY/LIVE_VOICE_ACTIVE）；虽有「回答后自动继续原稿」的插播恢复，但没有显式 barge-in 状态机 |
| G5 | 回声风险 | 录音与数字人播报并存（全双工录音），扬声器回放可能被采进问题；无 AEC/半双工门控 |
| G6 | 状态可见性 | 仅 notice 文案；无 LISTENING/TRANSCRIBING/THINKING/SPEAKING 状态机（本轮电平表补齐了 LISTENING 反馈） |

**闭环方案（分阶段，P0 是唯一阻塞项）**

- **P0 解堵 ASR（先做）**——两版方案：
  - **A（推荐）**：ASR 配置与聊天模型解耦——设置面新增独立「语音识别」三元组（base_url / model / api_key，key 与现有凭据同库管理），`transcribe_clip` 改读该配置。Agnes 若提供 Whisper 兼容端点即插即用；代价仅一个配置面 + 契约测试，不动引擎。
  - **B（降级兜底）**：本地 whisper.cpp 适配器（离线、进程内 bounded）。代价：模型权重分发（数百 MB 级）与许可评估。
  - 推荐 A 先行、B 做无网降级开关。**前提待操作员确认：Agnes 网关是否会开放转写端点。**
- **P1 自动闭环（体验）**：VAD 停顿检测——前端已有电平（本轮 `input_peak`），峰值低于阈值持续 ≥900ms 自动 `ask_stop`→`voiceAsk`，手动切换保留为兜底；显式状态机 `IDLE→LISTENING→TRANSCRIBING→THINKING→SPEAKING`（复用 mic 按钮/notice/日志承载）。
- **P2 半双工门控与打断**：SPEAKING 期间开麦先暂停/等句尾播报再录音（防回声，短期）；中期做显式 barge-in（打断当前句、录音、回答后恢复原稿——引擎插播恢复机制已在）。
- **P3 连续对话（远期可选）**：回答播完自动回 LISTENING 免按多轮；前提是 P2 回声门控可靠。

延迟预算（P0 落地后首响应）：录音实时 + ASR ≈1–2s + LLM ≈2–5s + TTS 首包 ≈1s ≈ **4–8s**。

## 门控

audio-cpal 8/0、host 24/0/1、桌面 89/0/7（`NAI_AVATAR_PYTHON` 环境齐备时）、clippy 0、fmt 0、命令 39 条零漂移（`level` 为既有命令内 action）、前端构建过、验收 `live-workbench-ui`（含新断言：插播按钮已移除、语音提问标签已移除、aria-pressed 存在）与 `voice-desktop-boundary` 通过、架构守卫通过。

## 遗留与待验证

- **P0 前提待确认**：Agnes 网关是否计划开放 Whisper 兼容 `/audio/transcriptions`；若不开放，是否接受本地 whisper.cpp 降级方案（模型分发体积）。
- 电平表真机观感（150ms 轮询 + 峰值衰减窗口）需操作员确认。
- `互动提问与插播` 弹窗暂不可达，留待语音闭环 P1 以「文字提问」入口回归或删除。
