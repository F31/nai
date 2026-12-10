# 2026-12-08 一键开播与纯语音降级（v561-one-click-audio-live）

## 背景

「一键开始本机讲解」绑死音画会话：FlashHead/CUDA 预热失败（`CUDA_PREPARATION_FAILED` 等）时
整场无法开始，而纯语音通路（audition 控制器直出音频设备）并不依赖画面。纯语音模式此前只有
弹幕回复，没有讲稿播报。

## 实现

OpenSpec change `v561-one-click-audio-live`（validate --strict 通过；真机点验后归档）。

- **按钮更名**：「一键开始本机讲解」→「一键开播」；视频未配置（voiceOnly）分支新增
  「一键开播（纯语音）」入口。
- **自动降级**：一键意图挂起期间，状态轮询观察到画面准备类失败白名单
  （`CUDA_PREPARATION_FAILED`、`CUDA_MEMORY_EXHAUSTED`、`HOST_MEMORY_EXHAUSTED`、
  `MODEL_PREPARATION_FAILED`、`PREPARATION_TIMEOUT`、`PREPARE_FAILED`、`PYTHON_CUDA_UNAVAILABLE`）
  即自动调用 `v561_live_begin_audio`，并显示「画面准备失败（原因），已切换纯语音直播（无画面）」。
  `TTS_PREPARATION_FAILED` 不降级（语音不可用则纯语音无意义）。
- **讲稿播报**（bin）：`Narration` 状态（按标点切句、上限 64 句超出合并尾句、循环），
  推进挂在 inbox tick 末尾（auto_social → smart_review → narration），仅当无回复候选、
  无审核在途、设备空闲、无彩排时开口——弹幕回复天然优先，延迟至多一句。
  发音失败记录 `narration.failure` 并终止，如实上屏，不自动重试。
- **`v561_live_begin_audio`**：校验文本（1–1024 字符）→ 互斥守卫（彩排/语音占用/AV 忙碌）→
  `voice_output` 配置级预检 → 讲稿播报启动；随后按已保存互动偏好（默认业务问答）尝试启动
  弹幕桥 + 语音互动 + 智能审核 + 自动播报；桥不可用时讲稿播报继续，接收状态如实显示。
- **互斥守卫**：`live_action`、`v561_trial_enter`、`load` 三处 `voice_busy()` 判定扩展为
  同时拒绝 `narration.is_some()`（句间设备空闲期也不可开 AV/彩排/换配置），错误码沿用
  `LIVE_VOICE_ACTIVE`；`close()`（停止/关接收/页面卸载）清退播报。
- **呈现**：`LiveInboxView.narration`（position/total/failure），弹幕区显示
  「讲稿播报中 · 第 x/y 句 · 循环 · 弹幕回复优先」或失败原因，并提供「停止纯语音直播」。

## 验证

- Windows 桌面 bin 串行测试 59 通过 / 0 失败 / 3 ignored（含新增 3 项：切句与上限合并、
  narration_ready 守卫、begin_audio 文本/互斥校验；bridge 模块新增 `#[cfg(test)]` 构造器）。
- 前端 typecheck、单元测试（2 项）、Windows 侧 vite 构建通过；exe 已重建
  （`target-windows/build/debug/nai-v561-voice-workbench.exe`，旧实例以 .old.exe 让位，未打扰运行中进程）。
- 锁序审查：trial → inbox → controller 单向，与既有路径一致。

## 未做 / 待验

- 真机点验：CUDA 失败自动降级链路、讲稿播报与回复穿插、停止清退——待操作员在实际机器验证。
- 降级只在「准备阶段失败」触发；播放期画面中断（`VISUAL_UNAVAILABLE`）保持现有行为（清场待重备）。
- 讲稿变更为下轮开播生效；播报中编辑讲稿不影响当场。
- 34 项 ACC 与 V5.6.1/V6.0 验收注册表不变；本变更不授予平台开播许可。
