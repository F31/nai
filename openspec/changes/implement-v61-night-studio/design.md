# 夜航工作台开发设计

## Context

以 V6.1 §3–15 确定行为，以夜航版确定视觉层级。发生冲突时遵守现行契约、权限和 ADR 0207–0209。单数据根、单操作员、单房间、单形象。沿用 Windows 统一入口、Rust 宿主和独立 FlashHead Lite worker。P1–P6 默认只用本机 audiocpp CosyVoice3，可配置 http://127.0.0.1:8080/v1，不加载视频模型。

## Goals / Non-Goals

第一条垂直路径为场次方案 → 私有检查 → 本机讲述 → 弹幕插播 → 归位 → 结束复盘。保留现有公共输出准备和复核流程。无新增平台直连、云依赖、独立移动端或第二套内核。六入口不要求一次交付全部能力，未实现动作禁用并说明原因。

## Decisions

### 页面与数据归属

下表组件来自 apps/workbench-desktop/ui/v561-voice.tsx。新增项为目标设计。相同配置只保留一处编辑器，场控显示摘要和深链。

|分组 / 页面|核心操作与来源|阶段 / 需求|
|---|---|---|
|场控 / 直播工作台|Voice、LiveInbox、AvatarBinding，当前句、下一项、选择原因、手动插播、接管、停止|P1–P7 UI01 D01|
|方案 / 直播方案|新增模板、时长、输出、授权、结束条件和差异预览|P1 UI02|
|方案 / 私有彩排|PrivateTrial，标识演练事件和异常注入范围|P1 UI03|
|智能体 / 自主直播策略|ConversationSettings、ReplyRulesDrawer，六页签与策略试算|P1/P3 UI02 I02|
|智能体 / 角色与人设|角色版本、语气、禁区与试读，显式选用|P3 I02|
|智能体 / 技能管理|列出输入、权限、成本、依赖和停用原因，禁止模型自行授权|P3/P4 I02 C02|
|智能体 / 记忆中心|分域查阅、纠错、遗忘与保留期限|P5 I03|
|内容 / 内容库|引用、索引、授权、去重、断点与顺序预览|P2 C01|
|内容 / AI 创作|主题、大纲、逐段生成、投票和撤销|P4 C02|
|内容 / 知识库|ConfirmedFaqSettings、KnowledgeImport，确认事实版本|P3 I02|
|内容 / 媒体素材|VideoLibrary，目录递归引用、失效重定位，肖像切换留在场控|P2/P7 UI04|
|复盘 / 直播复盘|按场查看完播、跳过、异常、成本和中断位置|P1/P6 S02|
|复盘 / 运行记录|按请求追踪收件、决策、拒绝、设备回执和故障|P1 S02|
|设置 / 直播平台|ChatConnections、DanmakuBridgeSettings，平台字段、房间、桥与健康状态|P3 I01|
|设置 / 模型配置|ModelTabs，TTS、LLM、视频独立，检测与保存分开|P1 UI04|
|设置 / 系统设置|WorkbenchSettings，设备、快捷键、诊断、数据位置|P1/P6 UI04|

### 视觉与交互

桌面左栏 86px，背景 #101114，面板 #1a1b20，边框 #2a2b31，正文 #f4f4f4，次级 #9a9ca6，强调 #ccfa76。顶栏显示场名、模式、通知、接管与结束。左侧舞台含字幕、时长、全屏、播放列表与上一项/暂停/下一项，下方展示导演，右侧独立滚动收件。底部区分模型、本机设备和 OBS 状态。仅使用设备聚合值画电平，缺失显示不可用。危险操作用文字和形状辅助识别。窄屏堆叠并固定安全操作，列表保留筛选和阅读位置。

### 执行边界与并发

1. 先核查 schemas/v561/live_session.proto、schemas/v561/live-conversation-preferences.schema.json、schemas/v561/live-chat-decision.schema.json。缺字段先改源契约并生成，再改 Rust 和 TS。以下字段表达语义，实际命名以生成契约为准。配置入本地数据库，密钥沿用受保护存储，原型 localStorage 与内嵌素材不导入。
2. apps/workbench-desktop/src/bin/v561_voice_workbench.rs 复用 v561_live_status、v561_live_prepare、v561_live_begin_local、v561_live_prepare_content、v561_live_play_prepared、v561_live_ask。逐条核实输入与副作用。新增操作带场次、epoch、请求 ID、预期修订号。重复请求返回原结果，过期修改拒绝并刷新。UI 断流时锁住普通写操作，重新取快照后接续事件，跳号重同步，安全控制始终独立。
3. 将 narration_ready 的队列清空条件改为可测试的仲裁。advance_narration、advance_inbox、advance_auto_social、advance_smart_review 只提供候选或结果。run_inbox_clock 不依赖窗口可见性。纯 Rust 导演接收单调时钟和事件，输出有截止的动作，宿主装配模型和设备，kernel 不依赖 Tauri。
4. crates/nai-workbench-host/src/v561_live.rs 统一发放许可。apps/workbench-engine/src/v561_narration.rs、v561_stream_output.rs、v561_live_control.rs 复用同一任务标识。提交前复检场次、epoch、对象哈希、内容/事实/剧情版本、租约及授权。控制面只传引用和回执。取消先撤许可再清队列，迟到结果只记诊断。
5. 场次由草稿经检查到就绪，显式启动后运行。暂停保留进度，接管冻结自主动作，恢复须重检。结束或硬截止后不可恢复原许可。正常收尾仅使用剩余授权时间。设备完成与内容游标、去重记录在同一事务提交，崩溃后未知位置由操作员显式处理。

### 可复核时序

虚拟时钟下，A1 播放中收到问题，A2 已预取。问题通过复检后在 A1 完成时取得唯一许可，回答完成后重新验证 A2 并从 A2 继续。若问题在边界前过期，直接继续 A2。若此时撤权，A2 与回复均不得出声。连续互动达到上限时即使审核队列非空仍让主线推进。对无主线聊天模式只执行互动节流。

## Risks / Trade-offs

先对照 v60-harness-first-loop、v60-live-interaction、v60-authorized-room-and-replies、v60-live-conversation-modes、v60-knowledge-and-memory、v60-model-catalog-storage、v60-video-settings-and-library 和 v60-release-qualification 的未结任务。复用接口和测试，未验收依赖逐条标明。沿用 live-checkpoint、live-reply-results、live-auto-output 的严格证据边界。模拟故障不升级真实设备或平台结论。

## Migration Plan

按阶段开关接入，切换只能在空闲且无许可时进行，旧调度和新导演互斥。数据库变更先备份、记录 journal 和恢复边界。回退先停播撤权，保留新增事实与复盘，验证恢复后才启用原入口。禁止自动导入旧配置。
