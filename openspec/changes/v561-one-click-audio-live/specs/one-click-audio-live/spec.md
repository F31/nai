## ADDED Requirements

### Requirement: 一键开播在画面准备失败时降级为纯语音直播

一键开播 SHALL 先尝试完整音画链路；当且仅当状态进入 `Failed` 且错误码属于画面准备类白名单
（`CUDA_PREPARATION_FAILED`、`CUDA_MEMORY_EXHAUSTED`、`HOST_MEMORY_EXHAUSTED`、
`MODEL_PREPARATION_FAILED`、`PREPARATION_TIMEOUT`、`PREPARE_FAILED`、`PYTHON_CUDA_UNAVAILABLE`）
时，SHALL 自动改用纯语音直播。降级 SHALL 在界面明确提示画面不可用及原因，不得表现为音画正常。

#### Scenario: 画面预热失败后自动降级

- **WHEN** 操作员点击「一键开播」，音画会话 TTS 预热通过但画面准备以白名单错误码失败
- **THEN** 工作台 SHALL 自动开始纯语音直播，并显示「画面准备失败，已切换纯语音直播（无画面）」与原因。

#### Scenario: 语音预热失败不降级

- **WHEN** 一键开播后 TTS 预热失败（`TTS_PREPARATION_FAILED`）
- **THEN** 工作台 SHALL 保持失败提示，不启动纯语音直播，不自动重试。

#### Scenario: 视频未配置

- **WHEN** 视频模型未配置（voiceOnly）且操作员点击「一键开播」
- **THEN** 工作台 SHALL 直接进入纯语音直播，不要求画面配置。

### Requirement: 纯语音直播须播报讲稿且回复优先

纯语音直播 SHALL 把当场讲稿按句拆分并循环播报；弹幕回复、礼物感谢与进房问候优先于讲稿句，
讲稿句之间让出设备。讲稿变更须重新开播生效；停止 SHALL 同时终止播报与在途发音。

#### Scenario: 空闲时逐句播报

- **WHEN** 纯语音直播进行中没有待播回复、审核在途或设备占用
- **THEN** 工作台 SHALL 播放下一句讲稿，播完循环回第一句。

#### Scenario: 回复优先插入

- **WHEN** 讲稿句播报期间产生已确认回复候选
- **THEN** 当前句播完后 SHALL 先播回复，回复完成后继续下一句讲稿。

#### Scenario: 发音失败如实终止

- **WHEN** 任一讲稿句合成或播报失败
- **THEN** 工作台 SHALL 终止讲稿播报并在弹幕区如实显示失败码，不自动重试、不跳过。

### Requirement: 一键纯语音开播建立完整互动链路

`v561_live_begin_audio` SHALL 一次性建立：讲稿播报、弹幕接收（按本机弹幕桥配置）、
互动模式（取已保存偏好，默认业务问答）、智能审核与自动播报。弹幕桥不可用时 SHALL 仅关闭互动接收，
讲稿播报继续，接收状态如实显示。

#### Scenario: 弹幕桥可用

- **WHEN** 弹幕桥地址已配置且可启动
- **THEN** 开播后 SHALL 开启接收、进入语音互动模式、开启智能审核与自动播报。

#### Scenario: 弹幕桥不可用

- **WHEN** 弹幕桥未配置或启动失败
- **THEN** 讲稿播报 SHALL 正常开始，互动接收保持关闭并如实显示。

#### Scenario: 互斥

- **WHEN** 音画会话占用、私有彩排打开或纯语音播报已在进行
- **THEN** `v561_live_begin_audio` SHALL 分别以 `BUSY` / `TRIAL_ACTIVE` / `LIVE_VOICE_ACTIVE` 拒绝；
  反之音画准备、彩排与配置加载在讲稿播报活跃时 SHALL 以 `LIVE_VOICE_ACTIVE` 拒绝。
