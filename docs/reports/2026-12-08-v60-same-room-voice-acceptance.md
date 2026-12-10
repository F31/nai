# 同场纯语音验收 02

沿用 12-06 的验收执行器（real_same_room_voice_receipt_and_stop）：隔离 Windows 验收数据根、固定两条测试问题、复用工作台同一 Rust 收件/FAQ 审核/确认/语音停止逻辑。本轮直连已升级为端口窗口扫描（8796 起 11 候选、protocol 验证），danmaku 实际监听 8797（.event_port 一致），验收进程经扫描接入。

前置：CosyVoice 50000 健康响应 ok、busy=false、24 kHz（Windows 侧同验）；danmaku 进程存活、8797 监听在线。

结果：run01 因验收根目录未预创建在 harness 写 tts.json 处中止（NotFound），不触发任何收件/合成。run02 等待第一条测试评论 150.08 秒未观察到匹配，Blocked；未触发候选确认、合成或设备输出，未调用外部 LLM，未发送平台文字。日志见 target-windows/v60-same-room-acceptance-20261208-run01.log。

侧证：验收前后两次事件流采样（90 秒与 30 秒，脱敏存 target-windows/danmaku-sample-20261208.json）均为 0 行——采集器事件流监听在线但房间上游静默（未开播或采集连接已断），即使操作员发评论也无法到达。与 12-06 的差异：12-06 采样观察到 26 进房 + 1 评论，本轮为 0。

下一次应在房间实际开播、danmaku 弹窗可见内容流动、操作员可同步发评论时启动监听：第一条核对完整设备回执完播，第二条在非零样本后触发停止并记录耗时。
