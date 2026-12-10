## 决策与取舍

### 降级判定放在 UI 轮询，而非引擎内部

`begin_local` 是异步管线（Prepare → PrepareContent → PlayPrepared），准备失败通过状态事件
`Kind::Failed + 准备类错误码` 呈现。UI 已有 200ms 状态轮询；一键意图（oneClick ref）挂起期间
观察到准备类失败即触发 `v561_live_begin_audio`。引擎/会话层不变，避免在宿主监督器里引入
第二套编排。准备类失败码白名单：`CUDA_PREPARATION_FAILED`、`CUDA_MEMORY_EXHAUSTED`、
`HOST_MEMORY_EXHAUSTED`、`MODEL_PREPARATION_FAILED`、`PREPARATION_TIMEOUT`、`PREPARE_FAILED`、
`PYTHON_CUDA_UNAVAILABLE`。`TTS_PREPARATION_FAILED` 不在列（语音不可用则纯语音无意义）。

### 讲稿播报复用 voice 槽位与既有优先级

纯语音模式的发言通道是 `inbox.voice`（audition 控制器，每句一个子进程）。讲稿句与弹幕回复
共用该槽位，沿用 `voice_busy()` 互斥。播报推进挂在 inbox 每秒 tick 的末尾
（auto_social → smart_review → narration），只在「无回复候选、无审核在途、设备空闲、
无彩排」时开始下一句：回复天然优先，延迟至多为当前一句。讲稿循环播放（直播需要持续内容），
清空讲稿或停止即终止。

### 弹幕桥不可用不阻断讲稿播报

`v561_live_begin_audio` 先建讲稿播报，再尝试启动弹幕桥与互动模式（沿用 StartVoice/Chat/Mixed
路径与已保存偏好）。桥启动失败（未配置地址等）时语音互动不开启，界面「接收未开启」如实呈现，
讲稿播报继续。成功时自动开启智能审核与自动播报（一键语义 = 零额外点击）。

### 互斥守卫扩展

现有守卫以 `voice_mode || voice_busy()` 判定纯语音占用。讲稿播报在句间两者皆假，故新增
`narration.is_some()` 判定并入 `live_action`、`v561_trial_enter`、`load` 三处守卫，
错误码沿用 `LIVE_VOICE_ACTIVE`。`close()` 清退播报（停止/关接收/卸载页面复用同一链路）。

### 失败如实呈现、不自动重试

讲稿句发音失败（TTS 服务中断等）记录 `narration.failure` 并终止播报，经 inbox 视图
如实上屏；不自动重试、不静默跳过。
