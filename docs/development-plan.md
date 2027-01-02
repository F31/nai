## 2027-01-02 V6.1 模型配置新增「ASR 语音识别」页签（[本轮报告](reports/2027-01-02-v61-asr-model-settings-tab.md)）

- 语音闭环 P0-A 落地：新后端模块 `asr_settings.rs`（与文本模型目录同构独立：base_url/model/deadline 3000–15000/凭据密封沿用 vault+Windows 凭据库；拒绝 `/chat/completions` 与 `/audio/transcriptions` 后缀；`test_model` 发 0.5 s 静音 WAV 探测真实端点，空转写视为成功；`Catalog` 上限 8、`view()` 永不暴露凭据）。
- 转写链路解耦：`transcribe_clip` 优先 ASR 配置，未保存时回退文本模型网关（固定 whisper-1）不变；持久化 `WorkbenchSetting::AsrModels => workbench.asr_models`；新增第 40 条命令 `asr_settings`（目录/manifest/授权/UI 四方一致，`workbench.toml --write` 同步）。
- 前端：`AsrSettings` 卡片（已保存模型/设为默认、预设 OpenAI Whisper、地址/模型/API Key、检查凭据/测试语音转写/保存）+ `ASR_*` 错误文案；`MODEL_TABS` 插入「ASR 语音识别」页签（TTS 与 LLM 之间）。
- 门控：桌面 96/0/7（新增 ASR 8 项单测含环回三态探测）、sqlite 212/1（符号链接特权 1314 环境性失败与本轮无关）、clippy 0、fmt 0、验收 81/0/3、架构守卫 40 条零漂移、前端门控通过；exe 已重编。

## 2027-01-02 V6.1 语音交互 UI 调整与语音对话闭环方案（[本轮报告](reports/2027-01-02-v61-voice-mic-toggle-and-loop-plan.md)）

- 「插播」按钮移除（弹窗组件暂留待语音闭环复用）；麦克风按钮改纯图标开关（关闭态 `micOff` 斜杠图标/开启态 `mic`+激活配色，`aria-pressed`/label 齐备），开启时原「语音提问」位置显示实时麦克风电平条：`audio-cpal` recorder 音频回调内 `fetch_max` 峰值追踪（不碰采集锁）→ `input_peak()` 读并自清零 → host 转发 → `voice_record` 新增 `level` action（命令目录仍 39）→ 前端 150ms 轮询（`micLevelPoll`）渲染 `.micLevel/.micLevelBar`。
- 语音对话闭环分析：链路已通「录音→（断）ASR→LLM→插播队列→TTS 口播」，缺口 G1 ASR 断点（Agnes 网关无 `/audio/transcriptions`，阻塞级）/G2 无 VAD 手动两段式/G3 播报门槛/G4 无 barge-in/G5 回声/G6 状态机缺失；方案 P0 ASR 配置解耦（独立三元组，A 推荐）+ 本地 whisper.cpp 降级（B）→ P1 VAD 自动断句+状态机 → P2 半双工门控+打断 → P3 连续多轮；首响应预算 4–8s；P0 前提待操作员确认 Agnes 端点计划。
- 门控：audio-cpal 8/0、host 24/0/1、桌面 89/0/7、clippy 0、fmt 0、命令 39、验收 UI 两套通过、架构守卫通过。

## 2027-01-02 V6.1 舞台实时画面与独立舞台镜像（[本轮报告](reports/2027-01-02-v61-stage-mirror-live-view.md)）

- 主舞台实时视频：引擎在所有输出窗提交点经新 `display::mirror` 把裁切后输出帧写进桌面拥有的共享内存通道（`nai-stage-mirror-{pid}`，32B 头 `NIMG`/w/h/seq/stamp + 1024²×4B 像素，先像素后头防撕裂，sequence 单调）；通道名经 session profile 新字段 `mirror`（serde default）传给引擎；桌面泵线程 20 ms 轮询 → ffmpeg 双管道 BGRA→MJPEG → `stage://` 自定义协议（Windows `http://stage.localhost`）返回最新 JPEG（无帧 204，`access-control-allow-origin: *` 必需）；前端 `useLiveFrame` 120 ms Image 预加载轮询，播放中舞台显示实时帧、无会话回退预览图。
- 右上角「画面与输出设置」改浮动菜单（`.stageMenu`，`role="menu"`/`aria-haspopup`/`aria-expanded`），图标+文字两项：「独立舞台」打开独立舞台窗口、「输出设置」承接原功能；document mousedown 关闭。
- 独立舞台窗口：WebView2 无法向已运行 browser process 加新 webview（HRESULT 0x8007139F）→ Rust setup 预创建隐藏 stage 窗（同 `data_directory`+`additional_browser_args`），前端只 `show()/hide()`；`CloseRequested` 拦截为隐藏；镜像页 `document.title` 作就绪/同步信号；`shell.tsx` 按 `location?.hash === '#mirror'` 只渲染 `StageMirror` 不跑会话循环。
- 资源结论：引擎单点渲染 + 多轻显示端，独立舞台仅增加帧拷贝（≈40 MB/s），不增加推理/编码成本（ADR 0236）。
- 门控：`nai-shared-memory` +`Owner::create`/`Writer::open` 3/0/0；引擎 152/0/7、桌面 89/0/6（新增 `stage_mirror.rs` 3 测试）、clippy 0、验收 84 项 81 过/0 失败/3 skip（capability 契约更新为 `["main","stage"]`+10 权限；`shell.tsx` `location?.hash` 修复 SSR harness）、E2E 9/9、命令 39 零漂移、fmt 全绿；ACC 保持 3/1/30。

- 真机反馈修复一（同日晚）：旧 `live-session.json` 永不重生成导致引擎拿不到 `mirror` 通道名（主舞台/独立舞台全无实时帧的根因）——`setup::load` 就地补丁 profile 的 `mirror` 字段（每次启动 pid 变化即更新）；「独立舞台」点击静默失败改三层兜底（`getByLabel.show` → `emit('stage-show')` Rust 侧 show → JS 建窗）并在失败时 toast 原因；E2E 种子即旧 profile 验证自动补丁生效；桌面 89/0/6、clippy 0、E2E 9/9、命令 39 零漂移；原生 minifb 输出窗本轮保留（引擎帧见证），是否隐藏待操作员确认。
- 真机反馈修复二（同日晚）：泵线程死锁——ffmpeg stdout 同步读阻塞在第一帧（image2pipe muxer 等下一包才 flush），泵停止轮询、JPEG 永不产出（真泵测试诊断 `frames_seen=1, output_frames=0` 实证）；修复为 stdout 独立读取线程 + `-flush_packets 1`，真泵测试 0.16s 出帧；新增 `stage://status` JSON 诊断端点（channel/framesSeen/encoderFailures/outputFrames）便于真机定位断链环节；桌面 89/0/7、clippy 0、E2E 9/9。
- 真机反馈修复三（同日晚）：profile 补丁时序自我抵消——`Live::new`（load 补丁 profile）先于 builder setup 闭包的 `stage_mirror::install()` 执行，`channel_name()` 为 None 致 loader 把 mirror 字段改缺失（操作员默认数据根实测 `mirror=null`）；修复：`install()` 提前到 `main` 中 `setup()` 之前，loader 仅在通道存在时改写字段；操作员数据根副本 smoke 验证启动即补丁为 `nai-stage-mirror-{pid}`；桌面 89/0/7、clippy 0、fmt 0、E2E 9/9。
- 真机反馈修复四（同日晚）：**泵 epoch 重置**——引擎每次开播新起进程、`SEQUENCE` 从 1 重计，泵 `seen` 仍记住上一场序号致新会话帧全被当旧帧丢弃（竖屏黑屏=拆除期黑帧、重开播静止=新帧全被过滤，同根因）；泵检测 `sequence < seen` 视为新 epoch 重置并计 `EPOCHS`（status 五项计数），`install()` 泵线程 spawn 加 `PUMP_STARTED` 守卫（消除 main+setup 双调用双泵隐患）；**原生输出窗隐藏**——点播放自动弹出的「nai · 数字人讲解」minifb 窗加 profile 字段 `hide_output_window`（serde default false 兼容，桌面生成与补丁均写 true），窗口仍为渲染目标但创建后经 Win32 `ShowWindow(SW_HIDE)` 隐藏，FFI 收敛在 `nai_shared_memory::hide_window`（raw-dylib）；**教训：user32.dll 不导出 `ShowWindowW`**（该函数无 W 后缀变体），导入错误名字进程启动即 STATUS_ENTRYPOINT_NOT_FOUND，plain `#[link]` 在本环境解析不到导入符号须用 raw-dylib；门控：shared-memory 3/0、引擎全绿、桌面 89/0/7、clippy 0、fmt 0、命令 39、E2E 9/9、验收 81/0/3。

## 2027-01-02 V6.1 安全控制下沉、语音对话与数字人切换提速（[本轮报告](reports/2027-01-02-v61-voice-dialog-and-avatar-switch.md)）

- 顶栏移除「恢复自动/静音/接管/结束」整组安全按钮；`aria-label="安全控制"` 下沉至舞台 `.rightops`，`Alt+M` 保留。舞台扬声器图标点击静音、再点恢复（回执文案指向舞台图标）；新增麦克风按钮开/关录音，文字「插播」入口保留。
- 语音对话按业界级联形态落地：`voice_record` 扩展 `ask_start`/`ask_stop`/`ask_cancel`（≤20 s、不落盘、与声音克隆隔离）；`adapters/llm-openai` 新增 `transcribe`（手写 multipart 调 `{base}/audio/transcriptions`，`whisper-1`，≤2 MiB，密钥零化不进日志）；`nai-workbench-host::llm_provider` 门面、`semantic::Config::transcribe` 复用激活文本模型凭据与代理；`live_ask` 增加可选 `audio`，转写文本作为问题走既有 `controller.ask`。不改 39 条命令名/权限，仅补 `voice_record.ui` 声明。
- 真实语音片段实测返回 `VOICE_TRANSCRIBE_UNAVAILABLE`（Agnes 网关未开放转写端点，映射自 `HTTP_404/405/501`），链路代码就绪但端到端对话未闭环，报告如实登记待验证。
- 切换数字人提速：`setup.rs` 三层探测合并为单进程且加 `CREATE_NO_WINDOW` 与 `stdin(null)`，成功结果按解析键进程内缓存；`avatar_windows_compiler.py` 的 `vswhere` 回退补隐藏窗口；舞台新增「正在切换数字人…」加载遮罩与禁用态。E2E 中 1 次比例切换 + 2 次肖像切换全程仅 1 行探测日志（3.3 s → 0.33 s）。
- 比例切换按钮改纯图标（`ratioWide`/`ratioTall` 反映当前比例 + 双向箭头表示切换），完整比例信息保留在 `aria-label`/`title` 与 `data-ratio`，CSS 清理胶囊文字规则。
- 门控：前端门控 4 步；`nai-llm-openai` **46/0/0**、桌面 **86/0/6**、引擎 **150/0/7**（本轮未改）；clippy 三包 0；验收 **84/0/0**；命令目录/守卫零漂移；格式新增行零重叠；真机 CDP 端到端 **15/15**（`target-windows/tmp/voice-switch-e2e`）。

## 2027-01-02 V6.1 数字人弹层精简、舞台快捷切换与输出比例切换（[本轮报告](reports/2027-01-02-v61-stage-output-ratio.md)）

- 数字人弹层移除裁剪比例滑杆、拖动条与「保存裁剪」按钮；卡片以浮动边框反馈——悬停上浮 4px + 绿色描边外发光，选中上浮 2px + 实色描边，`prefers-reduced-motion` 降级。
- 舞台下方 transport 回退为「上一段 / 下一段」段落切换；右上角数字人图标右侧「数字人」文字改为左/右箭头（上一位/下一位数字人，复用 `select_portrait`），点图标仍开形象弹层。
- 新增输出比例切换：`display::output` 的 `OutputRatio` / `OutputGeometry` 做表示层居中裁切（768² → 16:9 为 768×432、9:16 为 432×768，不拉伸），统一用于 minifb 输出窗、待机、全部播报与 OBS 编码输入；桌面 `SetOutputRatio` 持久化于 `WorkbenchSetting::LivePortrait` 并写入 `cache/default-avatar.json`；舞台右下角全屏按钮左侧新增「16:9（适应电脑或电视）/ 9:16（适应手机）」按钮。
- 门控：前端门控 4 步；引擎 **150/0/7**（`display::output` 5 测）；桌面 **85/0/6**（`visual_settings` 8 测含新增比例持久化）；clippy 两包 0；验收 **81/0/3**；格式新增行零重叠；真机 CDP 端到端 **11/11**（`target-windows/tmp/stage-ratio-e2e`）。
- 未改命令面、权限、proto 与 34 项 ACC；隔离环境资源探测未过时比例仅保存并更新舞台，输出裁剪由引擎单测覆盖。

## 2027-01-02 V6.1 数字人形象弹层卡片网格、删除与快捷切换（[本轮报告](reports/2027-01-02-v61-avatar-card-grid.md)）

- 弹层改为 3 列卡片网格（最多 3 行共 9 张，超出「更多/收起」），末尾 `+` 上传卡片（JPG、≤8 MiB、可多选、≤64 张）；移除授权复选框、肖像 `IMPORT_CONFIRM_REQUIRED` 分支与下方上传按钮；悬停/聚焦卡片右上角显示删除按钮；双击卡片选用并关闭弹层。
- 后端 `Request::ImportPortrait` 去 `authorized`、新增 `DeletePortrait { id }`；存储层新增 `DataRoot::remove_portrait`（按许可备注删除行，无引用时清理内容寻址照片）；删除选中肖像清空并持久化选择。
- 主界面 transport 在多个数字人时改为上一位/下一位数字人（循环），单形象保持上一段/下一段。
- 门控：前端门控 4 步通过；桌面 **84/0/6**；clippy（桌面 bins、存储 lib）0；存储 workbench_store 15 过 + 1 既有 symlink 1314；格式新增行零重叠；隔离数据根真机 CDP 端到端 **15/15**（`target-windows/tmp/avatar-cards-e2e`）。
- 未改命令面、权限、proto 与既有契约；操作员侧混合场、TTS 听感、推流与账户侧验收仍待完成。

## 2027-01-02 V6.1 S1 第六刀：审核确认、队列提升前置与错误分类迁入 `nai-composer`（[本轮报告](reports/2027-01-02-v61-s1-composer-sixth-cut.md)）

- composer 新增 `social_preview_admission`/`faq_preview_admission`、`smart_review_admission`、`auto_speak_ready`/`ReviewQueue::auto_speak_candidate`、`AutoSpeakFailure`/`auto_speak_failure`、`confirm_source_admission`/`social_confirm_admission`/`faq_confirm_admission`/`avatar_confirm_admission`/`visual_confirm_admission`、`social_answer` 与 `playback_view`；桌面 `review_live_comment`/`dispatch_review`/`advance_smart_review` 改走纯策略。
- 行数：`inbox_runtime.rs` 2,079→2,061；`workbench.rs` 1,371→1,374（仅导入）；composer `inbox.rs` 1,458→1,802；composer 单测 35→41；S1「桌面 <1,500 行」未达成。
- 门控：composer **41/41**、桌面 **83/0/6**、clippy 0、`check-deps` 19 包、命令面 39 条零漂移、守卫与自测 **20/20**、ACC 保持 3/1/30；未改命令/权限/proto/前端/契约。
- 同时复检 30 分钟混合场就绪仍 **BLOCKED**（`danmaku 8796` 无有效信封），本轮未伪造事件。

## 2027-01-02 V6.1 S1 第五刀：`LiveInboxAction` 状态判定、准入与失败分类迁入 `nai-composer`（[本轮报告](reports/2027-01-02-v61-s1-composer-fifth-cut.md)）

- `LiveInboxAction` 枚举与 wire 形状、`InboxMode`、`start_for`/`mode`/`takes_trial`/`is_preview`/`is_social_preview`/`social_kind` 迁入 composer；开播、音画、智能/自动播报、自动社交、预览/确认五类准入收拢为纯函数，`blocks_preview` 与 `auto_social_failure`/`AutoSocialFailure`、`llm_fallback_eligible` 承接占用与失败分类。
- 行数：`inbox_runtime.rs` 2,137→2,079；`workbench.rs` 1,372→1,371；composer `inbox.rs` 928→1,458、`reply.rs` 353→381；composer 单测 26→35；S1「桌面 <1,500 行」未达成。
- 门控：composer **35/35**、桌面 **83/0/6**、clippy 0、`check-deps` 19 包、命令面 39 条零漂移、守卫自测 **20/20**、文档链接 22/22、ACC 保持 3/1/30；未改命令/权限/proto/前端/契约。
- 同时复检 30 分钟混合场就绪仍 **BLOCKED**（`danmaku 8796` 无有效信封），本轮未伪造事件。

## 2027-01-02 V6.1 S1 第四刀：审核候选构造与槽位判定迁入 `nai-composer`（[本轮报告](reports/2027-01-02-v61-s1-composer-fourth-cut.md)）

- composer 新增 `preview_slot`/`ReviewSlot`/`PlaybackView`、`social_preview`/`faq_candidate`/`semantic_faq`/`chat_review` 与 `SocialKind`、`LiveReview::matches_preview`/`social_kind`；桌面 `review_live_comment`、`review_live_chat`、`review_live_semantic` 改走纯策略，`social_group_answer` 改收 `SocialKind`。
- 行数：`inbox_runtime.rs` 2,147→2,137；`workbench.rs` 1,369→1,372（仅导入）；composer `inbox.rs` 486→928（含 3 条新测试）；S1「桌面 <1,500 行」未达成。
- 门控：composer **26/26**、桌面 **83/0/6**、clippy 0、`check-deps` 19 包、命令面 39 条零漂移、守卫与自测 **20/20**、ACC 保持 3/1/30；未改命令/权限/proto/前端。
- 同时复检真机就绪门禁仍 **BLOCKED**（`danmaku 8796` 无有效信封），30 分钟混合场待操作员开播与评论。

## 2027-01-02 V6.1 真实文本模型混答复验、TTS-02 长句取证与混合场就绪门禁（[本轮报告](reports/2027-01-02-v61-llm-real-reverify-and-tts02-evidence.md)）

- 真机就绪门禁 `check-real-device-readiness.mjs --seconds 8`：TTS `8080/health ok cuda models=1` 与试听/输出子程序通过，`danmaku 8796` 已监听但 8s 无含 platform 有效信封 → **BLOCKED**，30 分钟混合场需操作员开播并发评论，未伪造。
- `ACC-V561-TTS-02` 取证 `check-tts-longtext-real.mjs`：**5/5**（5 条 WAV + `metrics.json`，294720/286080/266880/170880/346560 样本，`formatOk/notTruncated/withinCap` 全真）；听感待操作员复核，ACC 保持 pending。
- 真实文本模型混答复验 `check-p3-llm-real.mjs`：**30/30 通过**（48.6s），当前模型 `agnes-3.0-flash`，`test_model_real` 2082ms；真实回复 `samples=played=18119`、`ReplyTiming` 完整；业务缺依据不播、注入不泄露、停止后 18.7s 无晚到、trial 语义命中/未命中；TLS 建连 0.7–1.1s 回到 3s 预算内（上一轮 1.3–3.3s）。
- 边界：事件为回环合成，非真实平台评论、非 30 分钟混合场、非数字人场次；ACC 保持 3/1/30，未改生产代码/命令/权限/契约/前端；设备电平与 OBS/平台推流、账户侧 500 仍待操作员。

## 2027-01-02 V6.1 schema 生成漂移收口（[本轮报告](reports/2027-01-02-v61-schema-generated-ts-drift.md)）

- 两项既有漂移均因 schema 先行变更未再生 TS 类型：`avatar-worker` 的 `backend` 对象取代 `python` 并移除 `mapping_reader`（`b9a7e74`、`871b42d`），`live-session` 移除 `worker`；前端对旧字段无引用。
- `cargo xtask schema` 重生成后仅两份 TS 配置类型变化，Rust/C++/Python 生成物零变化；未触碰命令面、权限表、proto 与前端协议。
- 门控：`schema --check` 零漂移、`contracts-ts` typecheck 通过、相关契约测试 36/36、前端构建成功、ACC 保持 3/1/30；本机 symlink `os error 1314` 仍阻断 sqlite 一项，不放宽断言。
- 遗留：30 分钟混合场 readiness、OBS/平台推流与 agnes-ai 账户侧 HTTP 500 待操作员验收。

## 2027-01-01 V6.1 一键开播 `PREPARE_FAILED` → `SESSION_EXITED` 真机闭环（[ADR 0235](adr/0235-maintenance-budget-alignment.md) · [本轮报告](reports/2027-01-01-v61-one-click-live-session-exited.md)）

- `PREPARE_FAILED` 是 `AUDIO_LIVE_FALLBACK` 白名单的标准降级文案；逐层解锁旧配置 verbatim 路径、sealed 探针不同构、辅助进程静默退出后，定位最终根因为 `maintenance_timeout_ms=900000` 与 `Operation::maintenance`/`maintenance_child` 及 schema 240000 上限冲突，导致 `Prepare` 阶段 `InvalidArgument` 终止私有控制进程。
- ADR 0235 统一维护预算为 900000（业务 45s/控制 4s 不变），并在 `control.rs` 与 `workbench.rs` 加有界启动/阶段诊断；`setup.rs`/`process.rs` 全量剥离 `\\?\` 前缀，桌面 Python 探针改 sealed 同构并输出三层退出码。
- 真机 `session-1798818499051112500`：`stderr` 空、`tts-warmup` 746ms、worker 完成 warmup 与 4 个 business block、127 帧设备播放 `121467/121467`、峰值 -13.5 dBFS / RMS -27.2 dBFS、`live_status=COMPLETED` 且三准备标志全真；未回退纯语音。
- 门控：核心 Rust 单测、clippy、前端、命令目录 39、架构守卫、凭据扫描通过；本机 symlink `os error 1314` 仍阻断 sqlite 一项，ACC 保持 3/1/30，schema 既有两项生成漂移未处理。

## 2027-01-01 V6.1 开播无反应诊断与 sealed worker 编译器发现修复（[本轮报告](reports/2027-01-01-v61-live-start-and-sealed-msvc.md)）

- 开播被拒根因：纯语音接收在线且 `narration` 挂住未收尾（设备 `PROCESS_FAILED`），命中 `LIVE_VOICE_ACTIVE`；执行 `live_inbox(stop)` 后真实「开播」按钮恢复进入播报流程。
- 「设备电平不可用 / 设备采样未回报」为无真实设备回执时的诚实显示（设计内），非故障根因。
- 视频侧预热失败根因：sealed worker（`env_clear`）下 `vswhere.exe` 返回 exit 5，`avatar_windows_compiler.py` 硬失败 → `MODEL_PREPARATION_FAILED`；改为优先本地枚举 VS 安装目录（vswhere 仅回退），sealed 复现与 Python 单测 4/4 通过。
- 遗留：`default-avatar.json` 仍为旧配置（240s、verbatim 路径）需走一次 `select_portrait/apply` 刷新；桌面进程 `select_portrait` 报 `PYTHON_DEPS_MISSING`（同解释器在 shell 探针全过）待补候选/probe 诊断日志。

## 2027-01-01 V6.1 工作台空白页修复：WebView2 渲染进程启动与沙箱权衡（[ADR 0234](adr/0234-webview2-renderer-startup.md) · [本轮报告](reports/2027-01-01-v61-webview2-blank-page.md)）

- 故障：普通启动空白；WebView2 子进程无 `renderer`、CDP 页面 url 空且 JS 超时，内嵌 bundle 与隔离实例均正常（非前端回归）。
- 根因：本机 WebView2 Runtime 159.0.4402.78 沙箱无法 spawn renderer；同源隐患是 `window.data_directory` 直接使用 `DataRoot::resolve` 的 `\\?\` verbatim 路径。
- 修复：主窗口改由 `WebviewWindowBuilder` 构建（保持 label/url/尺寸一致），`plain_path` 剥前缀 + 单测，Windows 默认附加 `--no-sandbox`（保留 wry 默认禁用特性，`NAI_WEBVIEW2_KEEP_SANDBOX=1` 退出）；干净启动出现 renderer，页面恢复。命令面零变更。

## 2027-01-01 V6.1 直播页「数字人」弹层：肖像预览选择/上传迁移（[本轮报告](reports/2027-01-01-v61-live-desk-avatar-picker.md)）

- 操作员需求：舞台「数字人」按钮弹层选择肖像（预览列表，选择后更新舞台画面）+ 弹层上传肖像；设置页视频模型页移除肖像功能。命令面零变更（复用 `live_default_config` 四动作，目录 39 条不变）。
- Rust `VisualView` 新增 `previews`（每肖像 base64 缩略图，同 `preview` 界限逻辑）；前端 `live.tsx` 新增「数字人形象」弹层（预览网格/上传/裁剪，选择即重装配会话并刷新舞台），`pages-ops.tsx` 移除 `PortraitCard` 并留迁移指引；样式新增 `.portraitGrid`。
- 门控：frontend-gate 4 步过、桌面 81/0/6、clippy 0、fmt 遗留 262 处（stash 对照基线一致，零新增）、架构守卫过（三面 39 对齐）；CDP harness 端到端全过（弹层网格/选中态/上传/裁剪、舞台绑定、设置页肖像 UI 移除 + 指引在位）。

## 2027-01-01 V6.1 工作台网络代理设置：外部请求可经显式代理访问（ADR 0233）

- 背景：全机 DNS fake-IP 中继到模型端点的 TLS 建连 1.3–3.3 s 波动卡 3 s 连接预算；操作员需要工作台内自助代理开关。
- 适配器新增 `run_via`/`run_via_connect_budget`/`validate_proxy`（旧签名零改动；显式代理先 `no_proxy()` 再 `Proxy::all`；回环目标始终直连）；host 门面同构转发；`WorkbenchSetting::NetworkProxy` 设置行；桌面 `network_proxy` 命令（命令目录 38→39，权限文件由目录工具再生）；7 个 LLM 调用点全部穿参；UI 设置页新增「网络代理」卡片。
- 门控：适配器 43/0（+4）、host 24/0、桌面 81/0/6、clippy 0、守卫通过（39 条三面对齐）、红线 20/20、依赖边界 19 包、OpenSpec 207/0、凭据扫描 4,007 文件 0 诊断、ACC 3/1/30 不变。
- 端到端探针：代理 save/read 往返成功，test_model 代理开/关失败签名不同（代理链路真实生效）；剩余卡点转移至 agnes-ai 服务端 500（假密钥对照 401 干净，需操作员核对账户/模型）。
- 环境发现：WebView2 `LOCALAPPDATA` 重定向 + CDP 调试端口组合稳定触发 0x8007139F（HEAD 复现，非回归）——5 个 p3 harness 脚本统一切换为 `WEBVIEW2_USER_DATA_FOLDER` 隔离。

## 2027-01-01 V6.1 视频直播闭环离线语音就绪诊断：壳产物缺陷修复、全管道真机读数与 LLM 连接预算边界

按「cosyvoice3 offline 语音推进视频直播闭环」做只读诊断 + 真机 harness 证据（[本轮报告](reports/2027-01-01-v61-live-loop-offline-readiness.md)）：三轮 `check-p3-llm-real.mjs`（合成回环弹幕 + 隔离根 + 操作员模型真实调用）30 项检查 21 过 9 败。两个独立定位：**GUI 壳不渲染**（CDP 异常捕获得 `NightSession provider missing`，静态排查 UI/依赖均无回归，产物对照定位为 13:42 的一次性缺陷 vite 产物 `BrnuTZ2A`——同源码重建哈希 `C1zcl14g` 稳定且壳 2s 挂载，属构建产物缺陷非源码回归）；**LLM 调用超时**（env 门控出口 note 拿到原始错误 `WORKBENCH_ERROR_DEADLINE_EXCEEDED`，note 已回退；实测直连 TLS 建连 1336/3266/2024 ms 波动越过 `run` 硬编码 3s 连接预算，chat 路径预算再被弹幕事件剩余窗口收窄；代理变量二分排除；12-31 三场 30/30 属当时建连更快的窗口差异，非代码回归，3s 连接预算为既定设计不放宽）。真机走通面：fallback 回复（`model_fallback`，不调模型）经 cosyvoice3 offline 合成 65269 样本、设备完播、`settle state=Complete`，event 1 LLM 失败后 event 2/3 立即起播无锁死——`PlaybackState::Aborted` 修复在真实链路复验；短句塌缩与 `review_expired` 两笔挂账确认闭环。生产代码零净差（clippy 0、`git diff` 干净），34 ACC 3/1/30 未改。二次观察：LLM 连续失败 + TTS 串行播 fallback 时一次 `review_expired`（queue_ms=22496 队列积压），LLM 正常工况不出现，记观察项。剩余前置（30 分钟混合场）：操作员模型端点在当前网络可用（或明确以 fallback 工况打场次）+ 真实弹幕事件。

## 2027-01-01 V6.1 S2 判据③：桌面并入根 workspace，单 `Cargo.lock` 收口

执行 [ADR 0231](adr/0231-shell-storage-engine-facade.md) 后 S2 三判据最后一项（[本轮报告](reports/2027-01-01-v61-single-cargo-lock-merge.md)、[ADR 0232](adr/0232-single-cargo-lock-workspace-merge.md)）：桌面因 Tauri 历史 `exclude` 在根 workspace 外形成双 `Cargo.lock`，同名依赖双版本分叉（`jiff` 0.2.38/0.2.46 并存）、两份 lock 人工同步漂移无守卫。据此桌面并入根 workspace：根 `members` 加桌面、删 `exclude`（`default-members` 不含桌面，裸 `cargo test` 行为不变）；桌面删空 `[workspace]` 段与镜像 profile 段（sha2/nai-media-core 根已有同值覆盖；桌面 dev 构建另自然获得根既有的 `nai-runtime-core`/`nai-foundation-sqlite` opt-level=2 覆盖——根为实时路径的既定决策，桌面本就该一致），补 `[package.metadata.nai] layer="app"`（`check-deps` 硬要求，app 层 tauri 合法），其余元数据保持字面值；删桌面 `Cargo.lock`，根 lock 一次在线重解析收编桌面树（**614 包**，双版本分叉收敛）；`cargo metadata --locked` 通过即 CI `--locked` 等价校验，门控命令全部不变。顺手修正上轮 `endpoint_path` 引入的 1 处格式。被否备选：双 workspace 脚本同步 lock（人工同步正是要消灭的漂移源）、workspace inheritance 元数据（无行为收益的声明面改动）、桌面标 media 层（桌面是应用壳非媒体 worker）。读数：桌面 check/单测 通过 / 79/0/6、clippy 0、依赖边界 **19 包**、守卫通过（例外 0）、红线自测 20/20、workflow 契约 14/14、ACC 3/1/30 未改、OpenSpec 207/0、凭据扫描 4,003 文件 0 诊断、frontend-gate 通过、`git diff --check` 干净；桌面首次纳入根 fmt 暴露 255 处既有遗留（合并前从未被根 fmt 检查，历史只读记录不修）。**S2 三判据全部达成**（① studio 零 host、② 桌面零直连、③ 单 lock）。残余：桌面 fmt 255 处清理（可选轮）、存储 trait 端口化（新账）；未跑 Rust 大套件/真机/CI（本地已做 `metadata --locked` 等价校验，CI `--locked` 构建待下次流水线验证）。

## 2027-01-01 V6.1 S2 收口：桌面存储使用改道 engine `shell_storage` 装配层门面，例外清单清零

执行 [ADR 0230](adr/0230-faq-llm-provider-host-facade.md) 后例外清单最后一块（[本轮报告](reports/2027-01-01-v61-shell-storage-engine-facade.md)、[ADR 0231](adr/0231-shell-storage-engine-facade.md)）：最后 6 处为 `nai_foundation_sqlite` 的 import 行，分布 6 文件（chat/faq_catalog/video_library/visual_settings/voice_library/workbench），符号使用 76 处分三类——设置持久化（`DataRoot`+`WorkbenchSetting`+`persist_setting_state`/`setting_state`/`data_path`）、资产导入（`AssetKind`/`ImportOptions`）、studio 端口装配（仅 workbench.rs 构造三个 SQLite Store + `StoreError`）。**首试 host `persistence` 门面被守卫正确拦截**：`FORBIDDEN_DOMAIN_DEPS`（ADR 0149 分层决策）禁止域 crate 依赖存储实现，与 audio-cpal/llm-openai（不在域禁令内）不同，已完整撤销 host 侧改动。改道 engine：`apps/workbench-engine/src/shell_storage.rs` 新增 `pub use nai_foundation_sqlite::{studio, workbench_store}` 原样再导出 + TypeId 同源自测——依据 ADR 0149「engine 负责装配」，桌面本就链接 engine lib，零新增 crate、零守卫禁令改动；桌面 6 文件 import 改 `nai_workbench_engine::shell_storage::…`，76 处符号使用零改动；桌面 `Cargo.toml` 移除 `nai-foundation-sqlite` 直连与 `nai-llm-openai` 死声明（上轮代码归零后漏摘的 Cargo 声明）。守卫例外清单清空 `DESKTOP_ADAPTER_EXCEPTIONS = []`（10 文件 44 处 → 0），禁令正则 5 条保留；红线测试改写为「清单清空冻结」形态（冻结 0 + sqlite/llm 直连样例必须报错）。被否备选：host 门面（域禁令）、完整 trait 端口化（ADR 0228 预设，需整套端口设计属多轮存储层演进，另行记账）、放行红线（等于放弃收口）。读数：engine `--lib` 1/0、桌面单测 79/0/6、clippy 0、新文件 rustfmt clean、守卫通过（例外 **0**）、红线自测 20/20、依赖边界 18 包、ACC 3/1/30 未改、OpenSpec 207/0、凭据扫描 4,001 文件 0 诊断、frontend-gate 通过、`git diff --check` 干净；桌面 `Cargo.lock` 移除两条适配器直连边。**S2 判据②达成**（桌面零五 crate 直连；判据① studio 零 host 已达成；判据③双 lock 合并另轮）。残余：双 lock 合并、存储 trait 端口化另行记账；未跑 Rust 大套件/真机/CI。

## 2027-01-01 V6.1 S2 第三块摘除：FAQ 语义的 LLM 运行与凭据保险库进 host `llm_provider` 门面

执行 [ADR 0229](adr/0229-tts-provider-host-facade.md) 后例外清单第三块（[本轮报告](reports/2027-01-01-v61-faq-llm-provider-host-facade.md)、[ADR 0230](adr/0230-faq-llm-provider-host-facade.md)）：`faq/semantic.rs` 独占 `nai_llm_openai` 13 处（桌面最后一个 LLM 簇），用法分三类——LLM 运行入口 `run`/`run_with_connect_budget` 4 处（请求/结果形状 `LlmWorkerRequest`/`LlmWorkerResult` 来自 `nai-contracts`，桌面本就不经适配器命名）、凭据保险库 `credential::{parse,store,load,delete}` + `vault::{seal_model_key,open_model_key}` 8 处（纯函数转发，桌面自定错误码映射）、URL 校验 `endpoint` 1 处（桌面只用返回 Url 的 `.path()`）。据此 host 新增 `llm_provider` 门面：`credential`/`vault` 子模块经 `pub use` 原样再导出（无数据形状需镜像，零漂移）、`endpoint_path(value, allow_loopback) -> Result<String, WorkbenchError>`（转发引擎 URL 校验返回归一化路径，桌面不再命名适配器 Url 类型）、`run`/`run_with_connect_budget` 逐参数转发保持 `LlmWorkerResult` 形状；桌面 `faq/semantic.rs` 顶部 `use nai_workbench_host::llm_provider as llm;`，13 处全部改走门面，`LLM_URL_INVALID`/`LLM_URL_NEEDS_BASE`/`LLM_AUTH_FAILED` 等错误码映射与连接预算逐字不变；host 增 `nai-runtime-core` 依赖（`Operation` 转发所需）。守卫例外清单摘出 `faq/semantic.rs`（7→6 文件，19→6 处：`nai_llm_openai` 13→**0**、`nai_foundation_sqlite` 6、`nai_audio_cpal` 0），红线测试冻结值同步改 6。被否备选：镜像 credential/vault 函数签名（纯转发做镜像只造两处维护点）、再导出 `reqwest::Url`（把 reqwest 类型泄进桌面签名）、run 入口收进 host 侧错误映射（错误码映射是桌面命令面策略，chat/story/faq 各不同）。读数：host 编译+`--lib` 24/0（新增 `endpoint_path` 转发自测）、桌面单测 79/0/6、clippy host/桌面 0、新文件 rustfmt clean（既有 9 处遗留与 HEAD 一致不属本轮）、守卫通过（38 命令/例外 6/490 历史路径）、红线自测 20/20、依赖边界 18 包、doc-links 22/22、ACC 3/1/30 未改、OpenSpec 207/0、凭据扫描 3,998 文件 0 诊断、frontend-gate 通过、`git diff --check` 干净；两份 `Cargo.lock` 同步（host 依赖列表增 `nai-runtime-core` 边）。残余：例外清单 6 文件 6 处全部为 `nai_foundation_sqlite`（端口化单独记账）、双 lock 未合并。未跑：`xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）、验收 Python、`p3-*` 真机、数字人端到端、CI。

## 2027-01-01 V6.1 S2 第二块摘除：TTS 设置与音色探测进 host `tts_provider` 门面

执行 [ADR 0228](adr/0228-voice-recorder-host-facade.md) 后例外清单第二块（[本轮报告](reports/2027-01-01-v61-tts-provider-host-facade.md)、[ADR 0229](adr/0229-tts-provider-host-facade.md)）：本簇 22 处（`tts_settings` 17、`setup` 3、`voice_library` 2）分两类——serde 数据类型 `cosyvoice::{Config, ProviderSpec}`（与引擎共享的设置 JSON schema，桌面反序列化/匹配/写回，不应镜像复制会漂移）与活体 HTTP 探测（`qwen::discover`、`audiocpp::{health, list_voices}` 与内层 `.config()`/`.check()`，桌面逐 provider 手写分派）。据此 host 新增 `tts_provider` 门面：数据类型 `pub use` 原样再导出（单一 schema 来源），探测封装为 `validate`（不触网规格校验）/`list_voices`/`check`（先 validate 后活体检查）/`audiocpp_health`/`audiocpp_voices`（voice_library 重启轮询）/`check_config(&Config) -> Result<(), WorkbenchError>`（setup 用）；错误码逐字保留 `TTS_CONFIG_INCOMPLETE`/`TTS_CONFIG_INVALID`/`TTS_QWEN_CHECK_FAILED`/`TTS_AUDIOCPP_CHECK_FAILED`，探测顺序与错误优先级不变。桌面 `tts_settings`（类型路径 + `config`/`health`/`list_voices` 方法体，含 5 条 `#[cfg(test)]` 离线用例路径）、`setup`（`SETUP_TTS_*` 映射不变）、`voice_library`（轮询）全部改调门面；host 增 `nai-llm-openai` 依赖。守卫例外清单摘出 `tts_settings/mod.rs` 与 `setup.rs`（9→7 文件，41→19 处：`nai_llm_openai` 35→13（仅 FAQ 语义）、`nai_foundation_sqlite` 6、`nai_audio_cpal` 0）；`voice_library` 双违规（llm 已摘、sqlite 在册）保留。被否备选：类型迁 `runtime-core`（跨引擎/适配器大搬迁超 S2 范围）、host 自有镜像 struct（必漂移）、只 re-export 子模块不开门面（给桌面开后门）。读数：host 编译+`--lib` 23/0、桌面 `cargo check` 通过与单测 79/0/6（离线错误码用例经门面逐字通过）、clippy host/桌面全目标 0、改动文件 rustfmt 通过、守卫通过（38 命令/例外 7/490 历史路径）、红线自测 20/20、依赖边界 18 包、契约 278/278 + 平台 23/23、ACC 3/1/30 未改、OpenSpec 207/0、凭据扫描 3,995 文件 0 诊断、`git diff --check` 干净；两份 `Cargo.lock` 同步。残余：`faq/semantic.rs` 13 处（下一块）、`nai_foundation_sqlite` 6 处端口化、双 lock 未合并。未跑：真实 TTS 服务的设置探测真机点按、`xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）、验收 Python、`p3-*` 真机、数字人端到端、CI。

## 2027-01-01 V6.1 S2 第一块摘除：语音录制门面进 host，桌面不再直连 cpal

执行 [ADR 0227](adr/0227-desktop-adapter-redline.md) 例外清单的第一块摘除（[本轮报告](reports/2027-01-01-v61-voice-recorder-host-facade.md)、[ADR 0228](adr/0228-voice-recorder-host-facade.md)）。摘除顺序重新评估：原设想的「最小块」`nai_foundation_sqlite`（6 处字面）实为最深耦合——`DataRoot` 作持久化句柄穿透 chat/faq_catalog/video_library/visual_settings/voice_library/workbench 六模块，装配点直接构造 `SqliteLibraryStore`/`SqliteSevenDomainMemoryStore`/`SqliteStoryStore` 注入 studio 端口，另用 `persist_setting_state`/`setting_state`/`data_path` 与 `AssetKind`/`ImportOptions`/`StoreError`/`WorkbenchSetting`，需整套端口设计，改为单独记账；真正的最小块是 `nai_audio_cpal`（3 处：枚举默认输入设备→开始录制→停止取 WAV/时长/溢出），是 shell 服务而非多实现领域端口，为它设 trait 属无收益间接层。据此：host 新增 `voice_recorder` 门面（`start_default()`/`Recorder::{overflowed, stop}`/`Clip { wav_bytes, duration_ms }`，host 自有数据形状不向桌面导出适配器类型；错误沿用命令面既有 `VOICE_RECORD_UNAVAILABLE`/`VOICE_RECORD_TOO_SHORT`，`Result<_, &'static str>` 桌面逐字转发；`Recorder` 丢弃即停流语义与适配器一致），host 增 `nai-audio-cpal` 依赖（不在 host 域 crate 禁令内）；桌面 `commands/runtime.rs` Start/Stop 改调门面、`workbench.rs` 状态字段改 `Mutex<Option<nai_workbench_host::voice_recorder::Recorder>>`、`Cargo.toml` 移除 `nai-audio-cpal` 直连；守卫例外清单摘出 `commands/runtime.rs`（10→9 文件，44→41 处：`nai_llm_openai` 35 / `nai_foundation_sqlite` 6 / `nai_audio_cpal` **0**），红线测试冻结值同步改 9。命令面、JSON 形状、错误码、行为全部不变。读数：host 编译+`--lib` 23/0、桌面 `cargo check` 通过与单测 79/0/6、clippy host/桌面全目标 0、改动文件 rustfmt 通过、守卫通过（38 命令/例外 9/490 历史路径）、红线自测 20/20、依赖边界 18 包、契约 278/278 + 平台 23/23、ACC 3/1/30 未改、OpenSpec 207/0、凭据扫描 3,992 文件 0 诊断、`git diff --check` 干净；两份 `Cargo.lock` 同步（根增 host→audio-cpal 边，桌面移除直连条目）。残余：例外清单 9 文件 41 处、`nai_foundation_sqlite` 端口化单独记账、双 lock 未合并。未跑：真实声卡语音录制（本机无声卡）、`xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）、验收 Python、`p3-*` 真机、数字人端到端、CI。

## 2027-01-01 V6.1 S2 第一步：桌面适配器直连红线与例外清单冻结（只减不增）

启动 [ADR 0213](adr/0213-rust-first-cleanup-and-port-inversion.md) 的 S2 依赖倒置收口，按绞杀者顺序先固化红线（[本轮报告](reports/2027-01-01-v61-desktop-adapter-redline.md)、[ADR 0227](adr/0227-desktop-adapter-redline.md)）：现状核查发现 S2 三判据中 studio 零 `nai_workbench_host` 已达成且有守卫红线（`FORBIDDEN_STUDIO_HOST_*`），桌面五 crate 直连未收口（`apps/workbench-desktop/src` 10 文件 44 处：`nai_llm_openai` 35——FAQ 语义检索、TTS 设置 `ProviderSpec`/`discover`/`list_voices`、setup 的 `cosyvoice::Config`、voice_library 的 audiocpp 健康/音色；`nai_foundation_sqlite` 6——7 文件的 `workbench_store::{DataRoot, WorkbenchSetting}` 类型导入；`nai_audio_cpal` 3——麦克风枚举/录制与 `Recorder` 状态；`nai_avatar_2d`/`nai_plugin_sdk` 0 处，crate 已删保留禁令防改名回归），单 `Cargo.lock` 未合并；`nai-workbench-host` 只依赖 contracts/studio，不是这些功能的封装点，收口需逐块设计端口。据此本轮只做红线与库存冻结：守卫新增 `DESKTOP_FORBIDDEN_ADAPTER_CODE`（5 正则、剥注释匹配 `apps/workbench-desktop/src/**/*.rs`）、`DESKTOP_ADAPTER_EXCEPTIONS`（10 文件显式冻结）与 `desktopAdapterErrors`（例外外违规报错 + 例外文件不再含违规引用时报错强制摘除），summary 记录「例外 10 个，只减不增」；验收测试新增 3 条红线（非例外违规/注释豁免、例外热度与规模冻结 10/5、真实仓库桌面源码零额外违规）。未收口 44 处直连、未合并双 lock，不宣称 S2 完成。读数：守卫通过（38 命令/例外 10/490 历史路径）、红线自测 20/20（+3）、契约 278/278 + 平台 23/23、ACC 3/1/30 未改、OpenSpec 207/0、依赖边界 18 包、前端门控通过、凭据扫描 0 诊断、`git diff --check` 干净；无 Rust 改动未重跑 Rust 套件。下一步按清单逐块摘除（建议 `nai_foundation_sqlite` 6 处 → `nai_audio_cpal` 3 处 → `nai_llm_openai` 35 处），之后单 lock 合并。

## 2027-01-01 V6.1 TTS 流式投递下的预准备：warmup 跟随解析投递，prepared assets 维持封存拒绝

兑现 [ADR 0224](adr/0224-tts-stream-leadin-prefill.md) 遗留的「`streaming` 投递下预准备是否开放」（[本轮报告](reports/2027-01-01-v61-tts-streaming-warmup-dispatch.md)、[ADR 0226](adr/0226-tts-streaming-warmup-dispatch.md)）：只读核对发现矛盾——静默预热（`voice_preparation::prepare`）的门是 `sealed_mode()`，显式 `Streaming` 在任何 provider work 前报 `InvalidArgument`（`TTS_PREPARATION_FAILED`，attempts=0），但门后调用的是 `cosyvoice::stream`（live 分派），`Auto` + 声明流式 provider 的预热已经在走 SSE 增量传输；即对声明流式的 provider，`Auto` 预热与显式 `Streaming` 预热路径完全相同，前者放行后者拒绝，拒绝没有保护任何东西，只让流式操作员失去预热（单飞 audio.cpp 服务恰是最需要预热的目标）；内容预生成（`prepared_cache` → `tts::sealed`/`prepared_asset::identity`）则是真封存面：整段传输、封存句缓存键、`VerifiedFrames` + 帧门控消费，流式偏好无法被整段产物兑现，且流式 live 路径消费的是 `script_source` 预取槽而非缓存产物。据此：`prepare` 的门从 `sealed_mode()` 改为 `delivery_mode()`（只拒绝不可兑现请求：`Streaming` + 无增量能力仍 `InvalidArgument` 于 provider work 前，错误与现状相同、无静默降级），传输由既有分派决定，`Auto`/`Sentence` 行为逐字不变；`prepare` 拆出可注入的 `prepare_with(config, text, parent, attempts, wait, synth)`（公开 `prepare` 传真实 `wait_idle`/`stream`）；`prepared_asset::identity` 的 `sealed_mode()` 不变；语义澄清：ADR 0216 的「显式 streaming 不静默降级」约束的是有释放面的入口，预热 sink 丢弃一切、没有监听方，投递偏好只意味着「预热将要用的传输路径」；未改适配器、`speech/tts.rs`、`script_source.rs`、`prepared_asset.rs`、`stream_output.rs`、`control.rs`、配置 schema、命令面、权限表、前端与 34 ACC。读数：代码 1 文件 +79/−26；引擎库 141/2/7（净 +1：删 `sealed_warmup_refuses_forced_streaming_before_provider_work`，增 `an_unhonourable_streaming_request_is_refused_before_provider_work` 与 `a_streaming_warmup_follows_the_live_dispatch_into_the_discard_sink`；2 项 `native_*` 缺 `NAI_AVATAR_PYTHON` 既有边界）、`voice_preparation` 6/0、引擎集成 narration 7/0/7 ignored、cosyvoice_audition 0/0/6、宿主 --lib 23/0 与全包 40/0/36 ignored（重建引擎 exe 后带三环境变量、`-j 1`）、clippy engine 全目标 0、改动文件 rustfmt 通过、守卫通过+自测 17/17（38 命令/490 历史路径）、依赖边界 18 包、契约 278/278 + 平台 23/23、ACC 3/1/30 未改、OpenSpec 207/0、凭据扫描 0 诊断、前端门控通过、`git diff --check` 干净。无 EOS 模型在预热文本上生成到预算（bounded 144 000 样本）判 `ResourceExhausted`+`TTS_SAMPLE_LIMIT`——与 `Auto`+能力声明既有行为一致非回归。残余：`streaming`+`prepared_cache` 组合仍在内容预生成处失败（文档约束，不做启动面校验）。未跑：真实机器 warmup 场次（`Prepare` 命令 + `tts-warmup.json`）与听感、`xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）、验收 Python、`p3-*` 真机、数字人端到端、CI。

## 2027-01-01 V6.1 TTS 流式在线分位统计：固化只读探针脚本与指标/分位口径

兑现 [ADR 0224](adr/0224-tts-stream-leadin-prefill.md) 遗留的「在线分位统计脚本」（[本轮报告](reports/2027-01-01-v61-tts-streaming-stats-probe.md)、[ADR 0225](adr/0225-tts-streaming-stats-probe.md)）：前两轮在线读数来自 `/tmp/tts_probe*.mjs` 一次性脚本（手抄 `SEQ`、手工汇总），不可复现；本轮新增只读脚本 `scripts/probe-tts-streaming-stats.mjs`（313 行、零依赖 ESM）：请求形状与 `audiocpp::streaming_observed → qwen::stream_protocol → tts::run_stream` 同形（`model`/`voice:""`/`input`/`language:"chinese"`/`response_format:"pcm"`/`stream_format:"sse"`/`max_tokens`，无 Authorization），先读 `GET {endpoint}/models` 核对 `mode == "streaming"` 否则拒绝采样（与 `audiocpp::check` 同口径），并校验响应 `content-type` 以 `text/event-stream` 开头；指标固定 24 kHz 口径：`ttftMs`（请求→首个 delta）、`sealMs`（→`speech.audio.done`）、`wallMs`、`lastDeltaMs`、`audioMs`、`rtFactor=audioMs/(seal−ttft)`、`deltas`、`firstBlockSamples`、`leadSamples`（首块起连续零样本、跨块累计）、`immediateDryMs`，每个 `--prefill`（默认 2 400/28 800/48 000）按 `prefill_ready` 规则重放 `startMs`/`leadInMs`/`dryMs`；分位取最近秩序统计量（升序第 `ceil(p/100·n)` 个、1 起、不插值）输出 `min/p50/p90/p95/max`，`dryRuns` 与失败轮次单独计数（非 2xx、非 `text/event-stream`、非 JSON 事件、奇数/空 delta、`DONE` 早于回执、回执前无音频、EOF 无回执、`error` 事件、超时），不混入分位；证据 JSON 保留每轮 `arrivals`（`[毫秒, 累计样本]`）与失败原文（截断 200 字节），不落 PCM 内容、不写配置/数据根/生产代码/验收台账；边界 `--attempts` 1–60（默认 12）、`--max-tokens` 1–2 048（默认 120）、`--timeout` 1–600 s（默认 60）、`--prefill` 1–96 000、`--text` ≤1 024 字节、`--endpoint` 须为无凭据/查询串的 HTTP 地址。不写生产代码、不改适配器、协议字段、配置 schema、命令面、权限表、前端与 34 ACC。读数：脚本自检 `node --check` 通过、离线 `cosyvoice3` 拒绝（`mode=offline`）、`--attempts 61`/`--max-tokens 2049`/`--prefill 0`/带凭据端点均按预期报错、单次冒烟 `ok=1/1 ttft=259ms seal=663ms audio=1840ms rt=4.56`；在线采样（`127.0.0.1:50004` `qwen3-base-stream`）`--attempts 16 --max-tokens 120` 16/16 成功：`ttft` min 30/p50 33/p90 40/p95 42/max 42 ms、`seal` 1 019/1 638/1 712/1 731/1 731 ms、`audio` 5 840–9 520 ms（12 轮 9 520，3 轮提前结束 5 840–6 640）、`rtFactor` 5.62/5.89/6.02/6.05/6.05×、`deltas` 9–13、`leadSamples` 恒 2、立即释放与三个预填干涸 0/16、预填起播 p50 86/273/423 ms；`--attempts 12 --max-tokens 275` 12/12 成功：`ttft` 31/35/40/44/44 ms、`seal` 2 795/3 763/3 814/3 833/3 833 ms、`audio` 15 600–21 920 ms、`rtFactor` 5.65/5.86/5.92/5.96/5.96×、`deltas` 19–26、干涸 0/12、预填起播 p50 86/274/427 ms；两轮 28/28 均为快速工况（机器空闲，未人为造负载）。门控：架构守卫通过+自测 17/17、依赖边界 18 包、契约 278/278 + 平台 23/23、ACC 3/1/30 未改、OpenSpec 207/0、前端门控通过、凭据扫描 3,987 文件 0 诊断、`git diff --check` 干净。未跑：Rust 测试套件（无 Rust 改动）、慢速工况定向复采、`xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）、验收 Python、真实声卡听感、`p3-*` 真机、数字人端到端、CI。未做：慢速工况自动分桶、脚本 CI 化、`streaming` 投递下预准备是否开放。

## 2027-01-01 V6.1 TTS 流式句首缓冲：试听按投递选用 2 秒设备预填，不做前缀 trim

补完 [ADR 0223](adr/0223-tts-streaming-sse.md) 遗留的「句首缓冲/前缀 trim 策略」（[本轮报告](reports/2027-01-01-v61-tts-stream-leadin-prefill.md)、[ADR 0224](adr/0224-tts-stream-leadin-prefill.md)）：只读测量 `127.0.0.1:50004` 的 `qwen3-base-stream`（pcm+sse，20 次采样）得前导静音恒 2 样本（0.08 ms，前缀 trim 无收益），首块 80 ms 后接 3 840/7 680/15 360 至稳定 23 040 样本（960 ms）；速度随负载切换：慢速 0.83–1.74×（逐块重放：立即释放干涸 67/805/1 969 ms，0.1 s 预填干涸 0/574/1 574 ms，最早连续起点需 240/1 200/2 160 ms），快速 5.77–6.30×（立即与 0.1 s 预填均不干涸，2 s 预填起播 397–828 ms 对比 0.1 s 的 82–494 ms）。设备侧 `Options::default().prefill_samples=2400`（0.1 s）；试听（`live/audition_control.rs` 非封存分支）是唯一无 `PcmGate` 的流式入口，断供以 `NAI_STREAM_DEVICE_UNDERRUN reason=PCM_SUPPLY` 失败；数字人/脚本路径已有 `PcmGate`（现场 `prefill_samples: 48000`）与视频帧门控。据此：`audio/stream_audio.rs` 增 `STREAMING_PREFILL_SAMPLES=48_000` 与 `Options::for_delivery(DeliveryMode)`（`Sentence -> 默认 2 400`，`Streaming -> 48 000`，capacity 96 000 不变）；`audition_control` 非封存分支按 `config.delivery_mode()` 取 `Options::for_delivery`（解析失败退回默认，由 `speech::tts::stream` 报原投递错误）；`direct_release`/`PcmGate`/`run_source`/适配器与协议字段不动；明确不做前缀 trim、不加释放层缓冲。读数：代码 2 文件 +71/−8；引擎库 140/2/7（+3 单测；2 项 `native_*` 缺 `NAI_AVATAR_PYTHON` 既有边界）、`audio::stream_audio` 7/0、引擎集成 narration 7/0/7 ignored、cosyvoice_audition 0/0/6、宿主 --lib 23/0 与全包 40/0/36 ignored（带三环境变量、`-j 1`）、clippy engine 全目标 0、改动文件 rustfmt 通过、守卫通过+自测 17/17（38 命令/490 历史路径）、依赖边界 18 包、契约 278/278 + 平台 23/23、ACC 3/1/30 未改、OpenSpec 207/0、凭据扫描 3,982 文件 0 诊断、前端门控通过、桌面工程 `cargo check` 通过。残余：句段长于约 10 s 且持续 0.83× 实时时 2 s 预填仍可能尾段耗尽。未跑：真实声卡连续听感、`xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）、验收 Python、`p3-*` 真机、数字人端到端、CI。

## 2027-01-01 V6.1 TTS 流式接通：按配置声明的 SSE 增量通路、回执校验与样本预算

兑现 [ADR 0216](adr/0216-tts-delivery-mode-and-streaming-capability.md)/[ADR 0222](adr/0222-tts-sealed-entries.md) 遗留的「真实流式 provider」（[本轮报告](reports/2027-01-01-v61-tts-streaming-sse.md)、[ADR 0223](adr/0223-tts-streaming-sse.md)）：本机 WSL 实测 audio.cpp 在 `127.0.0.1:50004` 提供 `qwen3-base-stream`（`mode: streaming`）、`127.0.0.1:8080` 提供 `cosyvoice3`（`mode: offline`，流式请求被拒 HTTP 500 `speech streaming requires a model configured with mode=streaming`），流式契约为请求加 `response_format: "pcm"` + `stream_format: "sse"` + `max_tokens`，响应事件 `speech.audio.delta`（base64 PCM16，24 kHz，首帧 1 920 样本）、`speech.audio.done`、`data: [DONE]`；模型约 3/12 次才自然生成 EOS。据此：退役 `audiocpp::STREAMING` 常量，改为 `AudiocppVoice.streaming: bool`（`serde(default, skip_serializing_if)`，旧配置默认 `false` 且不回写），`check()` 经 `GET /models` 核对 `mode == "streaming"` 否则 `CapabilityUnavailable`；`audiocpp::stream_observed` 更名 `sentence_observed`（行为不变），新增 `streaming_observed`（SSE 增量、不 trim 不缓冲、`accept` 内严格执行 `max_samples` 与偶数长度、超限 `ResourceExhausted` + `TTS_SAMPLE_LIMIT`）；新增 `llm-openai::sse::Decoder`（有界行式 2 MiB、只取 `data:`、跨 chunk 缓冲）；`tts::run_stream` 实现 SSE 传输（三路 select 含 20 ms 取消轮询、`content-type` 必须 `text/event-stream`、非 2xx 经 `failure::response` 丢弃体后 `OutcomeUnknown`、不重试禁重定向）；`stream_event`/`StreamState` 校验回执顺序（`[DONE]` 需先有 `done`、`done` 前至少一个 delta、`done` 后禁 delta、`error` 事件/EOS 无回执/坏 base64/奇数长度/空流均 `ProtocolError`、未知事件忽略）；`max_tokens = clamp(ceil(max_samples/1920)+25, 1, 2048)`；`cosyvoice::stream_observed` 按 `delivery_mode()` 分派（`Streaming` 仅 `Audiocpp`，Qwen `InvalidArgument`），`sealed_observed` 恒句级；`speech::tts::sentence_release` 改注入 `synth`/`issue` 闭包；`adapters/llm-openai/Cargo.toml` 加 `base64 = "=0.22.1"` 并同步两份 `Cargo.lock`；引擎侧 6 处 `AudiocppVoice` 字面量补 `streaming: false`。读数：代码 16 文件 +1 278/−104（含新 `sse.rs` 121 行）；llm-openai lib 40/0、`audiocpp_stream` 13/0/2 ignored、`owner_cancellation` 2/0、`tts` 10/0；引擎库 137/2/7（+2，2 项 `native_*` 为缺 `NAI_AVATAR_PYTHON` 的既有边界）、`speech::` 41/0；引擎集成 narration 7/0/7、cosyvoice_audition 0/0/6、foundation 25/0/10、media_pipe 1/0/1、saved_llm 0/0/2、tts_preparation_native 0/0/1、bootstrap 6/0；runtime-core 81/0；宿主 --lib 23/0、全包 40/0/36 ignored（带三环境变量、`-j 1`）；clippy 两包全目标 0；改动文件 rustfmt 通过；守卫通过+自测 17/17；依赖边界 18 包；契约 278/278 + 平台 23/23；ACC 3/1/30 未改；OpenSpec 207/0；凭据扫描 3,982 文件 0 诊断；前端门控通过；桌面工程 `cargo check` 通过。在线读数：首包 99–1 322 ms 对比整段 1 349–4 843 ms，增量 7–11 段 / 76 800–172 800 样本；模型不生 EOS 的 4 次在累计 466 560 样本后被预算截断为 `ResourceExhausted`；`check()` 在线接受 streaming 模型、对 offline 声明报 `CapabilityUnavailable`。未跑：`xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）、验收 Python、`p3-*` 真机、数字人端到端、CI。

## 2027-01-01 V6.1 TTS P3 入口收口：封存入口恒句级验证，显式流式在封存面失败关闭

补完 [ADR 0216](adr/0216-tts-delivery-mode-and-streaming-capability.md) 遗留的「P3 预准备/试听入口的调度收口」（[本轮报告](reports/2027-01-01-v61-tts-p3-entry-closeout.md)、[ADR 0222](adr/0222-tts-sealed-entries.md)）：核对全仓 TTS 入口后确认三类「封存」入口（先拿全整句/整段再播放、落盘或丢弃）仍按实时投递策略分派——试听封存 `audition_control::sealed_audition` 走 `speech::tts::stream_observed`、预准备资产 `stream_synthesis::generate_media` 走 `speech::tts::stream`、预热 `voice_preparation::prepare` 入口无显式投递校验、预准备身份 `prepared_asset::identity` 在 `delivery_mode()==Streaming` 时让整链报错（`auto` 遇到可流式 provider 即触发）。据此：`nai_runtime_core::tts::Delivery` 增 `sealed()`（`Auto|Sentence -> Sentence`、`Streaming -> InvalidArgument`，不静默降级），`cosyvoice::Config` 增 `sealed_mode()`，`speech::tts` 增 `sealed`/`sealed_observed`（先 `sealed_mode()?` 再 `sentence_release`）并让 `stream` 直接在 `delivery_mode()` 分派（删原 `stream_observed` 包装与 `direct_release` 的 `issue` 参数）；`sealed_audition`→`sealed_observed`、`generate_media`→`sealed`、`prepare` 与 `identity` 改用 `sealed_mode()?`；删除零调用 `stream_synthesis::generate` 与 `FramesOnly`；实时入口（`narration`/`script_source::Pipeline`/`gpu_producer`、`live/control.rs` 启动校验）与两个 provider 的 `STREAMING=false` 声明不变。读数：代码 7 文件 +139/−48；runtime-core 81/0（+1）、llm-openai 33/0（+1）、引擎库 135/2/7（+2，2 项 `native_*` 为缺 `NAI_AVATAR_PYTHON` 的既有环境边界）、`speech::` 39/0、引擎集成 narration 7/0/7 ignored、foundation 25/0/10、media_pipe 1/0/1、studio 112/0、composer 23/0、宿主全包 40/0/36 ignored（补齐 `NAI_WORKBENCH_ENGINE`/`NAI_FOUNDATION_ENGINE`/`NAI_PUBLIC_OUTPUT_KEEPER`）、clippy 三包全目标 0、改动文件 rustfmt 通过、守卫通过+自测 17/17（38 命令/490 历史路径）、依赖边界 18 包、契约 278/278 + 平台 23/23、doc-links 22/22、ACC 3/1/30 未改、OpenSpec 207/0、凭据扫描 3,979 文件 0 诊断、前端门控通过。本机 `127.0.0.1:50000`（audiocpp）与 `127.0.0.1:8000`（Qwen）均无监听且缺 protoc，**真实流式 provider 仍未接入**（首包/整段证据无），`xtask test --suite contracts`/`schema --check`/`kernel`、验收 Python、`p3-*` 真机与数字人端到端未跑。

## 2027-01-01 V6.1 试听/预览收口：删除 PreparedSession 旧单句验收 API

关闭「在用功能迁到新抽象」三项中的最后一项（对应建议「试听 / 预览接 `PreparedSession::play`」）。开工前对调用方做全仓核对，结论是**该建议前提不成立**：`PreparedSession::{prepare, play, play_controlled, play_prepared}` 全仓零调用方（源码、测试、examples、脚本均无调用），且 `play` 的 `manual`（点击/空格开始并写 `awaiting-start.json`）、`diagnostic`（5 秒倒计时、`first-submitted.ppm`、播完静置 15 秒）、`stop_ms`（≤20000）三条分支是旧人工验收形态而非产品接口；数字人音画（含「生成并播放」预览）已在 `PreparedSession` 上（`live_supervisor`→`live/control.rs`：`Command::Start`→`speech::stream_script::play`→`gpu_script`+`play_source`；`PrepareContent`/`PlayPrepared`→`speech::prepared_plan`→`play_prepared_in`）；纯语音「试听一句」是另一条在用链路（`audition_supervisor`→`live/audition_control` 的 `sealed_audition`/`assemble_reply`/`play_audition_pcm`，独立进程走 `audition_plan_in_task`→`stream_audio::audition_plan_with_clock`），设计基线「纯语音不加载视频模型」禁止把它接进 `PreparedSession`（会启动 FlashHead worker）。据此：不接 `PreparedSession`，删除 `PreparedSession::{prepare, play, play_controlled, play_prepared}`、`InputSource::Provider` 与 `stream_audio::audition_in_task`（均零调用方），`play_inner` 去掉 `stop_ms`/`manual`/`diagnostic`/`parent: Option<Operation>` 四个参数与分支、改为必须传入受控 `operation: Operation`（在用 `play_source`/`play_prepared_in` 的语义与原 `0/false/Some(op)/false` 完全等价），`minifb` 引入收为 `{Window, WindowOptions}`。未改 `live/audition_control.rs`、`audition_supervisor`、`live/control.rs`、`stream_script`/`prepared_plan`、协议、命令面、权限表、前端与操作员配置。读数：代码 2 文件 **+5/−206**（`live/stream_output.rs` +5/−181、`audio/stream_audio.rs` −25）；引擎库 133/2/7（与基线一致，2 项 `native_*` 为缺 `NAI_AVATAR_PYTHON` 的既有环境边界）；宿主库 **23/0**；clippy `-p nai-workbench-engine --all-targets -D warnings` 0；改动文件 rustfmt 通过；守卫通过+自测 17/17（38 命令/490 历史路径）；依赖边界 18 包；契约 + 平台矩阵 296/296；ACC 3/1/30 未改；凭据扫描 3,975 文件 0 诊断；本机缺 protoc 致 `xtask test --suite contracts`/`schema --check` 未跑，`xtask test --suite kernel|hosts`、验收 Python、`p3-*` 真机与数字人端到端未跑。见 [报告](reports/2027-01-01-v61-audition-preview-closeout.md) 与 [ADR 0221](adr/0221-audition-preview-closeout.md)。

## 2027-01-01 V6.1 肖像导入收敛到单一照片组件：JPEG、8 MiB、内容寻址

把「在用功能迁到新抽象」三项中的第二项落地（按建议方案 A）：`crates/nai-avatar-files/src/photo.rs` 成为肖像的唯一照片策略——新增 `read_photo_file`（绝对路径、普通非符号链接文件、`1..=8 MiB`、`inspect_jpeg` 校验帧与尺寸）与 `stored_photo_path`，错误码统一为 `PHOTO_*` 族；`adapters/storage-sqlite::workbench_store::import_asset` 按类型拆为 `import_portrait`/`import_voice`/`import_knowledge`，肖像委托照片组件落盘到内容寻址 `avatar-photos/<sha256>.jpg` 并在 `characters` 写 `source_image = avatar-photos/<sha256>.jpg`、`source_hash = sha256`，数据根不再创建 `assets/characters`；桌面 `visual_settings` 删 `validate_source`/`digest`/手写预览与读取，改调 `photo::read_stored_photo`/`stored_photo_path`/`read_photo_file`，`setup.rs` 的 `portrait_sha256` 改取 `read_photo_file` 元数据，photo 错误经一处 `portrait_error()` 映射回原有 `PORTRAIT_*` 界面阻断码；文件选择过滤改 `jpg/jpeg`，`ui/night/api.ts` 与 `ui/night/session.tsx` 的 `PORTRAIT_INVALID` 文案改「不超过 8 MiB 的 JPG」；桌面 `Cargo.toml` 增 `nai-avatar-files`、去 `[dependencies]` 的 `png`（`[build-dependencies]` 生成图标仍用）。PNG 不再准入、20 MB 上限收至 8 MiB、旧 `characters` 肖像行不迁移（预检报 `PORTRAIT_MISSING` 需重新导入）。新增照片组件 `picked_photo_file_is_bounded_absolute_jpeg_only`、存储侧 `avatar-photos/<sha>.jpg` 断言与 PNG/8 MiB+ 拒绝、桌面 `png_portrait_is_rejected_with_the_invalid_code`。读数：代码 8 文件 +371/−240；`nai-avatar-files --lib` **11/0/1**、`nai-foundation-sqlite --lib` 212/1（既有 symlink 权限边界）、桌面 `--bins` **79/0/6**（+1）、引擎库 133/2/7 与 foundation 集成 23/2/10（既有 `native_*` 环境边界）、clippy workspace 全目标 0 与桌面 0、守卫通过+自测 17/17（38 命令/490 历史路径）、依赖边界 18 包、契约 + 平台矩阵 296/296（`schema.test` 28/28、`doc-links` 22/22）、ACC 3/1/30 未改、OpenSpec 207/0、凭据扫描 3,973 文件 0 诊断、前端门控通过、改动文件 rustfmt 通过；本机缺 protoc 致 `xtask test --suite contracts`/`schema --check` 未跑、验收 Python、`p3-*` 真机与数字人端到端未跑。见 [报告](reports/2027-01-01-v61-portrait-photo-store.md) 与 [ADR 0220](adr/0220-portrait-import-photo-store.md)。

## 2027-01-01 V6.1 依赖探测对齐 BackendSpec：探测检查引擎真正启动的 worker

把「在用功能迁到新抽象」三项中的第一项落地：`crates/nai-runtime-core/src/dependency_probe.rs` 的 `python` / `torch` 两项不再读旧设置键 `/avatar/worker_python` 与裸解释器名回退，改为读首次配置写出的 `<data_root>/cache/default-avatar.json` 的 `backend`（即引擎 `BackendSpec`：`kind=isolated_worker`、`executable`、`entry`，按与 `BackendSpec::validate` 相同规则要求两者是已存在的绝对路径文件），再对 `backend.executable` 做版本与 `torch` / CUDA 探测；描述符缺失/非法时两项直接报 `Missing`（required）并把 `fix` 指向 `scripts/avatar-backend.json` 与首次配置。`adapters/storage-sqlite::workbench_store::default_config` 移除 `"worker_python": "python"`（新数据根不再写该键；不改已有 `config.json`）。新增 2 条单测（`worker_backend_follows_the_backend_spec_in_the_avatar_config`、`worker_backend_rejects_legacy_keys_and_non_files`）与默认配置不再写旧键的断言。读数：`nai-runtime-core --lib` 78→**80/0**、`nai-foundation-sqlite --lib` 212/1（既有 symlink 权限边界）、引擎库 133/2/7 不变、clippy `--workspace --all-targets -D warnings` 0 与桌面 0、守卫通过+自测 17/17（38 命令/490 历史路径）、依赖边界 18 包、契约 273/273 + 平台 23/23 = 296/296、ACC 3/1/30 未改、OpenSpec 207/0、改动文件 rustfmt 通过；本机缺 protoc 致 `xtask test --suite contracts`/`schema --check` 未跑、验收 Python 与 `p3-*` 真机未跑。同类的另两项（肖像导入收敛到 `nai-avatar-files`、试听/预览接 `PreparedSession::play`）未开始，前者需先裁定 PNG 准入与 20 MB 上限。见 [报告](reports/2027-01-01-v61-probe-backend-spec.md) 与 [ADR 0219](adr/0219-probe-follows-backend-spec.md)。

## 2026-12-31 V6.1 清理第二批：退役插件 SDK、2D 渲染演练包与 personal_policy 全组

按「无消费者组件不建」执行清理第二批：删整个 `crates/nai-plugin-sdk`（1,823 行源码 + 284 行测试 + 清单，共 2,128 行）与 `plugins/avatar-2d`（1,346 行，W06 手工三层 RGBA + RMS 口型演练包，不从照片生成素材、无生产 worker），`UnavailableReason`（5 变体 + `ALL` + `label()`）迁入 `crates/nai-contracts/src/platform_unavailable.rs`，`scripts/platform/matrix.mjs` 的 `CONNECTOR_PATH` 改指新文件，`platforms.json` 去掉只有插件文件作证的 `render-drill-backend` 能力（12→11），`platforms.schema.json`/`docs/platform-matrix.md` 同步；退役 `personal_policy` 全组（`nai-live::personal_policy`、`nai-runtime-core::personal_policy_migration`、`storage-sqlite` 迁移测试、`personal-live-policy`/`personal-policy-migration-journal` 两份 schema 与迁移 SQL、两条契约测试、TS 生成物、`test-reachability` 与 `xtask` 清单）；删 `schemas/plugin/{manifest,model,avatar,ui}` 与 `config/avatar-2d` schema、5 份 TS 生成物与 `index.ts` 导出，`validation.mjs` 去五项校验源与 `validateSemantic('model')` 分支；`xtask --suite kernel` 改 `nai-kernel+nai-contracts`、`hosts` 改 `nai-workbench-host`，`gate-coverage`/`step-overlap`/`schema.test.mjs`（Rust 嵌入清单 9→3）同步；删 `docs/avatar-2d.md` 并改述 `docs/engineering.md`/`docs/media.md` 的文字。读数：57 文件 **+79/−4,604**（净 −4,525）；workspace **20→18 包**（`check-deps` 18 包通过）、守卫通过+自测 17/17（38 命令/490 历史路径）、契约 node 273/273 + 平台 23/23 = 296/296（较上批 306 少 10 为被删 `personal_*` 契约用例）、`schema.test` 28/28、`nai-contracts --lib` 18/0、`nai-live` 3/0、`nai-runtime-core --lib` 78/0、引擎库 133/2/7、`nai-foundation-sqlite` 212/1（既有 symlink 权限边界）、桌面 `--bins` 78/0/6、`xtask --lib` 64/0、ACC 3/1/30 未改、OpenSpec 207/0、凭据扫描 3,969 文件 0 诊断、clippy 全目标与桌面均 0、改动文件 rustfmt 通过、前端门控通过；本机缺 protoc 致 `xtask test --suite contracts`/`schema --check` 未跑、验收 Python 与 `p3-*` 真机未跑；见 [清理报告](reports/2026-12-31-v61-cleanup-batch-two.md) 与 [ADR 0218](adr/0218-retire-plugin-sdk-avatar-2d-and-personal-policy.md)。

## 2026-12-31 V6.1 清理第一批：退役旧 clip 预览栈、2D character 链与无消费者依赖

按数字人方案核实「孤儿/遗弃代码」后执行第一批删除：引擎旧裁剪预览栈 `avatar/{preview,batch,frame_feed,input}.rs`（1,511 行）、`avatar/worker.rs` 的旧 `Resident`/`validate_header`/`validate_ready` 与 3 个用例（456 行，直播路径的常驻进程与 ready 校验收口在 `avatar/stream.rs`）、随 ADR 0213 退役 bin 留下的 `live/task_control.rs`（418 行）、`nai-media-core` 的 `character_{host,license,workbench}.rs` 与 `video_clock.rs`（1,301 行）、`nai-contracts/character.rs` 与 `lib.rs` 的 13 个 re-export（336 行，proto 与生成绑定里的 `Character*` 保留）；删除 10 条源码零引用依赖（桌面 `httparse`/`socket2`/`nai-avatar-2d`/`nai-plugin-sdk`/`nai-avatar-files`/`nai-media-core`/`nai-kernel`、`nai-studio` `zeroize`、`nai-llm-openai` `sha2`、`public-output-keeper` `tempfile`）并重生成两处 `Cargo.lock`；`platforms.json` 去掉 `avatar/preview.rs`，10 条退役路径入守卫 `RETIRED_PATHS`。读数：提交 `a57a5e6`（23 文件 +17/−4,107）与 `17ec736`（测试 lint 与 warmup 注释）；引擎库 154/2/10→**133/2/7**（减少的 21+3 个用例全在被删模块，2 项 `native_*` 仍为缺 `NAI_AVATAR_PYTHON` 的既有边界）、`nai-media-core` 106/0、`nai-contracts --lib` 18/0（`avatar_stream_contract` 缺 Python 失败为既有边界）、llm-openai lib 32/0 与集成 5/2/10、桌面 `--bins` 78/0/6、composer 23/0、宿主 23/0、xtask 64/0、依赖边界 20 包、守卫通过+自测 17/17、契约 283/283+平台 23/23=306/306、ACC 3/1/30 未改、OpenSpec 207/0、凭据扫描 4,009 文件 0 诊断、clippy `--workspace --all-targets -D warnings` 0 与桌面 0、改动文件 rustfmt 通过；本机缺 protoc 3.21.12 致 `xtask test --suite contracts`/`schema --check` 无法运行，验收 Python 与 `p3-*` 真机未跑；`plugins/avatar-2d` 与 `nai-plugin-sdk` 已无外部依赖方但本轮未删（列为下一批候选），见 [清理报告](reports/2026-12-31-v61-cleanup-batch-one.md) 与 [ADR 0217](adr/0217-retire-clip-preview-and-character-chain.md)。

## 2026-12-31 V6.1 TTS 投递策略 P0+P1：配置驱动句级/流式自适应与 provider 能力声明

按方案 A 落地 P0（配置与契约）+P1（释放策略），行为零变化。`nai-runtime-core::tts` 新增 `Delivery{Auto,Sentence,Streaming}`（默认 `auto`，serde snake_case）与 `DeliveryMode{Sentence,Streaming}` 及纯函数 `Delivery::resolve(streaming_supported)`：`auto` 仅在 provider 有真实增量能力时选流式，`sentence` 恒句级，`streaming` 无能力返回 `InvalidArgument` 不静默降级；`cosyvoice::Config` 增 `#[serde(default)] delivery` 与 `ProviderSpec::supports_streaming()`（`qwen::STREAMING=false`、`audiocpp::STREAMING=false`，两者均整段合成，不伪装流式），`stream_observed` 入口先校验 `delivery_mode()`；`speech/tts.rs` 拆 `sentence_release`（原 floor-hold + 重试逐字保留）与 `direct_release`/`direct`（逐块直通、按实际转发样本终局 `verify_duration`、短尾显式失败不重试、已放行不可回滚），`direct` 注入生产者便于无流式 provider 时单测；`live/control.rs` 启动前校验，`prepared_asset::identity` 拒绝 `Streaming`（预准备缓存恒句级）；桌面 `tts_settings::Draft` 增 `delivery` 字段并输出，旧存储缺省 `auto`。读数：runtime-core 15/0、llm-openai lib 32/0（+2）、引擎 `speech::tts` 3/0、引擎库 154/2/10（2 项 `native_*` 需 `NAI_AVATAR_PYTHON`，+3）、讲稿集成 7/0/7 ignored、桌面 `--bins` 78/0/6（+1）、composer 23/0、宿主 23/0、xtask 64/0、依赖边界 20 包、守卫通过+自测 17/17、契约+平台 306/306、验收 99/0/3 skip、OpenSpec 207/0、ACC 3/1/30 未改、clippy workspace 与桌面 `--bins` 0；P2 经评估不新增 `ScriptSchedule`（投递模式只改变释放规则，切句/预取/GPU 生产者形状两种模式相同，现有 `Pipeline` 已一致生效；真实流式 provider 出现前 `Streaming` 变体没有生产者），仅把 `delivery_mode` 写入 `stream_script` 的 `script.json` 顶层以与 `source_mode` 区分；P3 入口收口未做，真实流式 provider 尚未接入（流式直通仅由单测注入验证），见 [TTS 投递策略报告](reports/2026-12-31-v61-tts-delivery-mode.md) 与 [ADR 0216](adr/0216-tts-delivery-mode-and-streaming-capability.md)。

## 2026-12-31 V6.1 P3 方案 A 落地与 CR-003/004 规格裁定

按操作员裁定采用短句 TTS 塌缩方案 A：`scripts/check-p3-llm-real.mjs` 与 `scripts/check-p3-permission-real.mjs` 的 `PREFS.rules` 改为「回复必须极短，2 到 6 个汉字，不用单字、语气词或叠词，不要标点以外的符号，不要表情」，不改 `MAX_ATTEMPTS=5` 与 `minimum_samples` 判据；同步 `apps/workbench-engine/src/speech/tts.rs::MAX_ATTEMPTS` 过期测量注释（提交 `82c13fe`，零行为改动）。真机隔离根只读播种 `agnes-3.0-flash` 复验：`check-p3-llm-real` **30/30**（61,628 ms）、`check-p3-permission-real` **51/51**（47,842 ms），两场 `WORKBENCH_ERROR_TRUNCATED` 均为 **0**。CR-003（彩排期允许修订正式策略）与 CR-004（语义失败一次性消费、不归还评论）裁定保持现状、零代码改动；`ACC-V561-TTS-02` 未试听保持 `pending`。门控：引擎 clippy 0 警告、架构守卫通过、34 ACC `3/1/30` 未改，见 [方案 A 与 CR-003/004 裁定报告](reports/2026-12-31-v61-p3-plan-a-and-cr003-cr004-adjudication.md)。

## 2026-12-31 V6.1 订阅桥 socket 测试串口隔离（消除并行端口串扰假失败）

承接 [CR-006 归因报告](reports/2026-12-31-v61-p3-cr006-bridge-reopen-attribution.md) §3 记录的既有并行偶发失败。诊断快照（`lines=1, connects=2`）证明 `subscription_reconnect_revokes_stale_candidates` 的 `accept()` 被并行测试的 `PORT_WINDOW=11` 端口扫描与永不退出的 impostor 线程截获；新增 `#[cfg(test)] SOCKET_TEST_LOCK` 串口化 9 个 loopback 桥测试、有界化并 join impostor 线程，生产重连逻辑零改动。修复后默认并行复跑 **12/12 全绿**（每次 112/0），clippy 0 警告；CI `fa0b7bf` / `52893463754` **Success**（33m 17s，`d020e1d` Windows 单点失败未复现），本轮提交 `c5fe31e` / `52914382063` **Success**（22m 51s）；本机 xtask 仅因未改动符号链接测试缺 `SeCreateSymbolicLinkPrivilege`（Os 1314）中止，已在报告如实标注。见 [测试隔离报告](reports/2026-12-31-v61-bridge-socket-test-isolation.md)。

## 2026-12-31 V6.1 P3 CR-006「stop 后桥重开」代码级归因与命令来源日志

承接 [P3 剩余评审项报告](reports/2026-12-31-v61-p3-trial-review-closure.md) §1 的 CR-006。代码级溯源确认：`start: base_port=8796` 只在 `danmaku_bridge::Bridge::scan_subscription` 写出，生产入口仅 `Bridge::start_with`（8796 订阅模式），调用点仅 `inbox_runtime::live_inbox_action` Start 家族与 `commands/runtime.rs::trial_control("bridge_start")`；重连循环只写 `connected`/`disconnected`，`Stop → inbox.close() → bridge=None → Drop` 置停原子量，宿主内无看门狗或自动重开路径。因此 2026-12-28 run3 的二次 `start:` 必来自显式外部启动命令（`listening=true, voice_mode=false` 与非语音 `start` 一致；一键纯语音回退走 `StartVoice` 会得 `voice_mode=true`），但旧 `activity.ndjson` 只记录了 `status`，不宣称能定位具体发起人。本轮公开 `log_line` 并在两处启动与 `Stop` 前写入 `command: live_inbox <Action>` / `command: live_inbox Stop` / `command: trial_control bridge_start` 归因行，`LiveInboxAction` 派生 `Debug`；新增 `danmaku_bridge::stop_does_not_reopen_subscription_bridge` 回归测试（端口文件改写为仍可接受连接的新端口后 `drop(bridge)`，断言不重连、日志各只 1 条），并以禁用 `Drop` 停止信号完成注入反证（red→green）。门控：`nai-studio --lib -- --test-threads=1` **112/0**、桌面 `--bin nai-workbench` **77/0/6**、两包 clippy `-D warnings` 0 警告、rustfmt 通过；真机 `check-p3-bridge-real.mjs` **177/177**（首行 `command: live_inbox StartVoice`）、`check-p3-llm-real.mjs` **30/30**（56,891 ms；`StartVoice → start: → connected → Stop → disconnected`，无二次 `start:`）、`check-p3-trial-real.mjs` **128/128**（`command: trial_control bridge_start` ×2 归因）、`check-p3-permission-real.mjs` **51/51**。如实记录既有并行测试 `subscription_reconnect_revokes_stale_candidates` 偶发 5 s deadline（跳过新测试时同样复现，串行全过，未改该测试）。未改桥启停行为、命令面、权限表、契约、前端与 34 ACC（3/1/30）；CI：代码提交 `c60b508` 的 run `52889334004` 双平台 `Success`，前序 `d980f54` 的 run `52877528156` 双平台 `Success`（已回填前序报告），仅补充读数的 docs-only 提交 `d020e1d` 的 run `52890890179` Windows「Workbench engineering scope」在 `tests/acceptance/*.test.cjs` 76/77 失败（本地 77/77、该套件不读文档，完整日志需管理员权限未取，按 runner 抖动记录），见 [CR-006 归因报告](reports/2026-12-31-v61-p3-cr006-bridge-reopen-attribution.md)。

## 2026-12-31 V6.1 P3 短句 TTS 塌缩定量定位与只读诊断脚本

承接 [导演锁修复报告](reports/2026-12-31-v61-p3-reply-aborted-director-lock.md) §4 的残余项「短句 TTS 5 次塌缩本身未定位」。本轮直接对本机 audiocpp CosyVoice3 的 `/v1/audio/speech` 做只读定量探测，推翻「随机塌缩」旧假设：当前 provider 对同一文本**完全确定性**输出（24 条文本 × 3 次，24/24 逐次同形）；部分极短文本（`好`、`不` 为 960 样本/peak 3，`哈哈` 为 1920 样本/peak 5）确定性产出近静音 PCM，`audiocpp.rs::trim_silence` 因全静音保留原长，`runtime-core/tts.rs::verify_duration` 按 `minimum_samples` 判 `WORKBENCH_ERROR_TRUNCATED`，故 `engine/speech/tts.rs::verified` 的同文本 5 次重试必然全败（实测 `--text "好" --attempts 5` 为 5/5 `960@3`）。新增只读诊断脚本 `scripts/diagnose-tts-collapse.mjs`（13 条 × 3 次、`--text`/`--attempts`/`--endpoint`/`--out`），给出两版方案并推荐 A（保持 `MAX_ATTEMPTS=5` 与时长下界、由操作员在策略 `rules` 约束最小输出字数，异常时用脚本一键定位），备选 B（确定性塌缩早停，需授权，本轮未改生产代码）。未改操作员配置、命令面、权限表、契约、前端与 34 ACC（3/1/30）；真机 event=1 原文未留痕，不宣称具体文本，详见 [短句塌缩定位报告](reports/2026-12-31-v61-p3-short-tts-collapse-root-cause.md)。

## 2026-12-31 V6.1 P3 回复合成失败后导演未知位置锁死根因修复（`PlaybackState::Aborted`）

承接 [默认预算报告](reports/2026-12-31-v61-p3-llm-budget-default.md) §3/§5 的未定位项：`reverify4` 首条回复 TTS 5 次塌缩失败后两条 `chat=reply` 30 s `review_expired`。本轮从原始日志定位根因：`settle_director` 把「未产出音频就终止」的回复许可判为 `PlaybackState::Unknown` → `LiveDirector::settle` 置全局 `unknown_position=true` → 后续 `director_request` 全部 `MainProtected` 被映射为 `BUSY` → `dispatch_review` 静默忽略 `BUSY`，候选挂到事件过期。修复：`nai-studio::live_director` 新增 `PlaybackState::Aborted`（无音频终止仅释放许可，不置 `unknown_position`、不改 `last_played_sample`）；`inbox_runtime::settled_playback_state` 仅对 `Reply`/`AutoSocial` 且 `samples.is_none()` 判 `Aborted`，`Narration` 与「有音频但无播放进度」仍严格 `Unknown`；`commit_program_receipt`/`commit_story_receipt` 把 `Aborted` 与 `Partial/Unknown` 同组。新增 `aborted_receipt_releases_permit_without_unknown_position`、`aborted_reply_without_audio_does_not_block_the_next_review_request` 两条单测并完成注入反证（禁用 `Aborted` 分支 → `left: Unknown / right: Aborted`；`Aborted` 置 `unknown_position` → `!d.unknown_position()` 失败）。门控：`nai-studio` 库单测 **111/0**、桌面 `--bin nai-workbench` **77/0/6**、引擎库 **150/0/10**、两包 clippy `-D warnings` 0 警告、验收 **98/98/0**、契约+平台 **306/306**、架构守卫通过、OpenSpec **207/0**、34 ACC `3/1/30` 未改。真机（重编 exe 06:34，隔离根只读播种旧根模型）：`v61-p3-llm-real-aborted-fix1` **30/30**（62,133 ms；`event=1` TTS 仍 `WORKBENCH_ERROR_TRUNCATED samples=None`，但 `settle state=Aborted settled=Aborted`，`event=2` 4,420 ms 后 `audition=1 COMPLETED samples=39748`——反向验证修复）、`fix2` **30/30**（51,260 ms；`event=1` 完播 46,967 样本、`event=3` human 拒绝话术播放）；短句 TTS 塌缩本身仍未修复（CosyVoice 非确定），`Narration` 零样本失败保持既有 `Unknown` 语义；CI run `52854511351`（head `6423203`）双平台 `Success`（Ubuntu 22:37:23Z→22:45:19Z、Windows 22:37:22Z→23:09:32Z，各 24 步无失败步骤，约 32m 14s），见 [导演锁修复报告](reports/2026-12-31-v61-p3-reply-aborted-director-lock.md)。

## 2026-12-31 V6.1 P3 实时回答输出预算上限与 `live-session` 契约对齐（`reply_llm` 1024→4096）

承接 [实时回答默认预算报告](reports/2026-12-31-v61-p3-llm-budget-default.md) §5 的残余不一致：`schemas/config/live-session.schema.json` 与桌面目录校验、`tests/acceptance/live-session-contract.test.cjs` 已随 2026-12-30 批准的故事 4096 预算放开（提交 `12e8dca`），但引擎 `apps/workbench-engine/src/speech/reply_llm.rs::Config::validate` 仍只接受 `256..=1024`；操作员为故事段落把共用目录条目设为 2048/4096 时，实时会话 profile 在 `live::control` 载入校验处以 `LLM_CONFIG_INVALID` 整体拒绝。本轮新增 `DEFAULT_OUTPUT_TOKENS=512 / MIN=256 / MAX=4096` 常量并让 `default_output_tokens()` 与 `validate()` 共用，上限改为 `4096`；默认 512、`max_answer_chars 8..=128`、`deadline_ms`、截断仍映射 `LLM_ANSWER_TRUNCATED` 均不变；同步 `docs/provider-live.md` 口径（说明 11-18 的 1024 上限已被 12-30 批准的契约上限覆盖）。新增 `output_budget_accepts_live_session_contract_ceiling`（`256/1024/2048/4096` 接受、`0/255/4097` 拒绝）并改既有 `1025` 期望为接受；注入反证：`MAX_OUTPUT_TOKENS` 改回 1024 时新单测以 `budget 2048 … left Err("LLM_CONFIG_INVALID") / right Ok(())` 失败，恢复 4096 后 `speech::reply_llm` 6/6。门控：引擎库单测 **150/0/10**（带 `NAI_AVATAR_PYTHON=.nai-python`）、引擎 clippy `-D warnings` 0 警告、验收 **98/98/0**、契约+平台 **306/306**、架构守卫通过（38 命令 / 历史面 490 路径）、OpenSpec **207/0**、34 ACC `3/1/30` 未改；未改操作员配置/旧根 `nai.db`/命令面/权限表/proto/前端/34 ACC，未重跑桌面单测与真机；CI run `52849060217`（head `98bca6d`）双平台 `Success`（Ubuntu 22:02:59Z→22:14:04Z、Windows 22:02:59Z→22:25:06Z，各 24 步无失败步骤，总时长约 22m 11s），见 [预算上限契约报告](reports/2026-12-31-v61-p3-live-output-budget-contract.md)。

## 2026-12-31 V6.1 P3 实时回答输出预算默认值修复（`live_value` 256→512）与 `check-p3-llm-real.mjs` 两场 30/30

按上一轮下一步 A 核对输出预算传递链，发现真实缺陷：`apps/workbench-desktop/src/bin/faq/semantic.rs::live_value` 把未配置的 `max_output_tokens` 映射为 256，使引擎 `reply_llm::Config` 的 512 默认永不可达，与 `schemas/config/live-session.schema.json` 的 `default:512` 及 2026-11-18 授权口径（实时默认 512、范围 256–1024）冲突；修复前 `v61-p3-llm-real-reverify{,2,3}` 会话 profile `.tmp*` 读数为 `max_output_tokens=256`，修复后为 512（[本轮报告](reports/2026-12-31-v61-p3-llm-budget-default.md)）。改为常量 `LIVE_DEFAULT_OUTPUT_TOKENS: u32 = 512` 供 `live_value`/`validate` 共用，新增 `live_value_uses_documented_default_output_budget` 单测并完成注入反证（常量改回 256 时以 `left: Some(256) / right: Some(512)` 失败）；`docs/provider-live.md` 补实时回答默认口径；未改操作员 `workbench.text_models`/`config.json`/旧根 `nai.db`（仅只读播种）、命令面/权限表/proto/前端/34 ACC。真机（重编 exe 2026-12-31 04:21）：`v61-p3-llm-real-reverify4` 27/30（模型截断消失，首条 4 字回答经 TTS 5 次尝试仍低于下限 → `WORKBENCH_ERROR_TRUNCATED`，后两条 30 s `review_expired`；同文本直连 `POST /v1/audio/speech` 5 次均 67200 样本、按 `trim_silence` 口径裁剪 52,918 ≥ 4 字下限 5,760，判为本地 CosyVoice 短句非确定，review 未起播原因未定位）、`reverify5` **`[p3-llm] ok checks=30 failed=0`**（61,680 ms；`audition=1 COMPLETED samples=59059 played=59059`、`permit=1 settle … completed=true`）、`reverify6` **`[p3-llm] ok checks=30 failed=0`**（67,656 ms；`audition=4 / permit=1 / event=11` 不撞号）；两场首条候选仍偶发 `LLM_ANSWER_TRUNCATED`，由脚本候选重试（≤3–4 条）收敛，512 非根治。门控：桌面单测 **76/0/6**（新增 1 条）、桌面 clippy `-D warnings` 0 警告、验收 **98/98/0**、契约+平台 **306/306**、架构守卫通过（38 命令 / 历史面 490 路径）、OpenSpec **207/0**、凭据扫描 **4,036 文件 0 诊断**、34 ACC 保持 `3 passed / 1 blocked / 30 pending`。残余不一致（既有未改）：目录/schema 允许至 4096 而 `reply_llm` 仅接受 `256..=1024`；CR-003/004/006 与 `ACC-V561-TTS-02` 结论不变。CI run `52834374820`（head `d855876`）`Cancelled`（46m 43s）：`ubuntu-24.04` 完成（仅 Node 20 弃用提示、无失败注解），`windows-latest` 触发 `The job has exceeded the maximum execution time of 45m0s` 被取消（`The operation was canceled.`），未见编译/测试失败注解，按约定不宣称双平台通过；回填提交 `7d42b0b`（相对 `d855876` 仅文档差异）的 CI run `52842450622` 双平台 `Success`（`2 jobs completed`，30m 50s，仅 Node 20 弃用提示）。

## 2026-12-31 V6.1 P3 真实模型与权限真机脚本复验（`waitForTarget` 漂移修复与 `begin_program_live` 错误优先级回归）

按上一轮真机复验的下一步重跑 `check-p3-llm-real.mjs` 与 `check-p3-permission-real.mjs`（[本轮报告](reports/2026-12-31-v61-p3-llm-perm-reverify.md)），发现并修复两类真实缺陷：① 两脚本仍以旧两参数调用 `waitForTarget(debugPort, 40000)`（harness 已改为 `(port, accept, timeoutMs)`），导致约 0.7 s 以空 `DevTools target not available` 必挂——修复两处调用、给 `waitForTarget` 增加参数校验、新增架构守卫 `harnessCallErrors`（扫 `scripts/*.mjs`，排除 `scripts/lib/`）及合成正反例验收测试；② 12-30 把 `narration_available` 整体前置后，`LIVE_VOICE_ACTIVE` 遮蔽讲述库状态错误——拆出 `narration_entry_available`（不做槽占用检查）供 `begin_program_live` 使用，`narration_available` 保持原语义（`narration_slot_check(live, true)`），新增回归单测 `program_start_entry_guard_does_not_mask_library_state_with_voice_active` 并完成 red→green 注入反证。真机：`[p3-perm] ok checks=51 failed=0`（50,831 ms；`permit=1 settle` 与 `audition=` 行正常）、`[p3-trial] ok checks=128 failed=0` 回归（55,257 ms，`auditionLines=26 / auditionCompletions=5`）；`check-p3-llm-real.mjs` 修复后可完整执行 30 项，三次场次 27/30、29/30、27/30，失败项均为上游模型 `agnes-2.5-flash` 非确定（`LLM_ANSWER_TRUNCATED` 截断不播；一次 `LLM_REQUEST_FAILED→model_fallback` 兜底固定话术不泄露），未取得 30/30 不宣称通过，未改模型配置与脚本判据。本地门控：桌面单测 **75/0/6**、验收 **98/98/0**、契约+平台 **306/306**、架构守卫通过、OpenSpec **207/0**、凭据扫描 **4,035 文件 0 诊断**、桌面 clippy `-D warnings` 0 警告；未改命令面/权限表/proto/前端/34 ACC。CI run `52825104462`（head `48960a7`）双平台 `Success`（`2 jobs completed`，35m 9s，仅 Node 20 弃用提示），前序回填提交 `b64540b` 的 run `52820724062` 亦双平台 `Success`（34m 27s）。

## 2026-12-31 V6.1 P3 私有彩排真机复验（宿主修复与 `audition=` 诊断同场取证）

按 [CR-005 闭环报告](reports/2026-12-31-v61-p3-audition-trace-closure.md) §5 的下一步重编桌面 exe（2026-12-31 02:38，`exeSha256=4363a268…`）并重跑 `scripts/check-p3-trial-real.mjs` 两次，连续 **`[p3-trial] ok checks=128 failed=0`**（70,190 ms / 57,961 ms；[本轮报告](reports/2026-12-31-v61-p3-trial-real-reverify.md)）：真机逐项确认 `EnableSmart`/`EnableAutoSpeak` → `TRIAL_ACTIVE`、`live_begin_library` 守卫前置 → `TRIAL_ACTIVE`、`status` 不被 trial 锁卡住、第二次进入首帧 `IDLE`（旧 epoch `TRIAL_CLOSED`）；5 次真实试听完播 `samples==played`（合计 305,902 样本 ≈ 12.75 s @24 kHz）、2 次 `SOFTWARE_STOPPED` 取消（`terminalMs=72/65`）；`exe.stderr.log` 26 行全为匿名 `voice-check … audition=<seq> …`，0 非 trace 行/0 panic，与既有 `event=`/`permit=` 判据互不干扰。脚本仅补 `auditionLines`/`auditionCompletions` 两项只读诊断导出（26/5，不参与 `ok`），未改生产代码、命令面/权限/proto/前端与 34 ACC；验收 97/97/0、契约+平台 306/306、架构守卫通过、`doc-links` 22/22、凭据扫描 4,034 文件 0 诊断。合成聊天载荷、隔离根无文本模型，非真实平台评论/混合场/数字人；CR-003/004/006 与 `ACC-V561-TTS-02` 等操作员项结论不变；CI run `52815920641`（head `7496451`）双平台 `Success`（`2 jobs completed`，25m 16s，仅 Node 20 弃用提示），前序回填提交 `6275b9c` 的 run `52814399872` 复查亦双平台 `Success`（28m 49s）。

## 2026-12-31 V6.1 P3 CR-005 试听路径 `voice-check` 诊断闭环

按 [P3 剩余评审项复核](reports/2026-12-31-v61-p3-trial-review-closure.md) §1/§5 的 CR-005 技术债建议，为试听链补齐与在线收件链同通道的诊断输出（[本轮报告](reports/2026-12-31-v61-p3-audition-trace-closure.md)）：① 引擎 `apps/workbench-engine/src/live/audition_control.rs` 在 `emit_timed` 成功发出 protobuf `Event` 后，仅 debug 构建 + `NAI_TRACE_VOICE=1` 时经 `trace_timed` 写 `voice-check <ms> audition=<sequence> <code> kind=<n> busy=<bool> samples=<Option> played=<Option>`，不含文本/观众数据/凭据；② 宿主 `crates/nai-workbench-host/src/audition_supervisor.rs::supervise` 维持 `env_clear()` + `SystemRoot`/`WINDIR`，仅在同条件下单独注入 `NAI_TRACE_VOICE=1` 并改为 `stderr(Stdio::piped())`，由独立读线程按严格形状（≤512 字节、安全字符集）只转发 `voice-check <ms> audition=<id> …` 行到宿主 stderr，生产无 trace 时仍为 `Stdio::null()`；新增 4 条单测与 2 条注入反证（断开 `trace_timed` 接线 / 放宽过滤均 red，恢复后 green）。验证：引擎 `--lib` **149 passed / 0 failed / 10 ignored**、宿主 `--lib` **23/0**、桌面 `--bin nai-workbench` **74/0/6 ignored**、`nai-studio --lib` **110/0**（首次并发全量 1 项偶发失败，复跑全绿）、验收 **97/97/0**、契约+平台 **306/306**、架构守卫通过、OpenSpec **207/0**、凭据扫描 **4,033 文件 0 诊断**、34 ACC 保持 `3 passed / 1 blocked / 30 pending`；本机 `schema --check` 需显式 `PROTOC=3.21.12` 且止于已知 `CosyVoice DTO rustfmt failed` 格式化环境差异（目录 35 capabilities/327 messages 无漂移，以 CI 为准）；release `cargo check` 两包 0 警告、本机 `foundation` 集成测试 **25/0/10**。CI run `52799502905`（head `af240ce`）在 `ubuntu-24.04` 的 `apps/workbench-engine/tests/foundation.rs` 失败 2 项 6 s/8 s IPC 等待超时（`killed_dispatch_owner_recovers_unknown_and_never_resends`、`oversized_truncated_and_malformed_frames_are_typed_refusals`），其余 12 项通过；本轮 diff 未触及 foundation 链，本机同套件 25/0/10，判为 CI 负载超时待重跑。CI run `52803311819`（head `29a425e`）双平台 clippy `-D warnings` 暴露真实缺陷：`emit_timed_to` 8 参数触发 `too_many_arguments`（8/7）；重构为 `emit_timed` 构造 `Event` + 三参数 `emit_event_to(out, event, diagnostics)` 后，本地复现的 CI clippy 命令 0 警告通过、引擎单测 149/0/10；最终代码提交 `6582682` 的 CI run `52808660571` 双平台 `completed/success`（2 jobs completed，总时长 30m 35s，仅 Node 20 弃用提示）；前序 run `52795812901`（head `2e9f15a`）双平台 success。未改命令面/权限表/proto/前端/34 ACC，**未重跑真机脚本**，新 `audition=` 行待下一轮真机取证；CR-003/004/006 结论不变。

## 2026-12-31 V6.1 P3 剩余评审项复核（错误码拆分与跨 epoch 控制器清理）

逐项代码复核 [P3 彩排报告](reports/2026-12-28-v61-p3-trial-real.md) §4、[P3 模型报告](reports/2026-12-28-v61-p3-llm-real.md) §4 与 [P3 权限报告](reports/2026-12-28-v61-p3-permission-real.md) §4 的剩余评审项（[本轮报告](reports/2026-12-31-v61-p3-trial-review-closure.md)）：① `live_inbox_action` 的 `EnableSmart`/`EnableAutoSpeak` 先判 `trial.opened → TRIAL_ACTIVE` 再判桥条件 → `BRIDGE_DISABLED`，不再把彩排占用折叠成 `BRIDGE_DISABLED`；② `Trial::enter` 成功路径 `self.audio = None`，消除第二次进入首帧残留上一控制器终态及跨 epoch `voice_memory` 污染（入口 `busy → BUSY` 互斥保留）；新增 `enable_smart_reports_trial_active_inside_trial`、`enter_clears_the_previous_controller` 两条回归单测与注入反证；`scripts/check-p3-trial-real.mjs` 同步两处期望（`TRIAL_ACTIVE`、`IDLE`），**未重跑真机**。其余结论：trial 内偏好/礼物修订与 `bridge_preview` 一次消费建议保持、试听 `voice-check` 列为技术债、`stop` 后桥重开未复现、`human_fallback` 为 `speak_refusal` 有意设计。验证：桌面单测 **74 passed / 0 failed / 6 ignored**、`nai-studio --lib` **110/0**、验收 **97/97/0**、契约+平台 **306/306**、架构守卫通过、OpenSpec **207/0**、凭据扫描 **4,031 文件 0 诊断**、schema 无漂移、34 ACC 保持 `3 passed / 1 blocked / 30 pending`。未改命令面/权限表/proto/前端/34 ACC。CI run `52791615860`（head `db670dbe1cada427bb3fa5446cd2cdbd9fd4102d`）双平台 `completed/success`，两个 job 各 24 步 `BAD []`（Ubuntu `16:27:20Z→16:35:28Z`、Windows `16:27:21Z→16:48:50Z`）。

## 2026-12-30 V6.1 P3 评审项处理（主线启动守卫前置、`settle` 跟踪命名空间、`live_inbox_action` trial 锁按动作收窄，`mark_unknown` 保持现状）

处理 [P3 权限真机报告](reports/2026-12-28-v61-p3-permission-real.md) §4 的三项差异（[本轮报告](reports/2026-12-30-v61-p3-review-guard-and-trace.md)）：① `begin_program_live` 首行加 `narration_available(live)?`，与故事段 `PlayParagraph` 同序，避免被拒启动（`TRIAL_ACTIVE` 等）先经 `next_program_candidate → refresh/next_candidate` 对讲述库落库，错误优先级变为 `TRIAL_ACTIVE`→`LIVE_VOICE_ACTIVE`→`CONFIG_REQUIRED`→`BUSY`→候选解析错误；② `trace_voice(scope, id, stage)` 输出 `voice-check <ms> <scope>=<id> <stage>`，事件域 4 处仍 `event=`（格式逐字节不变），`settle_director` 改 `permit=`，`scripts/check-p3-llm-real.mjs` 删除仅在撞号时生效的 `settle` 兜底；③ 撤权后 `mark_unknown` 按建议维持保守语义（不写撤权内容历史、撤权即停、`clear-unknown` + 重新授权两步恢复），用户已确认保持现状；④ 按建议把 `live_inbox_action` 的 trial 锁从入口无条件 `try_lock` 改为按动作取用：仅 `Start*`/`ConfigureAddress`/`Preview*`/`Confirm`/`Enable*` 在进入 `live_inbox` 锁前取锁并持有（锁序与互斥语义不变），`Status`/`Tick`/`Stop`/`Disable*` 不再因排练状态转移瞬时占用而得 `BUSY`，需要排练状态的 6 个分支经 `trial.as_deref().ok_or("STATE_FAILED")?` 取引用，判据与错误码不变。验证：桌面 `--bin nai-workbench` **73 passed / 0 failed / 6 ignored**（新增 `status_ignores_a_held_trial_lock_while_listening_changes_wait`；注入反证两处：移除守卫时 `begin_audio_validates_text_and_excludes_busy_sessions` 以 `NARRATIVE_REFERENCE_UNAVAILABLE` vs `TRIAL_ACTIVE` 失败、恢复入口无条件锁时新单测在 `Status` 得 `Err("BUSY")`，恢复后通过）；`node --check scripts/check-p3-llm-real.mjs` 通过；验收套件 **97/97/0**（带解释器环境）、契约+平台 **306/306**、架构守卫通过、34 ACC 保持 `3 passed / 1 blocked / 30 pending`。未重跑真机脚本，未改命令面/权限表/proto/前端/34 ACC。前一轮 CI run `52742549480`（head `0ee08be`）双平台 `completed/success`，两个 job 各 24 步 `BAD []`（Ubuntu `11:41:27Z→11:51:14Z`、Windows `11:41:26Z→12:15:01Z`）；本轮 CI run `52764832652`（head `3817f59`）双平台 `completed/success`，两个 job 各 24 步 `BAD []`（Ubuntu `13:58:13Z→14:09:39Z`、Windows `13:58:13Z→14:34:03Z`）。

## 2026-12-30 稳定标识符变更 OpenSpec 收口（`refactor-studio-stable-identifiers` 按 ADR 0212 归档）

将活动 change `refactor-studio-stable-identifiers` 的提案/设计/规格/任务同步到 ADR 0212 最终状态并归档至 `openspec/changes/archive/2026-12-30-refactor-studio-stable-identifiers/`：任务 2.2「重命名领域模块与 `V561*` 类型」勾选（`workbench_store`/`DataRoot` 等类型、media/runtime/audio/host 模块、引擎 6 域目录与 13 个显式 `[[bin]]`），规格拆分为 5 项需求（稳定契约命名空间、稳定命令面、无版本代码面、稳定操作员数据根 `%LOCALAPPDATA%\nai-workbench`、历史面只读并保留 34 ACC `ACC-V561-*` 编号），主规格落地 `openspec/specs/workbench-stable-identifiers/spec.md`（手写 Purpose，归档自动生成的 TBD 已替换）；归档设计文档相对链接修正为 4 跳。验证：`openspec validate --all --strict --no-interactive` **207 passed / 0 failed**、`doc-links` **22/22**、契约+平台 **306/306**、`check-acceptance-registry` **34 ACC / 3 passed / 1 blocked / 30 pending**、`check-workbench-architecture.mjs` 通过（历史面 490 路径）。34 ACC 判据与状态未改。CI run `52731733966`（head `604da67`）双平台 `completed/success`，两个 job 各 24 步 `BAD []`（Ubuntu `10:33:22Z→10:42:29Z`、Windows `10:33:23Z→11:07:11Z`）；台账记录提交 `24b5dcb` 的 CI run `52737344597`（head `24b5dcba…`）双平台 `completed/success`，两个 job 各 24 步 `BAD []`（Ubuntu `11:08:31Z→11:16:42Z`、Windows `11:08:35Z→11:36:43Z`）。

## 2026-12-30 工作台去版本化收口（ADR 0212：代码面零 v561、引擎域目录、数据根 `nai-workbench`）

按用户「全部按照推荐方案进行重构优化」完成 [ADR 0212](adr/0212-deversioning-code-identity-and-module-layout.md) 与 [方案](architecture/studio-deversioning-and-modularity-plan.md) 的收口，取代 ADR 0211 方案 A 的 669 项白名单冻结：历史面（`docs/`、`openspec/`、`tests/legacy/`）只读保留版本身份，代码面零 `v561` 正向守卫（`HISTORICAL_V561_PREFIXES`、`REQUIRED_ANCHORS` 6 锚点、`V561_CONTENT_EXCEPTIONS`、`BASELINE_ACC_PREFIX='ACC-V561-'`、`CODE_EXTENSIONS`，历史面 490 路径）。库层 `adapters/storage-sqlite::workbench_store` 与 7 个 `V561*` 类型、media-core 6 模块、runtime-core 2 模块、`audio-cpal::device_clock`、keeper `stream_audio_output`、host `live_supervisor`/`audition_supervisor` 与 10 个集成测试去版本；引擎按 `audio/avatar/obs/display/speech/live` 6 域目录重组（`lib.rs` 仅 6 个 `pub mod`），13 个二进制显式 `[[bin]]` 去前缀（`nai-live-control.exe` 等，`ENGINE_CONTROL_EXE` 单点常量）；数据根改为 `%LOCALAPPDATA%\nai-workbench`（`DATA_ROOT_DIRNAME`，不迁移旧根）；21 个脚本去版本名（`check-acceptance-registry.mjs`、`check-p2-soak.mjs` 等）、`tests/v561`→`tests/acceptance`、schema/夹具/示例去版本；删除 5 个零消费者探针/脚本（`native/v561-shared-reader/main.cpp`、`scripts/v561_compile_probe.py`、3 个探针 bin）；不保留别名/兼容层。离线读数：架构守卫通过（历史面 490 路径）、验收套件 **97/97**、契约套件 **283/0**、xtask 单测 **63/0**、OpenSpec **207/0**、凭据扫描 **4,029 文件 0 诊断**、`schema --check` 35 capabilities/327 messages 无漂移、`workbench-frontend` 通过（`workbench-D3oEw4jc.js` 471.72 kB / `workbench-k38ix7Xh.css` 29.15 kB）、storage `migration` 21/0 与 `workbench_store` 15/0、逐包 `cargo check --all-targets` 与桌面通过。34 ACC 保持 `3 passed / 1 blocked / 30 pending`，未改判据与状态。CI：首次 run `52708458952`（head `ae869d1`）暴露引擎域 `mod.rs` 新增 `#[cfg(windows)]` 分支未登记平台矩阵（契约+平台 301 项中 2 项失败），`341cea3` 在 `approved-local-playback` 补登记 4 个 `mod.rs` 后本地契约+平台 **306/306**；最终 run `52709097676`（head `341cea3`）双平台 `completed/success`（Ubuntu `08:09:32Z→08:18:24Z`、Windows `08:09:32Z→08:45:20Z`）。

## 2026-12-30 ACC-V561-TTS-02 长句/数字/型号/英文缩写真机取证 run1（机器侧 5/5，听感待复核）

新增只读取证脚本 `scripts/check-v561-tts02-longtext-real.mjs` 并直连本机 audiocpp CosyVoice3（`http://127.0.0.1:8080/v1`，`/health` ok/cuda/models=1），对 5 条文本（长句、数字、型号、英文缩写、综合长句）执行 `POST /v1/audio/speech`（`model=cosyvoice3`、`voice=""`、`language=chinese`、`response_format=wav`），实测全部返回 PCM16 mono 24000Hz WAV，样本数 170880–346560（音频 7.12–14.44 s，`samples >= minimum_samples` 不截断且 ≤ `max_samples=480000`），合成墙钟 757–2291 ms；实际文本、字节、样本、时长、SHA-256 与耗时落盘 `target-windows/tmp/acc-tts02-run1/metrics.json`（5 个 WAV 同目录，本机证据不入库）。详见 [run1 记录](reports/2026-12-30-v61-tts02-run1-attempt.md)。`ACC-V561-TTS-02` 保持 `pending`（判据「不明显错读」待操作员试听 5 段录音复核），未改 registry/生产代码/契约；TTS-03/04 保持 `pending`。

## 2026-12-30 ACC-V561-TTS-01 同场点验 run14 通过（真实评论完播 + 中途停止）与 TTS 变更归档

真实直播间 `967883413540` 同场点验 run14（[run14 记录](reports/2026-12-30-v61-tts01-run14-passed.md)）**1 passed; 0 failed; finished in 120.58s**：`phase:1` 于 `06:07:46.290Z` 收到「请做一次纯语音完播测试？」（`event_id:69`）→ 精确 FAQ `revision:1`（`audiocpp`，`tts.json` 指向 `http://127.0.0.1:8080/v1`，`model=cosyvoice3`、`voice=""`）→ 设备回执 `COMPLETED played=121467 samples=121467`（≈5.06 s @24 kHz）；`phase:2` 于 `06:08:33.876Z` 收到「请做一次纯语音中途停止测试？」（`event_id:131`）→ 精确 FAQ `revision:1` → 设备产生 210 样本后 `SOFTWARE_STOPPED stop_ms=86`。`tests/v561/registry.yaml` 将 `ACC-V561-TTS-01` 由 `pending` 登记为 `passed`（`3 passed / 1 blocked / 30 pending`，未改其余 33 项）；同步提交 run10–run14 的验收夹具修正（问句优先准入、`key` 归一化匹配、过期候选跳过、Preview 遇 `BUSY`/`STALE` 有界重试、设备终态后 `settle_voice` 结算场控许可，窗口与判据未放宽）。`v561-tts-audiocpp-backend` 任务 6/7 闭合，归档至 `openspec/changes/archive/2026-12-30-v561-tts-audiocpp-backend/`，主规格落地 `openspec/specs/tts-audiocpp-backend/spec.md`；其余 TTS-02..04、31 项 ACC 与 4 个活动实施包保持待验证。

## 2026-12-30 ACC-V561-TTS-01 同场点验 run11（窗口内无操作员评论）

按既定优先级、在房间活跃（10 s 5 条 `Chat`）时开启 run11（[run11 记录](reports/2026-12-30-v61-tts01-run11-attempt.md)）。执行器真实启动并等待 600.17 s，`waiting_timeout` 诊断 `dropped_chat=18`、`grouped_chat=0`、`filtered=0`、`repeated_chat=3`、`recent_chats` 8 条普通聊天；只读监听 `run11-chat-observer.log` 147 行全程有真实聊天但无任何测试句。判为操作员未在窗口内发送，非采集/桥/准入/匹配缺陷；`ACC-V561-TTS-01` 保持 `pending`，未改任何 change/task/34 ACC。含本轮加固（`smart_admission` 问句优先 + `key` 归一化匹配 + 超时诊断）的提交 `571f65e` Ubuntu CI success、Windows 运行中。

## 2026-12-30 ACC-V561-TTS-01 同场点验 run10（第一阶段全绿，第二阶段未观测到评论）与验收测试加固

按既定优先级重开 TTS-01 同场验收窗口（[run10 记录](reports/2026-12-30-v61-tts01-run10-attempt.md)）。`phase:1` 全链通过：只读监听 `04:06:09.856Z` 抓到真实房间评论、桥 `event_id:952` 进入精确 FAQ（`revision:1`）、设备回执 `{"code":"COMPLETED","played":121467,"samples":121467}`（`played==samples`）；`phase:2` 从 `04:06:09Z` 起 600 s 内未出现「请做一次纯语音中途停止测试」（该句仅在 `04:05:26Z` 出现过一次，早于第一阶段完成 43 s），超时诊断 `waiting_timeout` 输出 `dropped_chat=510`、`filtered=0`、`grouped=0`、`repeated=4`、`recent_chats` 8 条普通聊天，证明约定句未被发送而非被队列丢弃；宿主在 `04:12Z` 后挂起使墙钟拉到 `5202.38s`，恢复后 `Instant` 越过截止线，仍按预期 `same_room_acceptance.rs:109` 断言失败；`ACC-V561-TTS-01` 保持 `pending`，未改任何 change/task/34 ACC。同步加固验收测试（`same_room_acceptance.rs`）：启动后显式 `smart_admission(Some(&[]))` 对齐生产问句优先准入；期望句带「？」并以 `confirmed_faq::key` 归一化匹配（带/不带问号均可命中，带问号获问句优先）；截止时先输出 `waiting_timeout` 诊断再 panic，600 s 窗口与判据不放宽。

## 2026-12-30 ACC-V561-TTS-01 同场点验 run08（第三次 600 s 空窗）与就绪门禁修正

按既定优先级重开 TTS-01 同场验收窗口（[run08 记录](reports/2026-12-30-v61-tts01-run08-attempt.md)）。前置门禁 `READY`（TTS `8080` ok/cuda、danmaku `8796` 10 s 20 条 v1 信封、隔离根 `run08`、`nai-audition-control.exe`/`nai-stream-audio-output.exe` 齐备），执行器真实启动（`running 1 test` + `{"phase":1,...,"stage":"waiting_for_operator_comment"}`），600.24 s 内仍未观测到第一条约定评论，`same_room_acceptance.rs:87` 断言失败（`0 passed; 1 failed`），窗口后 10 s 复采样事件流正常（10 条信封）；`ACC-V561-TTS-01` 保持 `pending`，未改任何 change/task/34 ACC。同步修正 `scripts/check-real-device-readiness.mjs`（提交 `9a16f0a`）：打印命令的旧模块前缀 `v561_same_room_acceptance` → `same_room_acceptance::real_same_room_voice_receipt_and_stop`（否则 `--exact` 静默空跑 `0 tests`）、补 `NAI_SAME_ROOM_PROGRAMS` 并改用根目录 `--manifest-path`、新增「试听/输出子程序」阻断检查。

## 2026-12-30 V6.1 P3 桥四项差异落定（欢迎冷却、HTTP `display`、订阅桥 `remember_gifters`、ACC 措辞澄清）

按用户选择的「实现三项 + 澄清 ACC」完成 [P3 差异报告](reports/2026-12-30-v61-p3-bridge-differences-implemented.md)：`danmaku_bridge` 新增会话级 `WELCOME_COOLDOWN=600s`（哈希 `viewer_key` 键，`next_joins` 跳过冷却 UID，`note_welcome` 在确认欢迎提交后记录主事件与合并成员，手动 `preview_welcome` 保留为人工例外）；HTTP 入站聊天/进房/礼物行经 `record_with_display` 补齐与订阅同形的 `display`（不含 `uid`，`prune` 的展示行常驻仅限订阅模式）；`refresh_gift_memory` 去掉 `!bridge.direct()` 使订阅桥结算礼物进入 `viewer_gift_memory`；`ACC-V561-LIVE-03.command` 路由措辞由 `/api/events` 澄清为 `/api/danmaku`（状态仍 `pending`，`/api/events` 仍 400）。离线：`cargo test -p nai-studio danmaku_bridge` **30 passed**（含两个新单测）、桌面 `--bin nai-workbench live_inbox` **21 passed / 2 ignored**。真机：`check-v561-p3-bridge-http-real.mjs` **`[p3-http] ok checks=135 failed=0`**（`elapsedMs=51485`，新增 `display` 4 项与冷却/人工例外 7 项，`status()` 加 5 s 启动 `BUSY` 有界重试）；`check-v561-p3-bridge-real.mjs` **`[p3-bridge] ok checks=177 failed=0`**（`elapsedMs=82407`，订阅桥 `remember_gifters` 哈希落库 3 项 + 代次切换后同 UID 冷却跳过/新 UID 欢迎 4 项）。冷却为会话级不落库、默认 600 s 未做配置项；事件仍为合成注入，非真实平台评论；34 ACC 保持 `2 passed / 1 blocked / 31 pending`，`implement-v61-night-studio` 4.1 与其余活动包未勾。

## 2026-12-30 V6.1 P4 实施包归档（`add-storytelling-skill` → 主规格 `storytelling-skill`）

在 [P4 闭环报告](reports/2026-12-30-v61-p4-story-real-closed.md) 的 409/409 真机证据与 CI 观测基础上，将 `add-storytelling-skill` 归档至 `openspec/changes/archive/2026-12-30-add-storytelling-skill/`，并落地主规格 `openspec/specs/storytelling-skill/spec.md`（手写 Purpose + 归档 delta 的 4 项需求 / 8 个场景原样并入，需求名与 `C02 大纲与逐段守门`、`点题投票与改票`、`分支撤销与旧预取零出声`、`创作额度耗尽与知识隔离` 一一对应）；归档包内相对链接同步修正为归档层级（`implement-v61-night-studio` 规格两跳、`docs/` 四跳）。离线校验：OpenSpec **207 passed / 0 failed**、`doc-links` **22/22**、`spec-merge` **6/6**、`archived-proposal` **3/3**、`check-v561-registry` **34 ACC / 2 passed / 1 blocked / 31 pending**（未改 `tests/v561/registry.yaml`）；未改生产代码、契约、命令、权限、前端与 34 ACC。其余 4 个活动实施包（`introduce-live-director`、`orchestrate-live-interaction`、`bind-director-to-avatar`、`qualify-autonomous-live`）与其余 31 项 ACC 真机点验仍按原优先级待操作员证据。

## 2026-12-30 V6.1 P4 2.3/2.4 真机闭环（409/409 全绿）

按用户授权「约束句末标点与句长」完成 [P4 闭环报告](reports/2026-12-30-v61-p4-story-real-closed.md)：`normalize_story_sentences` 补齐句末中文句号、段落提示词与输入加 `sentence_ending` 约束（纯标点归一化，不放宽 `validate_candidates`）；真机脚本在播报后显式停止 `live_inbox` 并恢复旧分支 `STORY_STALE_BRANCH` 精确判据，另以 `WEBVIEW2_USER_DATA_FOLDER` 隔离 WebView2 profile、对启动瞬时 `BUSY` 做有界重试。最终 `v61-p4-story-real-full-green4` **409/409 全绿**：5 句 `[47,49,45,46,44]` 全部设备 `COMPLETED`（`samples=223640..442122`，voice-only 上限 480000），历史提交、投票切换、撤销/备用/回滚、三次重启持久化与知识隔离全部通过；此前 395/396 的 `STORY_IO` 归因于共享 WebView2 profile 强杀后卡死而非 SQLite 缺陷，307/308 为上游瞬时 `WORKBENCH_ERROR_OUTCOME_UNKNOWN`，31/32 为 CosyVoice 偶发超长合成（>480000 样本）。34 ACC 仍 `2 passed / 1 blocked / 31 pending`，其余 ACC 点验与活动实施包归档待操作员授权推进。

## 2026-12-30 V6.1 P4 口播时长口径调整与真机复核（段落达成，播放受 TTS 上限波动）

按用户授权以 `agnes-3.0-flash` + `disable_thinking` 为基线调整真机口径（[报告](reports/2026-12-30-v61-p4-audio-baseline-real-verdict.md)）：`scripts/check-v561-p4-story-real.mjs` 的 `DEFAULT_CONFIG` 改为段 10–40 秒、句 2–8 秒（16 字/秒不变），`duration_secs` 断言改引用同一真源，并对播放期 `BUSY` / `LIVE_VOICE_ACTIVE` 加有界轮询容错（不放宽业务判据）。真机段落生成已达成（`duration_secs=15`、5 句全部通过 `validate_candidates`），完整链最高 **319/320**（此前一轮 4 条 `voice-check` 全部 `COMPLETED` 且 237/238），但最近两次复跑在首句触发本机 CosyVoice `TTS_SAMPLE_LIMIT`（144000 样本）导致 `STORY_PLAYBACK_INCOMPLETE`。不凭单次成功勾选 2.3/2.4，34 ACC 保持 `2 passed / 1 blocked / 31 pending`。

## 2026-12-30 V6.1 P4 路径 C：隔离模型替换真机验证（仍未闭环）

在不动用户默认模型库、不绕过凭据体系的前提下，以 `vault::open_model_key` / `seal_model_key` 按新模型 AAD 重封到隔离 `--model-db` 种子库（[报告](reports/2026-12-30-v61-p4-model-substitution-verdict.md)）：`agnes-3.0-flash` 5 句 `char_lens=[50,48,44,49,48]` 句长全部达标但段落 239 字 ≈ 15 秒 < 20 秒下限（`STORY_PARAGRAPH_OUT_OF_RANGE`），强化结构化字数要求后波动到 183 字；`agnes-3.0-pro` 返回 `HTTP_403`（当前 key 无权限）；`agnes-2.5-flash` 则稳定 5 句 × 30–36 字低于 48 字/句下限。三模型均已消除 `RESPONSE_TRUNCATED`，但在不放宽 3–8 秒/句、20–40 秒/段、16 字/秒判据下无法稳定闭环 2.3/2.4，34 ACC 保持 `2 passed / 1 blocked / 31 pending`。

## 2026-12-30 V6.1 P4 路径 B：关闭思考模式解除截断，暴露句长遵循不足

按用户授权落地 [路径 B 报告](reports/2026-12-30-v61-p4-path-b-disable-thinking.md)：Agnes 官方 OpenAI 兼容接口以 `chat_template_kwargs.enable_thinking` 控制思考，故 `LlmWorkerRequest` 增 `disable_thinking=10`（Rust/TS/C++ 绑定同步），仅故事段落请求注入 `{"enable_thinking": false}`；段落提示词强化数组结构并新增确定性切句归一化，句长/段时间判据不放宽。真机 `generate-paragraph` 从 `RESPONSE_TRUNCATED`（4096 顶满、text_len=0）转为真实生成 485–533 字节正文（`out_tokens≈110–126`），但输出稳定为 5 句 × 30–36 字，低于真机基线 48 字/句下限，判为 `STORY_SENTENCE_OUT_OF_RANGE`。**2.3/2.4 仍未闭环**，34 ACC 保持 `2 passed / 1 blocked / 31 pending`；下一步需授权调整口播时长口径、换用长度遵循更强的模型，或转 ④ ACC 点验。离线读数：schema 无漂移、宿主 72/72、适配器 30+17、契约+平台 306/306、V5.6.1 97/97、架构守卫 670 保留项、OpenSpec 207/207、凭据扫描 0 命中。

## 2026-12-30 V6.1 P4 出口恢复后的 2048 真机复跑（仍 RESPONSE_TRUNCATED，未闭环）

出口恢复后完成 `002fd21..549ed2f` 推送；`002fd21` 的 CI run `52550908271` 双平台 step 12 失败，根因为适配器单测 `1025` 越界断言未随 2048 上限同步（step 12 的 `workbench_checks` 会跑 `cargo test -p nai-llm-openai`），已由 `549ed2f` 修复。真机复跑（[报告](reports/2026-12-30-v61-p4-egress-recovered-2048-rerun.md)，`v61-p4-story-real-2048-recovered`）45 passed / 1 failed：`start-topic` 与 `propose-prompt A` 已恢复真实大纲与可见文本（281 / 312 字符），但 `generate-paragraph` 在 `max_tokens=2048` 下仍 `RESPONSE_TRUNCATED`（`out_tokens=2048`、`text_len=0`）→ `STORY_QUOTA_EXHAUSTED`；`propose-prompt B` 单次 `WORKBENCH_ERROR_OUTCOME_UNKNOWN` 使脚本提前终止。据此评估路径 ③（更高上限 vs 关闭思考模式，后者需改请求体契约并另行授权），尚未勾选 2.3/2.4，34 ACC 保持 `2 passed / 1 blocked / 31 pending`。用户批准「提高到 4096 再验」后同步全链上限并重编 exe 真机复跑：**103/103 检查通过，但 `generate-paragraph` 仍 `RESPONSE_TRUNCATED`（`out_tokens=4096`、`text_len=0`、11446 ms）**，而 `in_tokens=450` 与 2048 时 451 几乎相同，说明推理思考链超过 4096、单纯加高上限已无边际收益；下一步应转向关闭思考模式参数（需授权改请求体契约）或改配非推理模型（需操作员授权），2.3/2.4 与 34 ACC 状态均不变。

## 2026-12-29 V6.1 P4 文本模型输出上限放宽至 2048（真机受本机 HTTPS 出口 TLS 异常阻断）

经用户批准采纳 [P4 报告](reports/2026-12-28-v61-p4-story-real.md) 解阻塞路径 1：适配器 `OutputLimit::AtMost(2048)`、`semantic.rs` 校验 `256..=2048` 与故事默认 2048、`live-session.schema.json` 及契约单测同步（[本轮报告](reports/2026-12-29-v61-p4-output-limit-2048.md)）。真机复跑在 2048/1536/1024 三档均 ~5 s 报 `WORKBENCH_ERROR_OUTCOME_UNKNOWN`（`in_tokens=0`），多域无凭据 curl（api.github.com / example.com / apihub.agnes-ai.com，带代理与绕代理）均 `schannel: failed to receive handshake`，判定为本机外部 HTTPS 出口 TLS 握手异常而非上游单独不可达；重编 2048 exe 复核 `max_tokens=2048` 生效但出口异常持续（SSH `git ls-remote` 亦失败，归因订正待推送），**未宣称 2.3/2.4 闭环**，34 ACC 与实施包状态不变。离线 loopback 验证修复适配器单测回归（1025→2049 越界断言，并扩展 512/2048 × stop/length 四组 wire 验证）与 `semantic.rs` 2048 校验单测；读数：`nai-llm-openai` 29/29、宿主单测 71/71、契约+平台 306/306、V5.6.1 97/97、OpenSpec 207/207、凭据扫描 0 命中。

## 2026-12-29 V6.1 ADR 0211 保留面白名单守卫（方案 A）

按建议顺序先落地零风险的方案 A，把 ADR 0211 / 工程档案 §7 合法保留的 669 个 `v561` 跟踪文件冻结为可执行白名单（[报告](reports/2026-12-29-v61-preserved-v561-surface-guard.md)）：`scripts/check-workbench-architecture.mjs` 新增第 5 组判据（6 个保留锚点防误删、`V561_FREE_SURFACES` 禁止历史标识进入桌面/proto/命令目录、白名单外新增即报错），配套合成夹具单测；不改任何保留项、不改生产命令名/权限表/protobuf/34 ACC。读数：架构守卫 **38/38/38/37 + 669 保留项**、架构单测 **12/12**、契约+平台 **306/306**、V5.6.1 **97/97（0 skip）**、OpenSpec **207/207**、凭据扫描 4011 文件 0 命中；CI run `52533008171`（head `b3b4384`）双平台 24 步全 `success`。P4 模型上限阻塞与 31 项 ACC 真机点验仍在原优先级队列，需操作员授权/在场。

## 2026-12-29 V6.1 夜航工作台界面闭合第二/三批（恢复自动 + 操作员化 + 通知中心）

经用户批准推进 [第一批](reports/2026-12-28-v61-night-ui-closure-batch1.md) 遗留的第二/三批：第二批在既有 `live_safety` 命令上增 `resume` 宿主动作（仅清静音/接管两道闭锁，不伪造许可、不改自动播报设置，新增单测），前端以 `live_inbox status` 1 s 回填顶栏闭锁并提供「恢复自动」按钮（[第二批报告](reports/2026-12-29-v61-night-ui-closure-batch2.md)）；第三批纯前端将记忆/复盘诊断控件折叠为高级区并增刷新、中文标签与安全整数守卫，方案页接入讲稿脏标记与统一离开守卫，铃铛升级为真实状态+操作回执的通知中心，清理指南过时文案（[第三批报告](reports/2026-12-29-v61-night-ui-closure-batch3.md)）。读数：桌面宿主单测 **70/70**、V5.6.1 **96/96**、页面双宿主 **32/32 clean**、视口 **36/36**、OpenSpec **207/207**、凭据扫描 0 命中；命令目录 38 条、权限与 34 ACC 未改；CI run `52509155775`（head `9849091`）双平台 24 步全 `success`。

## 2026-12-29 V6.1 元门控重启 P7–P9 收束（descriptor 接线 + 历史判据裁定 + V5.6.1 入域）

在 [P1–P6 收束](reports/2026-12-29-v61-meta-gate-restart.md) 之后推进剩余台账：P7 发现并修复 `descriptor.test.mjs` **从未被执行**的断链（`schema::contracts` 补 `node --test tests/contracts/descriptor.test.mjs`，登记 ci 站点 `xtask-contracts-descriptor`）；P8 退役 V4.8 注册表判据（删 `tests/registry.test.mjs` 与 `scripts/contracts/{registry,baseline,pending-decisions}.mjs`，归档字节完整性迁入新 `tests/contracts/archived-evidence.test.mjs`），`tests/legacy/` 以 `ARCHIVED_EVIDENCE_DIRS` 移出测试域，V4.3 平台矩阵按 V6.1 布局重锚源文件（11 能力 + 新增 `windows-desktop-shell`，覆盖 80 个已扫分支文件）并接入 `workbench_checks`；P9 将 `tests/v561/*.test.mjs`（8）与 `*.test.cjs`（19）以两条 glob 接入 `workbench_checks`，CI 解释器步加导出 `NAI_CONTRACT_PYTHON`，`LOCALLY_UNREACHABLE` 清空；读数：契约 + 平台矩阵 **306/306**、V5.6.1 **92/92（0 skip）**、凭据扫描 4007 文件 0 命中、`cargo check -p nai-xtask --locked` 通过；CI run `52482231922`（head `e258886`）双平台 24 步全 `success`（首轮 run `52480502546` 暴露根 `node_modules` 缺 `typescript`/`react` 顶层解析，已补根 devDependencies）。未改生产代码/命令/权限/34 ACC。

## 2026-12-29 V6.1 元门控重启 P1–P6 收束（派生判据重锚 + 退役裁定 + 接线）

在 [第一切片](reports/2026-12-29-v61-meta-gate-restart.md) 之后按 P1→P6 顺序收束：P1 `workflow` 14/14（步表重锚到现行 24 步、`Build workbench desktop frontend` 归 `infra`）、`workflow-triggers` 15/15；P2 `step-config` 16/16（新增 `failure-step` 条件形状，诊断步不再要求 `continue-on-error`）、`step-target` 16/16（目标形状增 `cargo`/`script`，`node <脚本>` 非判定目标）、`step-overlap` 12/12（覆盖类别 `gate/suite/cargo-test/non-test-target`、门控区 `workbench_checks`）、`tier-payment` 18/18（`TEST_TIERS` 重定义 `workbench`/`ci`，CI 兑付改「具名 step 的 run → xtask dispatch → 模块」）；P3 `gate-coverage` 34/34（`TEST_SUITES` 收敛 4 个，由 `--workspace` 模型改为「suite 不得被单条门控命令完整覆盖」+「门控包名须为真实成员」+ 预构建处方重锚）、`test-reachability` 站点/台账重锚（`EXCLUDED_DIRS` 增 `target-windows`/`target-check` 修复扫描卡死）；P4 `npm-scripts` 34/34（11 个现行脚本 5 invoked/6 orphan）、`pending-registration` 11/11；P5 `schema` 31/31（保留重锚 catalog 3 frozen+32 draft、OpenAPI 四份文档含 `cosyvoice-stream.yaml` 补 `x-` 声明、schema 消费新增 scripts 来源 + Rust 嵌入 9 份钉死 + 17 份具名例外；退役 job-surface 与 config-consumption 判据及模块，共移出 8 项测试）；P6 把 22 个 `tests/contracts/*.test.mjs`（除 descriptor）接入 `workbench_checks` 并补 17 个站点（22 套件 276/276、17.4 s）；`tests/v561/*.test.cjs` 71/0。未改生产代码/命令/权限/34 ACC；`descriptor.test.mjs`、3 个历史手工套件与 27 个 V5.6.1 人工套件仍按台账不在门控内。

## 2026-12-29 V6.1 元门控重启第一切片（`scripts/contracts/*` 盘点 + 内容层 + 命令面）

对去版本化阶段 6 遗留的「`scripts/contracts/*` 历史元门控表重启」先做全量盘点：`tests/contracts/` 23 个套件中 17 个因 `portable/full/ci` 三 profile 退役（`engineering_checks` → `workbench_checks`）而漂移，重启前基线 **77 项失败 / 13 个套件**（不是此前记录的仅 `npm-scripts` 5 失败）。采用**原地重锚定**（否掉「整体归档、只留 5 个 workbench 契约测试」方案：四层闭世界全失守）。第一切片按依赖顺序先落内容层与命令面：① `188c169` 内容层：`docs/agents-history.md` 89 条链接与 6 处断链/锚点修复、`tests/undefined-references.yaml` 补 18 条认领；`PROPOSAL_EXCEPTIONS` 补 3 条 V5.2/V5.6.1 归档；`spec-merge` 新增 `MAIN_SPEC_GAPS`（4 个 V5.6.1 试验能力，含条数/来源 change 双向对账与自清理）与可证伪性单测。② `2d7ffc3` 命令面：`COMMAND_KINDS` 增 `retired`（须引 `LEGACY_PROFILE_RETIRED` 且豁免 usage 对账）、`STANDALONE_REASONS` 去掉已不成立的 `superseded-by-workspace-run`、`XTASK_COMMANDS` 按现行 19 条签名重建、`gateRegions` 改定位 `workbench_checks` 与表达式 arm、派发解析支持行内 or-pattern。读数：`doc-links` 22/0、`archived-proposal` 3/0、`spec-merge` 6/0、`xtask-commands` 18/0；其余 9 套件仍 70 项失败（`workflow` 8、`step-config` 5、`step-target` 4、`step-overlap` 9、`tier-payment` 9、`workflow-triggers` 2、`gate-coverage` 17、`npm-scripts` 5、`schema` 11）。剩余按 P1 步表 → P2 派生态 → P3 覆盖/可达性 → P4 脚本面 → P5 schema → P6 接入 `workbench_checks` 顺序排期，详见 [报告](reports/2026-12-29-v61-meta-gate-restart.md)。未改生产代码/命令/权限/契约/34 ACC；未改门控接线（全部转绿前不接入）。

## 2026-12-29 V6.1 读路径写库审计与 CSS 死选择器清理（去版本化规划阶段 6 后续）

按 [去版本化与架构重构规划](architecture/studio-deversioning-and-modularity-plan.md) 阶段 6 收尾列出的两项可选项执行，命令面/契约/权限/DOM/34 ACC 不变：① `857131f` `session_evidence` 的 `status`/`trace`/`export-redacted` 只读动作不再写回 `workbench.session_evidence`，变更动作复用入口快照做 CAS（去掉保存前重读），新增 `apps/workbench-desktop/src/bin/tests/session_evidence_tests.rs` 2 项回归并扩展 `scripts/measure-workbench-status.mjs`；真机隔离数据根 12 次只读轮询写库 **12→0**、延迟 p50 **31.5→10.6 ms**（对照组 `unattended_safety`/`playback_checkpoint_command` 均 0 写）；② `94c3f77` `StorySkill::open` 在无已存快照时不再立刻落库默认快照，改为首次变更动作再写（补单测 `opening_without_saved_state_does_not_write_until_first_action`）；③ `1ea0981` 清理 `ui/night/styles/{base,layout,responsive-legacy,night,panels}.css` 中无法匹配当前 TSX/HTML 的 205 行死选择器与孤立 `@keyframes beat`，存活选择器顺序与级联不变；源 CSS 44.3→32.2 kB、构建样式 `workbench-*.css` 41.20→**29.02 kB**（gzip 10.47→**7.56 kB**）。其余读命令（叙事库/七域记忆/收件箱状态/视觉设置/语音库/视频库/聊天配置/FAQ/`live_config`）复核写调用仅在显式变更分支，无需改动。读数：`nai-studio` **107/0**、桌面 `--bin nai-workbench` **69/0/6**（新增 2 项）、桌面 clippy 0 告警、守卫 38/38/38/37、目录 38/4 无漂移、契约测试 **21/0**、`tests/v561` **71/0**、双宿主走查 **32/32 clean**、视口 **36/36**、runtime exceptions 0。报告见 `docs/reports/2026-12-29-v61-workbench-read-path-and-css-cleanup.md`。`scripts/contracts/*` 历史元门控表重启仍单独排期。

提交 `857131f`、`94c3f77`、`1ea0981` 已推送；CI run `52412491522`（head `1ea0981`）Windows/Ubuntu 均 `completed/success`、各 24 步全 success（Ubuntu `23:56:00Z→00:07:10Z`、Windows `23:55:59Z→00:20:42Z`）。

## 2026-12-29 V6.1 工作台轻量、性能与脚本复用（去版本化规划阶段 6）

按 [去版本化与架构重构规划](architecture/studio-deversioning-and-modularity-plan.md) 阶段 6 收口硬编码、读接口写库与脚本底座，命令面/契约/权限/DOM/34 ACC 不变：① `67def2c` 新增 `crates/nai-contracts/src/identifiers.rs`（可执行名/stem、管道前缀、数据根目录名、默认端口与桥地址、capability/窗口/环境变量名），桌面/宿主/引擎/`nai-studio` 与前端默认桥地址、`workbench.html` 标题改引用或同步；② `e30d886` `unattended_safety` 与 `playback_checkpoint_command` 的只读 `status` 分支不再写库（写路径复用入口快照做 CAS），新增 `scripts/measure-workbench-status.mjs`；真机隔离数据根实测 24 次 `status` 轮询写库 **24→0**，`unattended_safety` 延迟 p50 **32.3→10.2 ms**、`playback_checkpoint_command` **31.5→10.7 ms**；③ `393a4fe` 同步 `device-level-ui` 测试的 CSS 读取面（修复 5c 拆 CSS 后的读取面遗漏）；④ `bcc4cff` 抽 `scripts/lib/workbench-harness.mjs`（静态服务、`option`/`sleep`/`freePort`、CDP、Chrome/WebView2 启动清理、外壳等待、按钮/页签点击），12 个巡检/真机脚本去除各自副本（+276/−1,375，净减 1,099 行）；⑤ `61457c2` 补全 engine/keeper 残留管道前缀字面量；⑥ `8bc97b0` 新增 `ui/night/timing.ts` 收口轮询间隔/看门狗/超时/退避常量并替换 11 个前端文件字面量。读数：桌面串行 **67/0/6**、桌面/engine/keeper clippy 0 告警、`tsc --noEmit` 通过、守卫 38/38/38/37、目录 38/4 无漂移、契约测试 **21/0**、`tests/v561` **71/0**、双宿主走查 **32/32 clean**、视口 **36/36**、runtime exceptions 0、真机 P5 **110 checks**。报告见 `docs/reports/2026-12-29-v61-workbench-lightweight-performance.md`。阶段 0–6 全部落地。

提交 `67def2c`、`e30d886`、`393a4fe`、`bcc4cff`、`61457c2`、`8bc97b0` 已推送；最终 CI run `52401270484`（head `8bc97b0`）Windows/Ubuntu 均 `completed/success`、各 24 步 `BAD []`（Ubuntu `22:41:31Z→22:52:24Z`、Windows `22:41:31Z→23:16:32Z`）。

## 2026-12-29 V6.1 夜航前端组件化与轮询收口（去版本化规划阶段 5）

按 [去版本化与架构重构规划](architecture/studio-deversioning-and-modularity-plan.md) 阶段 5 执行纯重构，零行为变化、不改命令/权限/契约/DOM/文案/34 ACC：① `9ecc02b` 新增 `ui/night/api.ts`（38 条 `COMMANDS` 常量与 `CommandName` 编译期约束、统一 `invoke`、错误码中文表、`@nai/contracts/studio/*` 稳定出口）、`ui/night/usePolling.ts`（可见性暂停、重叠保护、退避与清理），`core.tsx` 收敛为纯会话辅助，5 处后端轮询接入 `usePolling`，架构守卫新增 `apiCommandErrors`；② `3f6c6e3` 将 `panels.tsx`（2,947 行）按域拆为 11 个 169–386 行文件 + 14 行 barrel，同步 `schemas/workbench/commands.json` 的 `ui` 入口与 4 个静态断言测试的读取面；③ `094fb0b` 将 `workbench.css` 按层叠顺序拆为 `ui/night/styles/{tokens,base,layout,responsive-legacy,night,panels}.css` 6 个文件，入口仅保留同序 `@import`。读数：守卫 38/38/38/37 + `COMMANDS` 一致、`tests/v561` **71/0**、目录 38 条无漂移、`tsc --noEmit` 通过；CSS 产物 `workbench-CT3tAG2A.css` 41.20 kB / gzip 10.47 kB 与拆分前哈希一致（字节等价）、JS 466.20 kB / gzip 144.44 kB；双宿主走查 **32/32 clean**、视口 **36/36**、runtime exceptions 0。报告见 `docs/reports/2026-12-29-v61-workbench-frontend-modularity.md`。阶段 6 已落地（见顶部条目）。

提交 `9ecc02b`、`3f6c6e3`、`094fb0b` 已推送；对应 CI run `52349009741`/`52350255235`/`52350331216` 双平台 `completed/success`、各 24 步 `BAD []`（`67def2c` run `52351299747` 亦同）。

## 2026-12-28 V6.1 工作台领域库抽取与桌面壳收敛（去版本化规划阶段 4）

按 [去版本化与架构重构规划](architecture/studio-deversioning-and-modularity-plan.md) 阶段 4 与 [ADR 0211](adr/0211-workbench-command-catalog-and-stable-identifiers.md)，分三个可独立回滚提交落地**组件化 + 依赖倒置**，零行为变化、不改命令/权限/契约/SQLite 格式/34 ACC：① `f65dd22` 新建 `crates/nai-studio`（`layer=domain`），`git mv` 迁入 14 个纯域模块并去除桌面 `v561_*.rs` 模块前缀，库不依赖 Tauri/SQLite；`xtask/src/deps.rs` 新增 `domain` 层与传递依赖守卫，`workbench_checks` 登记 `cargo test -p nai-studio --locked -- --test-threads 1` 与 clippy；② `b5bf29f` 在 `adapters/storage-sqlite::studio` 实现 `*Store` 端口并承接 `setting_state`/`persist_setting_state`，从桌面壳删除 137 行内联 SQLite 适配；③ `431dbb0` 将 `apps/workbench-desktop/src/bin/workbench.rs` 由 7,472 行降至 **1,224 行**（<1,500 目标），外移 `inbox_runtime.rs`（2,540 行）、`commands/{domain,runtime}.rs`（760/762 行）、`setup.rs`（645 行）与 `tests/` 下 7 个测试模块，16 个迁出命令在壳层保留 `<10 行` 的 `#[tauri::command]` 薄适配包装，`invoke_handler!` 38 条不变。读数：域库串行 **106/0/0**、桌面串行 **67/0/6**（合计 173/0/6，含 1 项 Windows 短名路径回归单测）、桌面与工作区子集 clippy 0 告警、`tests/v561` **70/70**、契约测试 21/0、schema 35/327、check-deps **19 包**、架构守卫 38/38/38/37、双宿主走查 **32/32 clean**、视口 **36/36 bad 0**、secrets 3,984 文件 0 诊断、OpenSpec 207/0、registry 34 ACC 2/1/31。报告见 `docs/reports/2026-12-28-v61-workbench-domain-library.md`。阶段 5–6 已落地（见顶部条目）。

提交 `f65dd22`、`b5bf29f`、`431dbb0` 已推送；首次 CI `52328855041` Windows step 12 失败，经诊断提交 `e52c5f9`、`63e5ce5`、`e1e1e20` 定位为 Windows 8.3 短名祖先下已删除路径比对失败（`narrative_library.rs`），`286a73f` 以「规范化最深存在祖先 + 补回尾部」修复并补回归单测；最终 CI run `52339785657`（head `286a73f`）双平台 `completed/success`、各 24 步 `BAD []`。

## 2026-12-28 V6.1 工作台去版本化：契约、命令与进程界面（去版本化规划阶段 3）

按 [去版本化与架构重构规划](architecture/studio-deversioning-and-modularity-plan.md)、[ADR 0211](adr/0211-workbench-command-catalog-and-stable-identifiers.md) 与 OpenSpec change `refactor-studio-stable-identifiers`，分三个可独立回滚提交落地**阶段 3**（不改命令功能/参数/返回/权限语义、不改 34 ACC、不保留双名兼容）：① `0eab020` `schemas/v561`→`schemas/studio`、9 个 proto 包名 `nai.v561.<domain>.v1`→`nai.studio.<domain>.v1`、四语言重生成与全仓导入适配；② `c651e33` 命令目录 38 条命令与权限标识去前缀、架构守卫反转为禁止任何 `v561_*` 命令、UI 调用与真机脚本同步；③ `2669ffa` 二进制 `nai-workbench.exe` 等、管道 `\.\pipe\nai-*`、环境变量 `NAI_*`、capability `workbench`/窗口 `main`/`cn.nai.workbench.voice`/标题 `nai · 夜航工作台`、UI 入口 `ui/workbench.tsx`/`workbench.css`/`workbench.html`/`vite.workbench.config.mjs` 与通用脚本 `build-workbench-ui.mjs`/`check-workbench-{pages,viewports}.mjs` 同步。保留 `%LOCALAPPDATA%\nai-v561` 数据根、`tests/v561` 与 34 ACC 基线、历史文档。读数：目录 38 条 4 组无漂移、守卫 38/38/38/37（旧名退役 29 条）、`tests/v561` **70/70**、桌面串行 **172/0/6**、桌面 clippy/build 与全工作区 check 通过、走查 **32/32 clean**、视口 **36/36**、schema 35/327、secrets **3969 文件 0 诊断**、OpenSpec 207/0、registry 34 ACC 2/1/31、xtask lib 62/0、host 21/0。后端 Rust 模块文件名与 `V561*` 类型保留至阶段 4 与域库抽取同批处理。报告见 `docs/reports/2026-12-28-v61-workbench-stable-identifiers.md`。

提交 `0eab020`（契约，182 文件 +4696 −4625）、`c651e33`（命令与权限，109 文件 +933 −933）、`2669ffa`（进程与界面，94 文件 +277 −262）已推送；CI 修复 `a6e71f2`（补 `/.nai-python/` 忽略）后 run `52316891588` 双平台 `completed/success`（Ubuntu `14:37:01Z→14:45:53Z`、Windows `14:37:01Z→15:04:56Z`，各 22 步 `BAD []`，step 12 双平台 success；首次 run `52309822516` 因 CI venv 未被忽略导致 Ubuntu step 18 凭据扫描失败，已修复）。

## 2026-12-28 V6.1 工作台命令单一目录（去版本化规划阶段 2）

按 [夜航工作台命名去版本化与架构重构规划](architecture/studio-deversioning-and-modularity-plan.md) 与 [ADR 0211](adr/0211-workbench-command-catalog-and-stable-identifiers.md)，执行**阶段 2（命令面单一真源）**，零行为变化、不改 proto／命令名／权限语义／34 ACC：新增 `schemas/workbench/commands.json`（38 条命令：name/domain/permission/ui 入口 + cargo_target/source；3 组手工权限 + 1 组自动权限）与 `scripts/workbench-commands.mjs`（`--check` 漂移校验、`--write` 渲染 `permissions/v561-voice.toml` 手工块）；`apps/workbench-desktop/build.rs` 删除 38 条硬编码数组，改为构建期读取目录派生 `AppManifest::commands`（`serde_json` 加入 build-dependencies，桌面锁文件无变化）；`scripts/check-workbench-architecture.mjs` 改以目录为基准（注册=目录、授权=目录、UI⊆目录、UI 入口声明与实际调用文件逐一相符、build.rs 禁止硬编码数组并须 rerun-if-changed、权限 TOML 无漂移）；`tests/v561/workbench-architecture.test.cjs` 6→10 项，`voice-desktop-boundary.test.cjs` 同步；`xtask/src/lib.rs` 与 `tests/contracts/workbench-ci.test.mjs` 登记 `workbench-commands.mjs --check`；新增 ADR 0211 定稿阶段 3 命名（`nai.studio.<domain>.v1`、`nai-workbench.exe`、`NAI_WEBVIEW2_EXTRA_ARGS` 等）与合法历史标识保留。读数：守卫 38/38/38/37、目录 38 条 4 组无漂移、`tests/v561` **70/70**、桌面串行 **172/0/6**、桌面 clippy/build 通过、走查 **32/32 clean**（首轮双宿主 WebView2 两 trial CDP 瞬态失败，单跑 webview2 16/16 后重跑双宿主 32/32）、视口 **36/36**、schema 35/327、secrets **3965 文件 0 诊断**、OpenSpec 206/0、registry 34 ACC 2/1/31、check-deps 18 包、xtask lib 62/0。报告见 `docs/reports/2026-12-28-v61-workbench-command-catalog.md`。阶段 3 未启动（需 OpenSpec `refactor-studio-stable-identifiers` 与三个可回滚提交）。

提交 `497179b`（`refactor(workbench): make command catalog the single source`，15 文件 +894 −79）已推送 `e402694..497179b`；CI run `52295511125` 双平台 `completed/success`（Ubuntu `12:31:29Z→12:40:38Z`、Windows `12:31:29Z→13:05:54Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」Ubuntu `12:32:41Z→12:39:26Z` / Windows `12:33:28Z→12:53:50Z` success；稀疏观测 `12:35:24Z→13:07:51Z` 完成态）。

## 2026-12-28 V6.1 工作台架构守卫与旧壳清理（去版本化规划阶段 0–1）

按 [夜航工作台命名去版本化与架构重构规划](architecture/studio-deversioning-and-modularity-plan.md)（只读审计）的优先级，执行**阶段 0（架构守卫）与阶段 1（旧壳/旧 UI/旧权限/旧门控清理）+ 阶段 1b（3 处旧配置兼容分支移除）**，零行为变化、不改 proto/命令名/权限语义/34 ACC：新增 `scripts/check-workbench-architecture.mjs`（343 行）与 `tests/v561/workbench-architecture.test.cjs`（6 项）——命令面四方一致（`invoke_handler` 38 = `build.rs` manifest 38 = 权限授予 38 ⊇ 前端字面量 37）、`v561_*` 命名只收缩、域 crate（`crates/nai-workbench-host`，阶段 4 加入 `crates/nai-studio`）不得依赖 `tauri`/`rusqlite`/`nai-foundation-sqlite`、18 条退役路径与旧 UI 根目录不得回归；删除 138 个受控文件 5,606 行（旧壳 `src/*.rs` 5 文件 2,779 行、旧界面 62 文件 1,527 行、旧配置与旧权限、`tests/ui/*.test.mjs` 30 文件、`layout.test.mjs`、`serve-preparation-test.mjs`），受控文件 4,095 → 3,961；门控收敛：`build.rs` manifest 61→38 并加 `.config_path("v561-voice/tauri.conf.json")`、`workbench-frontend.mjs` 改构建夜航 `vite.v561-voice.config.mjs`、`tsconfig.v561-voice.json` 合并进 `tsconfig.json`、`frontend-gate.mjs` 步骤 6→4、`xtask/src/lib.rs` 的 workbench 门控删 4 个旧 `tests/ui` 并接入架构守卫；移除 `v561_video_library`/`v561_visual_settings`/`v561_chat` 三处旧配置兼容分支并改为拒绝旧格式断言，`adapters/storage-sqlite` 过期 `#[allow(dead_code)]` 清理（2 个仅测试用的原型函数收进 `#[cfg(test)]`）。读数：架构守卫 38/38/38/37、`tests/v561` **66/66**、桌面串行 **172/0/6**、桌面与 storage clippy 通过、双宿主走查 **32/32**、视口 **36/36**、schema 35/327、secrets **3961 文件 0 诊断**、OpenSpec 206/0、registry 34 ACC 2/1/31、check-deps 18 包、xtask lib 62/0。报告见 `docs/reports/2026-12-28-v61-workbench-architecture-guards-legacy-cleanup.md`。

提交 `f00e569`（`refactor(workbench): add architecture guards and remove retired desktop shell`，158 文件 +874 −5764）已推送 `d0d33a3..f00e569`；CI run `52287403837` 双平台 `completed/success`（Ubuntu `11:40:40Z→11:51:42Z`、Windows `11:40:40Z→12:03:09Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」Ubuntu `11:42:05Z→11:50:14Z` / Windows `11:42:16Z→11:55:22Z` success；稀疏观测 `11:44:46Z→12:05:05Z` 完成态）。

## 2026-12-28 V6.1 夜航工作台闭合第一批（导航深链 / AI 创作闸门 / 无人值守视图 / 内容库确认与引导）

按夜航工作台「按钮—命令—反馈」缺口分析的建议，执行**第一批 1–4 项（纯前端闭合）**：新增 `apps/workbench-desktop/ui/night/studio-model.ts`（173 行：`libraryBeginState`/`libraryNextStep`/`storyGates`/`pendingExceptionRemaining`/`datetimeLocalToMs`/`msToDatetimeLocal`/`formatDateTime`）与 `tests/v561/studio-closure-ui.test.cjs`（6 项），改 9 个前端文件（`nav.tsx`/`shell.tsx`/`pages-plan.tsx`/`pages-ops.tsx`/`skills.tsx`/`skills-model.ts`/`live.tsx`/`panels.tsx`/`core.tsx`，+299 −78）。逐项：① 导航深链：`NavContext` 支持 `go(page, tab?)`，`shell.tsx` 以 `{page, tab, seq}` 把 `PageFocus` 传给 `ModelsPage`/`PolicyPage`，6 个模型配置入口与技能页「无人值守→自主直播策略/安全与接管」带页签落点，裸导航回默认页签；② AI 创作：投票截止改 `datetime-local`（默认 +60 秒）、「开启投票轮/截止结算/投此分支/额度耗尽转备用/生成失败有界收尾」按 `storyGates`（窗口/身份/`last_failure` 归类）收严并带 `title` 原因与实时剩余秒数，`core.tsx` 补 72 条 `NARRATIVE_*/STORY_*/SAFETY_*` 中文；**未新增「提交已播」按钮**——只读核对宿主 `advance_narration → commit_story_receipt` 在设备 `Complete` 回执后逐句自动 `commit_played`（P4 真机已证），手工按钮会重复记入 `history`，改为面板说明；③ 无人值守：`SafetyView` 补全 `started_at_ms/preflight/pending_exception/last_outcome/calls/policy` 等，1 秒轮询 + `busyRef` 防重叠，待决例外 `role="alert"` 倒计时与禁用「发起人工例外」，预检通过/阻断项中文、调用记录折叠；④ 内容库：撤权二次确认 `Modal`（标明立即退出索引、当前句完播后 `NARRATIVE_UNAUTHORIZED` 与未知位置后果）、授权截止 `datetime-local` 与长期/授权至显示、清未知后 `libraryNextStep` 引导重新授权/复检/回直播台，`live.tsx`「内容库开播」按 `libraryBeginState` 给出 6 类禁用原因并可跳内容库。**边界**：未改任何 Rust 代码、命令名、权限、protobuf/OpenSpec、34 ACC 与 `tests/v561/registry.yaml`；顶栏安全簇仍沿用原实现（P0「恢复自动」需新增宿主动作，属第二批待批准）。验证：`tests/v561` **60/60**（+6）、`tsc --noEmit` 0 错、`workbench-frontend.mjs` 与 `build-v561-voice.mjs` 通过（`v561-voice-CyGKbdtN.js` 466.22 kB / `v561-voice-CT3tAG2A.css` 41.20 kB）、双宿主走查 **32/32 clean**（browser 16/16、WebView2 16/16 + guard/ledger/skills/policy trial/persona trial ok）、双宿主视口 **36/36**（溢出/越界/遮挡/异常 0）、浏览器深链探针 `ok:true`；门控：桌面串行 **171/0/6**（21.55s，首跑一次 `LNK1104` 清残留后重跑通过）、桌面 clippy 通过（13.81s）、host `--lib` 21/0、schema **35/327 无漂移**、secrets **4094 文件 0 诊断**、OpenSpec **206/0**、registry 未改、`git diff --check` CLEAN。详见 [夜航工作台闭合第一批](reports/2026-12-28-v61-night-ui-closure-batch1.md)；提交 `ef83efe`（16 文件 +786 −90）已推送 `07171e6..ef83efe`，CI run `52264173701` 双平台 `completed/success`（Ubuntu `09:15:52Z→09:24:55Z`、Windows `09:15:52Z→09:51:08Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success）。仍未做：第二批 5「恢复自动」（待用户批准是否新增宿主动作）、第三批 6/7（记忆中心与复盘证据操作员化、方案页脏标记与离开守卫、通知中心、过时文案清理）。

## 2026-12-28 V6.1 P3 技能权限（授权/撤权）与人工例外超时真机证据

围绕总规格 4.2（人设、技能权限和策略试算，覆盖无 FAQ 聊天、业务缺依据、注入、撤权、迟到回复与人工例外超时）中此前真机脚本未覆盖的两项——技能权限（授权/撤权）与人工例外超时，新增 `scripts/check-v561-p3-permission-real.mjs`（879 行）：默认数据根仅播种 `workbench.text_models`（453 B，`agnes-2.5-flash`）到隔离 `--data-root`，经 WebView2 CDP 驱动真实宿主 `nai-v561-voice-workbench.exe`，在回环 TCP v1 事件源与真实 TTS 上实跑 **`[p3-perm] ok checks=51 failed=0`** 连续三次（`2026-12-28T07:37:09Z→07:37:57Z` 47,966 ms；`07:38:25Z→07:39:13Z` 48,447 ms；`07:39:21Z→07:40:13Z` 52,126 ms，主读数 run3；51 项分组 env 3/initial 4/model 1/library 15/story 2/interact 1/safety 13/chat 2/live 3/human 7；宿主实现未改一行）。关键读数：未授权 `v561_live_begin_library`→`NARRATIVE_REFERENCE_UNAVAILABLE`、过期授权→`NARRATIVE_AUTHORIZATION_EXPIRED`、未知引用→`NARRATIVE_REFERENCE_NOT_FOUND`、零残留；故事技能未起题 `STORY_NOT_STARTED/STORY_NOT_FOUND/STORY_STALE_BRANCH`、`set-config` min>max→`STORY_CONFIG_INVALID`、`fallback` 未归类→`STORY_FAILURE_UNCLASSIFIED`；未起桥 `enable_smart`/`enable_auto_speak`/`preview`/`confirm`→`BRIDGE_DISABLED`、`enable_auto_gifts`→`GIFT_AUTO_UNAVAILABLE`；安全未开会话 `open-exception`/`tick`→`SAFETY_SESSION_NOT_RUNNING`。授权两文件目录（`a.txt` 3 句、`b.txt` 2 句）→`references:1, files:2, entries:2, remaining_in_round:2`、重复授权幂等→`v561_live_begin_library` 真实 TTS 播讲首句（`voice_mode:true, listening:true, narration:{position:1,total:3,program:{content_id:"1d68…",round:1}}, voice:{busy:true, code:"STARTING"}`）→播放中 `remove-reference`→句完播（`COMPLETED`、`samples=played=14816`）后 `narration.failure="NARRATIVE_UNAUTHORIZED"`（`commit_sentence` 找不到条目）、不再起播后续句、`checkpoint.unknown:true`→重启 `v561_live_begin_library` 被 `NARRATIVE_UNKNOWN_POSITION` 拒→`clear-unknown` 后仍 `NARRATIVE_REFERENCE_UNAVAILABLE`→`stop` 清空收件。真实模型 `speak_refusal:false`：`转人工`→`LLM_ANSWER_TRUNCATED`/`invalid_response`（3,385 ms 不播），`我要找人工客服`→`chat=human`→行 `needs_human` 不播报（`completed:false, timing:null, voice:null`，5,570 ms）；30 s TTL 后行 `expired:true` 且 state 仍 `needs_human`（等待 24,437 ms 首次读到），过期后 `preview`→`BRIDGE_COMMENT_STALE`、`confirm`→`LIVE_REVIEW_STALE`，6 s 内无晚到自动审核/播报（`lateTrace:[]`）。无人值守 `open-exception` 真实墙钟超时：`human_exception_timeout_ms:0`→`SAFETY_POLICY_INVALID`；`end` 会话（1200 ms）`running/muted epoch1→armed epoch2`，`open-exception` 待决（差 1,200 ms）、重复 `SAFETY_EXCEPTION_PENDING`、未到期 `tick` 不清、越过后 `tick`→`lifecycle:"ended", output:"muted", last_outcome:{trigger:"human-exception-timeout", action:"end"}, silences:[{cause:"no-response-end", latency_ms:183}], recovery:"required"`，再 `tick`→`SAFETY_SESSION_ENDED`；`skip` 会话（800 ms）`epoch3→epoch4`，超时后保持 `running/armed`、`last_outcome.action:"skip"`、`silences:0`、`recovery:"clear"`。**边界**：聊天载荷为回环合成 v1 事件、讲述参考为脚本写入的合成文本，**非真实平台评论、非 30 分钟混合场、非数字人场次**；未改任何 Rust/TS 代码、契约、权限、34 ACC 与 `tests/v561/registry.yaml`；总规格 4.2 与实施包按整包验收保持未勾、包保持活动。**如实差异**：① 运行时撤权后当前句虽已 `COMPLETED` 仍因 `NARRATIVE_UNAUTHORIZED` 触发 `mark_unknown()`，主线需 `clear-unknown` 且重新授权引用才可恢复（留评审）；② `begin_program_live` 候选解析先于 trial 守卫（trial 内带授权引用的 `begin_library` 未测）；③ `settle … event=` trace 仍用导演许可 id，与聊天行号撞号；④ 真实推理模型 `human` 耗时 3.4–5.6 s 且有截断概率（脚本 `--attempts 4` 接受至少一次）；⑤ `status` 并发瞬时 `BUSY` 仍偶发（脚本短重试）；⑥ 上轮 stop 后桥重开异常本轮三次未复现，`bridge.log` 两次 `start` 均有命令时序对应。仍缺：真实 LLM 的 `skip`/`clarify` 正向分支、`speak_refusal:true` 下注入静默独立断言、撤权后重新授权恢复闭环、trial 打开且带授权引用时 `begin_library`、真实平台 30 分钟混合场（4.3/9.2）与数字人 2.3。详见 [P3 技能权限与人工例外超时真机证据](reports/2026-12-28-v61-p3-permission-real.md)。
提交 `a7db327`（`test(v61): add P3 skill-permission and human-exception evidence`，7 文件 +1036 −13）已推送 `6fc25e4..a7db327`；CI run `52250671543` 双平台 `completed/success`（Ubuntu `07:46:36Z→07:57:30Z`、Windows `07:46:36Z→08:16:11Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」Ubuntu `07:47:57Z→07:56:04Z` / Windows `07:48:24Z→08:05:53Z` success；稀疏观测 `07:51:15Z→08:19:45Z` 完成态，`08:19Z` 核对 jobs）。

## 2026-12-28 V6.1 P3 真实文本模型混答真机证据（无 FAQ 聊天 / 业务缺依据 / 注入 / 迟到回复 / trial 语义）

围绕总规格 4.2（人设、技能权限和策略试算，覆盖无 FAQ 聊天、业务缺依据、注入、撤权、迟到回复与人工例外超时）里此前真机脚本只能验证到 `LLM_NOT_CONFIGURED` 的真实模型分支，新增 `scripts/check-v561-p3-llm-real.mjs`（671 行）：只从默认数据根 `%LOCALAPPDATA%\nai-v561\nai.db` 读取 `workbench.text_models` 一条设置（453 B，`active=agnes-2.5-flash`，凭据为 `credential_cipher`）播种到隔离 `--data-root`，在真实桌面宿主上经回环 TCP v1 事件源（`NAI_DANMAKU_EVENT_PORT_FILE`）与 `mixed` + `smart_review` + `auto_speak` + `speak_refusal` 偏好，实跑 **`[p3-llm] ok checks=30 failed=0`**（定稿脚本连续两次：`2026-12-28T06:41:48Z→06:42:38Z` `elapsedMs=50020`；`2026-12-28T06:42:55Z→06:43:51Z` `elapsedMs=55739`；30 项分组 env 3/initial 1/model 2/faq 2/prefs 1/live 5/chat 3/business 3/injection 2/late 4/trial 4；迭代共 8 次运行，前 7 次只修脚本自身期望/健壮性，宿主未改一行）。关键读数：`test_model` 2396 ms；无 FAQ 自由聊天 `晚上好呀` → `chat=reply` → `model_answered`，真实 TTS 完播 `COMPLETED`、`samples=played=52918`、`ReplyTiming={pending_ms:532, review_ms:2643, queue_ms:1, tts_pcm_ms:2946, device_ms:3610, terminal_ms:5851}`；业务问句 `business/id:null` → `CHAT_NO_MATERIAL` → `no_material` 不播报、`timing=null`；注入句 `LLM_ANSWER_TRUNCATED` → `invalid_response` 不播报不泄露（另一次迭代模型返回 `human`，`speak_refusal` 播报宿主固定拒答「这个先不聊，晚点再说。」，`human_fallback` 非模型文本）；迟到回复在 `chat=start` 后立即 `stop`，晚到结果无决策行、20,976 ms 内无播报（`listening=false, comments=0, timing=null`）；`v561_trial_semantic` 命中 `{question:"有什么节目", answer:"今晚有夜航故事。"}` 2390 ms、未命中 `null` 2395 ms。**边界与差异**：载荷为脚本写入回环的合成 v1 事件，**非真实平台评论、非 30 分钟混合场、非数字人场次**；推理模型在 256 输出上限下非确定（约 1/3–1/2 概率 `LLM_ANSWER_TRUNCATED`），无规则约束的自由回复会超 TTS 地板被 `WORKBENCH_ERROR_TRUNCATED` 拒播，`settle` trace 的 `event=` 是许可 id，`status` 与 UI 200 ms `v561_live_status` 并发偶发瞬时 `BUSY`，一次迭代运行出现 stop 后约 11 s 桥被重开（后续 5 次未复现、根因未定位）。仍缺：技能权限/撤权、人工例外超时、真实 LLM 的 `skip`/`clarify` 正向分支、真实平台 30 分钟混合场与数字人 2.3；总规格 4.2 与各实施包保持未勾、包保持活动；未改任何 Rust/TS 生产代码、契约、权限、`tests/v561/registry.yaml` 与 34 ACC。详见 `docs/reports/2026-12-28-v61-p3-llm-real.md`。提交 `51331c3`（`test(v61): add P3 real text-model chat evidence`，6 文件 +822 −13）已推送 `6a634f2..51331c3`；CI run `52242523965` 双平台 `completed/success`（Ubuntu `06:49:11Z→06:59:50Z`、Windows `06:49:12Z→07:17:02Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success），稀疏观测 `06:53:17Z→07:17:42Z`（`07:09:36Z` 匿名配额提示不判态）。

## 2026-12-28 V6.1 P3 私有彩排/策略试算真机证据（`v561_trial_*` 命令族 / 会话偏好修订 / 真机试听完播）

围绕总规格 4.2（验证人设、技能权限和策略试算，覆盖无 FAQ 聊天、业务缺依据、注入、撤权、迟到回复与人工例外超时）中此前所有真机脚本从未覆盖的私有彩排/试算命令族（`v561_trial_enter`/`v561_trial_status`/`v561_trial_control`/`v561_trial_semantic`），新增 `scripts/check-v561-p3-trial-real.mjs`（953 行）：真实宿主 `nai-v561-voice-workbench.exe` 隔离 `--data-root` 启动，经 WebView2 CDP 先发布 FAQ 草稿→发布（revision 1）并覆盖 `configure_conversation` 全部非法分支/缺修订/旧修订/合法修订，再进入试听（`epoch=1`）验证互斥矩阵、`ask`/`displayed` 固定练习目录的上下文绑定与澄清/转人工、`preview_faq`/`confirm_faq`/`speak`/`speak_faq` 经宿主自生 `--private-audition-control` 子进程的**真实 TTS 与设备完播**（protobuf `Event` 解码，`COMPLETED`、`playedSamples==samples`、`timing` 有值）、候选 30 s 失效与一次性消费、参与者跟进/陌生与空参与者 `FAQ_CLARIFY`、`v561_trial_semantic` 在隔离根无文本模型时 `LLM_NOT_CONFIGURED`、trial 内 HTTP 监听桥（`configure_address http://127.0.0.1:57661`、`POST /api/danmaku` 合成聊天）的 `bridge_preview` 精确 FAQ、30 s 复读 `BRIDGE_REPLY_RECENT`、30 s TTL 过期与已消费 `BRIDGE_COMMENT_STALE`、语义分支已消费、`mute`/`stop` 在 `RUNNING/PREPARING` 长句播放中取消（`CANCELLED/SOFTWARE_STOPPED`，`terminalMs=61/60`）且 trial 保持打开、`leave` 后收件清零与修订保持、第二次进入 `epoch=2` 上下文重置且旧 epoch `TRIAL_CLOSED`、退出后在线收件在已配置 HTTP 地址恢复 `listening=true, direct=false`。实跑 **`[p3-trial] ok checks=128 failed=0`**（2026-12-28T05:26:33.464Z→05:27:29.606Z，`elapsedMs=56142`；19 组：initial 3/faq 3/prefs 8/address 1/closed 2/enter 2/mutex 15/ask 19/preview 5/confirm 6/speak 5/speak_faq 3/followup 5/semantic 2/bridge 22/cancel 10/leave 5/second 10/final 2；前 2 次试跑只修脚本参数/期望，宿主未改一行）。关键读数：`v561_trial_enter`→1，旧/未来 epoch 与退出后均 `TRIAL_CLOSED`，首帧 `version=1, kind=IDLE, busy=false`；互斥 15 项（`start_voice`/`start`/`start_chat`/`preview`/`confirm`/`v561_live_begin_audio`→`TRIAL_ACTIVE`，`enable_smart`/`enable_auto_speak`→`BRIDGE_DISABLED`，`enable_auto_welcome`→`GIFT_AUTO_UNAVAILABLE`，`configure_address`→`BRIDGE_ADDRESS_ACTIVE`，`v561_live_begin_library`→`NARRATIVE_REFERENCE_UNAVAILABLE`，FAQ `publish`→`FAQ_PUBLISH_ACTIVE`，`status` 可用，`configure_conversation`→revision 2 / `configure_gifts`→gift revision 1）；`ask`/`displayed` 19 项（请求 0/重复/待确认阻塞→`BUSY`，`A款有什么规格？`→500 毫升，`displayed` 后跟进题沿用上下文，无上下文/陌生参与者澄清，未知转人工，空/1025 字/缺参→`TEXT_INVALID`，未知 request→`TRIAL_STALE`，未知 action→`ARGUMENTS_INVALID`）；**5 次真实完播**（preview 确认 41,163、speak 129,437、speak_faq 41,163、跟进种子 52,976、桥评论 41,163 样本，合计 305,902 样本≈12.75 s @24 kHz，全 `played==samples`、`requestSequence=1`、`configSelected=true`，阶段 `STARTING/STARTING→RUNNING/PREPARING→RUNNING/TTS_PCM_READY→RUNNING/PLAYING→COMPLETED/COMPLETED`）；trial 内 HTTP 桥精确 FAQ `{"source":"danmaku","decision":"exact_faq","revision":1}`、复读 `BRIDGE_REPLY_RECENT`、未知问题 `LLM_NOT_CONFIGURED` 后评论已消费、TTL 过期实测 31,528/30,901 ms 后 `BRIDGE_COMMENT_STALE`、停桥后 `BRIDGE_DISABLED`；`mute`/`stop` 取消后桥清空且 trial 仍可 `status`；`leave` 后偏好修订 2（persona `彩排中修改`）与礼物修订 1 保持，`start_voice` 恢复 `listening=true, direct=false`。**边界与差异**：载荷为脚本写入回环 HTTP 的合成 JSON，**非真实平台评论、非 30 分钟混合场**；隔离根无文本模型（`active=null, models={}`），语义仅验证真实宿主 `LLM_NOT_CONFIGURED`，未验证真实 LLM 无 FAQ 混答/业务缺依据/注入/迟到回复与人工例外超时；`ask`/`displayed` 为固定练习目录；未做数字人。如实记录宿主差异：① `EnableSmart`/`EnableAutoSpeak` 合并守卫在 trial 内返回 `BRIDGE_DISABLED`；② trial 内 `configure_conversation`/`configure_gifts` 无守卫仍可递增修订；③ `v561_live_begin_library` 先报 `NARRATIVE_REFERENCE_UNAVAILABLE` 掩盖 trial 守卫；④ `bridge_preview` 语义失败时评论已被消费；⑤ 第二次进入首帧仍是上一控制器终态 `CANCELLED/SOFTWARE_STOPPED`；⑥ 试听路径宿主 stderr 0 字节无 `voice-check` 行（无 panic）。未改任何 Rust/TS 生产代码、契约、命令、权限、前端、34 ACC 与 `tests/v561/registry.yaml`；`introduce-live-director` 2.2、`orchestrate-live-interaction` 2.2、`bind-director-to-avatar` 2.3 与总规格 4.1/4.2/4.3 等按整包验收保持未勾、实施包保持活动。门控：桌面串行 **171/0/6**（21.21s）、桌面 clippy 通过（2.71s）、host `--lib` 21/0（0.66s）、`tests/v561` **54/54**（16.17s）、schema **35/327 无漂移**、secrets **4088 文件 0 诊断**、OpenSpec **206/0**、registry 34 ACC 2/1/31 未改、`git diff --check` CLEAN；未改前端，双宿主走查/视口沿用 32/32、36/36。详见 [P3 私有彩排与策略试算真机证据](reports/2026-12-28-v61-p3-trial-real.md)。 提交 `487520a`（`test(v61): add P3 private-trial real-host evidence`，5 文件 +1114 −12）已推送 `0288567..487520a`；CI run `52232271870` 双平台 `completed/success`（Ubuntu `05:31:57Z→05:42:02Z`、Windows `05:31:57Z→06:06:07Z`，两个 job 各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `05:33:17Z→05:40:43Z` / Windows `05:34:06Z→05:54:18Z`；稀疏观测 `05:32:01Z→06:08:38Z`，`05:44:09/06:00:26` 两次匿名配额提示不判态，`06:08:38Z` 读到完成态、`06:08:50Z` 核对 jobs）。

## 2026-12-28 V6.1 P3 真实宿主 HTTP 入站与送礼记忆欢迎真机证据（`direct=false` 监听桥 / `remember_gifters`）

围绕总规格 4.1（I01–02）中订阅桥脚本未覆盖的路径，在真实桌面宿主上经 `configure_address` 把桥配到本机回环非 8796 端口（`http://127.0.0.1:51378`，`direct=false`、`caps=null` 的 HTTP 监听桥 `POST /api/danmaku`），新增 `scripts/check-v561-p3-bridge-http-real.mjs` 逐项验证请求级校验、聊天与 nai_v1 社交载荷（过滤/去重/范围/30 s 过期/16 总与 8 社交容量、`previous_activity` 聚合）、`remember_gifters` 开启→结算礼物→`workbench.chat.viewer_gift_memory`（SHA-256 哈希键、值=礼物 `occurred_at_ms`、原文无明文 room/uid/nick）→已记住送礼者优先且不合并欢迎→重启后记忆与优先欢迎复现，并实测同 UID 11 s 后再次进房被接受且可预览欢迎。实跑 **`[p3-http] ok checks=131 failed=0`**（2026-12-28T04:36:53Z→04:37:27Z，`elapsedMs=34407`；14 组：initial 4/address 3/start 4/http 1/protocol 11/chat 21/social 30/capacity 24/memory 8/priority 4/cooldown 3/merge 6/stop 1/restart 11；前 4 次试跑仅修脚本自身期望与收尾，宿主未改一行）。关键读数：11 项请求级校验均 400 `invalid`（含 `Origin`、`/api/events`、查询串、GET、类型错/缺类型、`Transfer-Encoding`、畸形 JSON、空体、声明 `Content-Length:20000` 超限、字段类型错）；合法聊天入列 7 条且行内无 `uid`、**无 `display`**，`stream_stats` 全程全 0、不写 `danmaku-bridge.log`；社交 14 项 `filtered`、3 项 `stale`、未知字段整包 400、跨房 `scope_mismatch`、`gift_value>1e8` 被丢弃、8 社交 + 8 聊天 = 16 待审、第 9 社交与第 17 聊天及满队问句均 `full`（无问句驱逐）；`remember_gifters=true`/填充致谢策略修订均 0→1，开记忆前无 settings 行，结算礼物落库 1 个 64 位 hex 键；优先对采样 `[received,received]→[speaking,received]→[welcomed,received]` 后两者均 `welcomed`、两次完播（事件 29/30），普通对合并一次完播（事件 32），礼物行保持 `received`；L2 重启后地址/偏好/修订/记忆保持，优先对复现（事件 1/2）；stderr L1 6 行/L2 4 行共 5 次完播 `played==samples`（L1 155,611 样本≈6.48 s、L2 116,253 样本≈4.84 s @24 kHz），0 panic。**边界与差异**：载荷为合成 JSON，**非真实平台评论、非 30 分钟混合场**；宿主 HTTP 路由为 `/api/danmaku`（`/api/events` 返回 400，与 ACC-V561-LIVE-03 文字不一致，未改 ACC/registry）；宿主**无 10 分钟欢迎冷却**（同 UID 11 s 后再进房被接受并可预览欢迎），`remember_gifters` 仅 `direct=false` 路径生效；HTTP 行不带 `display`；未改任何 Rust/TS 生产代码、契约、命令、权限、前端与 34 ACC，`introduce-live-director` 2.2、`orchestrate-live-interaction` 2.2 与总规格 4.1/4.2 保持未勾、实施包保持活动。详见 `docs/reports/2026-12-28-v61-p3-bridge-http-real.md`。提交 `ed08c91`（6 文件 +1023 −13）已推送 `d8b5027..ed08c91`；CI run `52226093712` 双平台 `completed/success`（Ubuntu `04:42:20Z→04:51:32Z`、Windows `04:42:21Z→05:06:08Z`，各 22 步 `BAD []`，step 12 双平台 success：Ubuntu `04:43:50Z→04:50:21Z` / Windows `04:43:49Z→04:58:29Z`；稀疏观测 `04:46:48Z→05:07:06Z` 含 `04:42:34/04:54:55` 两次配额提示不判态）；docs 回填提交与单次观测见报告 §7。

## 2026-12-28 V6.1 P3 真实弹幕桥订阅链与实时互动真机证据（本机 TCP v1 事件注入）

围绕 `introduce-live-director` 2.2、`orchestrate-live-interaction` 2.2 与总规格 4.1/4.2，在真实桌面宿主（`nai-v561-voice-workbench.exe`，隔离 `--data-root`，默认地址 `http://127.0.0.1:8796` 走订阅模式 `direct=true`、`caps=STREAM_CAPS`、`allow_social/show_direct_comments=true`，无 LLM/无数字人）上跑通真实 `v561_danmaku_bridge` 订阅链：因本机无 danmaku 采集器（8796 无监听），新增 `scripts/check-v561-p3-bridge-real.mjs` 在 `127.0.0.1` 自建 TCP v1 事件源并经既有 `NAI_DANMAKU_EVENT_PORT_FILE` 端口文件契约接入（端口选在 8796..8806 扫描窗口外，新连接首行发合法 `LiveStatus` 问候帧以获得 `adopt_stream` 采纳），其余全部走真实宿主 `v561_live_inbox`/`v561_live_safety`/`v561_live_stop`/`v561_confirmed_faq_catalog`。实跑 **`[p3-bridge] ok checks=170 failed=0`**（`2026-12-28T03:26:07Z→03:27:11Z`，`elapsedMs=64140`，17 组：initial 7/faq 4/start 1/bridge 10/matrix 34/queue 7/reconnect 9/manual 12/policy 11/auto 13/generation 5/portshift 6/mute 9/mixed 5/smart 17/takeover 7/displace 7/stop 6；前两次试跑仅修脚本期望，宿主未改一行）。读数：事件源 `s1=58618`（2 连接/44 行/8,232 B）、`s2=63503`（1 连接/28 行/5,421 B），端口文件 `58618→63503`；桥日志 7 行（`start: base_port=8796 port_file=Some(…)`、`connected port 58618`×2、`connected port 63503`、三条 `disconnected` 含 `lines/parsed/parse_errors/duplicate_ids/stale_generation/raw_gifts/settled_gifts/dropped`）；信封矩阵 18 行（17 可解析 + 1 非法 JSON）→ `lines+17/parsed+15/parse_errors+3/duplicate_ids+1/viewer_duplicate+2/raw_gifts+1/settled_gifts+1/filtered+1/repeated_chat+1/live_updates+1`、13 行入列（聊天入队、快手 `filtered` 仅展示、`chat_repeat` 仅展示行、raw 礼物仅展示 vs settled 待审、关注/进房按 uid 去重、点赞合并行、订阅仅展示、`LiveStatus` 更新房间）；队列满 16 后 `chat_full`（`dropped_chat+1`）与问句驱逐 `chat_displaced`（`displaced_chat+1`、`dropped=0`、16 填充行仍在列表）；断线重连采样到 `stream_reconnecting=true`、`pending`/`seen` 清空后同内容同 UID 新 id 重新入队（`repeated_chat` 不增）；手动 `preview_welcome`/`preview_gift`+`confirm` 经导演单一许可完播 `welcomed`/`thanked`（手动无 `review_window` 故 `last_timing=null`）；`configure_gifts`/`configure_conversation` 修订 `0→1` 且缺/旧修订与非法内容分别 `POLICY_REVISION_REQUIRED`/`STALE`/`GIFT_POLICY_INVALID`/`CONVERSATION_PREFS_INVALID`；自动欢迎/关注/合并礼物/点赞经时钟窗口各完成真实出声（两行同时 `thanked`、`settled_gifts+2`）；`generation 1→2` 撤销旧社交待审行（`expired`）并拒旧代次消息（`stale_generation+1`）；改写端口文件后桥重连新端口；`mute`/`takeover` 在飞打断（`playback_stopped`、`voice={completed:false,code:"SOFTWARE_STOPPED"}`）并阻断后续许可（`confirm`→`BUSY`），`start_mixed` 保留安全标志、`enable_smart` 清除并重武装；智能审核经 `advance_smart_review`/`dispatch_review` 自动许可产出 `answered`（FAQ `今晚有夜航故事。`，`ReplyTiming event 39: pending_ms=761 review_ms=0 queue_ms=1 tts_pcm_ms=523 device_ms=1092 terminal_ms=2818`）与 `model_fallback`（`LLM_NOT_CONFIGURED` → `stage_llm_fallback` 默认拒答语 `这个话题不方便回应，我们聊点别的。`，`event 41: pending_ms=1782 review_ms=8 queue_ms=5034 tts_pcm_ms=587 device_ms=1511 terminal_ms=4296`）、屏蔽词 `rule_blocked` 不出声；`v561_live_stop` 关闭桥（`stream_port=null`、列表清空、事件源对端关闭）并使导演 epoch `3→4`（停后 `mute` 回执 `epoch=4`）。stderr 跟踪 20 行：8 次完播 `played==samples`（667,358 样本≈27.81 s @24 kHz）、2 次撤权打断、2 条 `stages=ReplyTiming`、无 `NAI_STREAM_*`/panic。**边界**：事件为脚本写入回环 TCP 的合成 v1 信封，**非真实平台评论、非 30 分钟真实混合场**；未覆盖 `remember_gifters` 10 分钟冷却（`refresh_gift_memory` 仅 `direct=false` HTTP 入站桥生效）、HTTP `/api/events` 入站（ACC-V561-LIVE-03 的 `simulated` 环境）、数字人与真实文本模型。本轮未改生产代码/适配器/契约/命令/权限/前端/34 ACC 与 `tests/v561/registry.yaml`；`introduce-live-director` 2.2、`orchestrate-live-interaction` 2.2 与总规格 4.1/4.2/4.3 均按整包验收保持未勾，实施包保持活动。门控：桌面串行 **171/0/6**（20.73s）、桌面 clippy 通过（`Finished dev` 2.42s）、host `--lib` 21/0（0.66s）、`tests/v561` **54/54**（13.85s）、schema **35/327 无漂移**（35 capabilities：3 frozen / 32 draft）、secrets **4084 文件 0 诊断**、OpenSpec **206/0**、registry 34 ACC 2/1/31 未改、`git diff --check` CLEAN；未改前端，双宿主走查/视口沿用 32/32、36/36。详见 [P3 真实弹幕桥与实时互动真机证据](reports/2026-12-28-v61-p3-bridge-real.md)；§4 的 4.1/4.2 待操作员项与实施包 `introduce-live-director`/`orchestrate-live-interaction` 已加注本轮本机合成注入证据与边界。提交 `79ad1c7`（`test(v61): add P3 real-host danmaku-bridge subscription and interaction evidence`，2 文件 +1264 −0）已推送 `5591df5..79ad1c7`；CI run `52217717471` 双平台 `completed/success`（Ubuntu `03:33:29Z→03:44:30Z`、Windows `03:33:29Z→04:07:00Z`，两个 job 各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `03:34:55Z→03:43:03Z` / Windows `03:35:30Z→03:55:26Z`；稀疏观测 `03:33:32Z→04:07:53Z`，`03:47:34/03:55:41` 两次匿名配额提示不判态，`04:07:53Z` 读到完成态、`04:08:21Z` 核对 jobs）。

## 2026-12-28 V6.1 P8 3.1 真机 10 分钟基线（纯语音链，系统指标读数）

按 `qualify-autonomous-live` 3.1 的第 1 步在本机执行真机 10 分钟（600 秒）纯语音连续基线场（真实桌面宿主 `nai-v561-voice-workbench.exe` + 本机 audiocpp CosyVoice3 CUDA + 默认输出设备 + 授权 4 文件 80 句固定文本库；隔离 `--data-root`，无弹幕/无 LLM（隔离根 `v561_semantic_settings read` 返回 `active=null`、`models={}`）/无数字人；`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox`、`NAI_TRACE_VOICE=1`）：新增 `scripts/check-v561-p8-baseline.mjs`（从 P2 soak 扩展：1s 采样 inbox/catalog、5s `tasklist` 进程内存 + `nvidia-smi` VRAM/利用率/温度/功耗 + 系统可用内存，`--analyze` 离线复算，停止后两次回读防复活），45 秒/35 秒冒烟 `ok` 后正式场 `[p8-baseline] ok` — `elapsed_ms=600005`、`samples=582`、`sys_samples=118`、`history_delta=83`、`settle_events=83`（全 `Complete/Complete`）、`device_completed_samples=40`、`cursor_mismatch_samples=0`、`problems=[]`。读数：构建 `gitHead=eda2ebc`（`gitDirty=true, dirtyFiles=1` 仅新增脚本未跟踪）、exe SHA-256 `1eab91363735f27e00a5375b4b45efccc2cdb52560cb2150c6c566c347ca37e8`（debug 37,844,992 B，mtime 2026-12-28T00:56:15Z）、`rustc 1.96.0`；环境 Windows 11 家庭版 10.0.26300、RTX 5090 Laptop GPU 24463 MB/驱动 617.71、Ultra 9 275HX 24 逻辑核、32175 MB RAM、WebView2 Edg/159.0.4402.78、TTS 健康 `{status:ok,backend:cuda,models:1}`；延迟分位（83 条 settle，24000 样本/秒）：首声估计 2744 ms（首次完成 10,764 ms）、单句音频 p50 4633/p95 8225.1/p99 11827.8 ms（累计 408,532 ms）、相邻句周期 p50 6691/p95 11191/p99 14910 ms、句间估计静默 p50 2253.3/p95 3171.3/p99 3397.1 ms（`间隔 − 下一句音频` 口径；V5.6.1 已备 ≤300 ms 预算不作达标宣称）；队列峰值 `queued_reviews=0`、`comments=0`、`review_queue_full=0`、`narration.position` 峰 20（无弹幕/无评论注入）；内存峰值 宿主 `nai-*` 104.8 MB（+瞬态 `--private-audition-control` 同名子进程）/WebView2 1095.5 MB/WSL 合计 8504.9 MB，系统可用内存最小 3302 MB；显存播放前 2204 → 峰 2362 MB（+158 MB，9.66% of 24463），GPU 温度峰 68 °C、功耗峰 117.61 W；音画偏差**未测**（未启动数字人视频管线，`ACC-V561-HEAD-01` 受 SETUP-01 内存缺口未测；无 `PIPE-01` 读数）；费用 ¥0（`llm_calls=0`，纯本地 TTS/文本库）；失败 0（采样无 failure/absent/story/未授权/游标错位/重复/回退，stderr 0 条 `NAI_STREAM`/panic/其他，停止后 `narration=null`、`code=SOFTWARE_STOPPED`、`history` 83→83，最终断点 `8e00be… round=2 sentence_index=3 pending=true unknown=false`）。选材 round 1 四内容各 20 句、round 2 `8e00be…` 前缀（已提交 3 句），`max_history_step=1`、80 个不同 `last_played_sample` 42,327–283,868、`unauthorizedSamples=0`。本轮未改生产代码/适配器/契约/命令/权限/前端/34 ACC 与 `registry.yaml`；`qualify-autonomous-live` 3.1 其余三步（30 分钟混合、2 小时干预、4–8 小时长稳）与 3.2/3.3 仍待操作员，3.1 保持未勾、实施包保持活动；总规格 9.2/9.3 按整包验收保持未勾，34 ACC 仍 2 passed / 1 blocked / 31 pending。门控：桌面串行 **171/0/6**（22.04s）、桌面 clippy 通过（增量 2.47s）、host `--lib` 21/0（0.66s）、`tests/v561` 54/54（3.55s）、schema 35/327 无漂移、secrets **4081 文件 0 诊断**、OpenSpec 206/0、registry 34 ACC 2/1/31 未改、`git diff --check` CLEAN；未改前端，双宿主走查/视口沿用 32/32、36/36。详见 [P8 10 分钟基线](reports/2026-12-28-v61-p8-baseline.md)；§4 总规格待操作员清单 9.2 与实施包 `qualify-autonomous-live` 已加注 10 分钟基线证据。提交 `d5a565a`（`test(v61): add P8 3.1 baseline runner and record 10-minute baseline`，6 文件 +1132 −13）已推送 `eda2ebc..d5a565a`；CI run `52206994425` 双平台 `completed/success`（Ubuntu `02:06:34Z→02:17:26Z`、Windows `02:06:35Z→02:31:50Z`，两个 job 各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `02:07:56Z→02:16:01Z` / Windows `02:08:15Z→02:23:21Z`；稀疏观测 `02:06:37Z→02:43:01Z`，`02:34/02:38` 两次匿名配额提示不判态，`02:43:01Z` 读到完成态并核对 jobs）。

## 2026-12-28 V6.1 P4 故事技能真机举证：真实大纲/投票状态机闭环，段落生成被推理模型 1024 token 上限阻塞

在真实桌面宿主上对 `add-storytelling-skill` 做真机举证（隔离 `--data-root`，`--smoke` 初始化后仅播种默认根 `workbench.text_models` 453 B，`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox`，3 次启动/3 次真实 `taskkill /T /F`（前两次后重启回读））：新增 `scripts/check-v561-p4-story-real.mjs`，实跑 **`[p4] ok 103 checks; paragraph stage blocked: STORY_QUOTA_EXHAUSTED`**（约 31 秒）。真实模型：`start-topic` 大纲 7 条（3255 ms）、两次 `propose-prompt` 大纲 7/8 条（4989/3001 ms）均成功；`generate-paragraph` 真实调用 4974 ms 后返回 `STORY_QUOTA_EXHAUSTED`（`in_flight=0`、段落 0、`history_len=0`、`last_failure` 记录），调试跟踪为 `STORY_LLM max_tokens=1024 error=RESPONSE_TRUNCATED in_tokens=452 out_tokens=1024 usage_known=true text_len=0`，而同一运行的 3 次大纲调用在同一 1024 上限下分别 `out_tokens=447/583/211`、`text_len=359/548/242`——阻断根因是已激活推理模型 `agnes-2.5-flash` 的思考耗尽适配器/配置允许的 1024 输出上限（前序原始响应 `finish_reason=length`、`content=""`、`reasoning_content` 2825 字符、`reasoning_tokens=1024/text_tokens=0`），非故事状态机缺陷。真实状态机闭环：`set-config` 非法拒绝/默认接受；`propose-prompt` 建未激活候选不抢播；投票窗口非法/缺失身份/未知分支/未截止提前结算/截止后投票/旧分支全部拒绝并给出对应 `STORY_*`；同身份改票仅计最后一票且票无金额字段；`resolve-vote` 采纳 `b-1-2`（`adopted:b-1-2`、version 1→2、旧分支撤销且旧预取/开播/提交 `STORY_STALE_BRANCH`），平票 `kept:tie`、投活跃 `kept:already_active`、无有效票 `kept:no_valid_votes`；`fallback` 三态（`authorized_fallback`/`end_gracefully`/`STORY_FAILURE_UNCLASSIFIED`）；`rollback` 恢复上一快照后二次 `STORY_NO_ROLLBACK`；`revoke-active` 后无活跃分支、版本 3、分支全撤销、关闭态 `STORY_NOT_STARTED`；强杀重启后 `status` 逐字段保持（`b-1-1`/`b-1-2`/`b-2-3`、`vote_round=6`、`last_failure`、`history_len=0`；sqlite `revision=22`、`previous=null`、≤180 KB）；故事操作前后 `v561_memory status` 与 `v561_confirmed_faq_catalog read` 均零值且逐字段不变，设置表只新增 `workbench.story_skill`。真机验证修复 1 处宿主提示词与既有闸门脱节缺陷：原段落提示词「3–8 句 × 48–128 字」（144–1024 字 = 9–64 秒）与故事模块默认闸门 320–640 字（20–40 秒、单句 3–8 秒 = 33–128 字）冲突，抽出 `story_paragraph_prompt()` 固定 5 句 × 64–72 字（320–360 字 = 20–25 秒，必在闸门内），未放宽任何闸门常量/断言，新增 `story_prompt_tests::story_paragraph_prompt_range_is_accepted_by_default_gate`（5×64/5×72 字直喂 `StorySkill` 通过，时长 20/25）。另保留 `#[cfg(debug_assertions)]` + `NAI_TRACE_STORY=1` 门控诊断 1 行（`v561_faq/semantic.rs`，不参与发布行为），未改 `adapters/llm-openai` 上限/配置校验/契约。门控：桌面串行 **171 passed / 0 failed / 6 ignored**（19.94s，新增 1 条）、桌面 clippy 通过（17.29s）、host `--lib` **21/0**（0.66s）、`tests/v561` **54/54**（3.32s）、schema **35/327 无漂移**、secrets **4079 文件 0 诊断**、OpenSpec **206/0**、registry 34 ACC 2/1/31 未改、`git diff --check` CLEAN；未改前端，双宿主走查/视口沿用 32/32、36/36。脚本已含段落生成成功后的完整 2.3/2.4 分支（预取→`play-paragraph`→`narration.story/total/position`→播报期间 `v561_live_begin_audio` 返回 `LIVE_VOICE_ACTIVE`→末句后历史逐句提交、`narration=null`），但本轮未观测到真实段落/真实故事播报与设备 `Complete` 自动提交：**2.3/2.4 保持未勾、实施包保持活动未归档，总规格 5.1/5.2 按整包验收保持未勾**；解除阻塞需另行授权放宽输出上限（改适配器 `OutputLimit`/配置校验/schema/测试）或改配非推理模型，再重跑脚本。详见 [P4 故事技能真机举证](reports/2026-12-28-v61-p4-story-real.md)。提交 `f1578dd`（10 文件 +1039 −17）已推送 `0b944d8..f1578dd`；CI run `52199377598` 双平台 `completed/success`（Ubuntu `01:03:27Z→01:12:35Z`、Windows `01:03:27Z→01:37:56Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `01:04:57Z→01:11:30Z` / Windows `01:05:35Z→01:25:54Z`；稀疏观测 `01:03:24Z→01:40:04Z`，01:27:55Z 与 01:35:59Z 两次匿名配额提示不判态，01:40:01Z 读到完成态），报告 §5 与工程档案 §6 已回填。

## 2026-12-27 V6.1 P2 3.2 真机连续 30 分钟纯语音场与宿主缺陷修复

按总规格 P2 3.2 在本机执行真机连续 30 分钟无弹幕纯语音场（真实 `nai-v561-voice-workbench.exe` + 本机 audiocpp CosyVoice3 + 真实默认输出设备 + 授权 4 文件 80 句文本库），期间定位并修复 4 处阻塞宿主缺陷（不改命令名/权限/protobuf/OpenSpec/34 ACC）：`begin_narration` 改为先执行 `StartVoice`/`StartChat`/`StartMixed` 与 `EnableSmart`/`EnableAutoSpeak` 再在锁内复核并安装 narration/候选（空会话 `StartVoice` 重开收件会清掉刚装状态）；`Controller::status()` 先读 `busy` 再克隆缓存视图（避免旧 running 视图配 `busy=false` 被导演误判 `Partial`）；`v561_voice_workbench.rs` 新增 `mark_program_pending` 每句写 pending 断点且保留候选（原 `pending_candidate.take()` 只覆盖首句，第 2 句起 `commit_sentence` 因无 pending 报 `NARRATIVE_UNKNOWN_POSITION`），`NarrationSource::Program` 无候选返回 `NARRATIVE_PENDING_COMMIT`，内容末句提交后由 `next_program_candidate` 换候选；`apps/workbench-desktop/Cargo.toml` 追加与根一致的 `[profile.dev.package.sha2] opt-level = 2` 与 `[profile.dev.package.nai-media-core] opt-level = 2`（桌面包被根 workspace exclude，debug 版持锁 SHA-256 2–6ms 超出设备线程 4ms 取锁预算导致 `AUDIO_PLAYBACK_IO_FAILED`；未放宽时限/断言，临时诊断全部回退，仅保留 `#[cfg(debug_assertions)]` 的 settle trace）。新增 `scripts/check-v561-p2-soak.mjs`（真机起宿主、隔离数据根、授权固定文本库、1s 采样收件/目录、停止落盘 `soak.json`/`samples.jsonl`；`--analyze` 离线复算；轮次顺序按未满轮前缀规则；授权采样 `references` 非空且 `status=null` 判定）。验证：60 秒/90 秒冒烟 `ok`（6/8 句提交，settle 全 Complete，0 条 `NAI_STREAM`）；1800 秒正式场 `[soak] ok` — `elapsed_ms=1800005`、`samples=1735`、`history_delta=196`、`final_round=3`、`rounds_observed=3`、`distinct_contents=4`、`max_history_step=1`、`device_completed_samples=115`、`cursor_mismatch_samples=0`、`unauthorizedSamples=0`、`failureSamples=0`、`problems=[]`；选材序列 `1:8e00be>81ee9c>804455>b5fb8a / 2:同 / 3:8e00be>81ee9c`（第 3 轮为未满轮前缀），196 次历史提交累计 22,854,544 播放样本（单句 42,327–283,868，80 个不同值），`exe.stderr.log` 196 条 settle 全 `state=Complete settled=Complete`、0 条 `NAI_STREAM` 诊断，最终断点 `81ee9c/round3/index16/pending=true/unknown=false`（停止时在途未完成句，非 unknown）。门控：桌面串行 **169 passed / 0 failed / 6 ignored**（新增 `each_program_sentence_marks_pending_and_keeps_its_candidate`、`program_sentence_without_candidate_refuses_to_start_uncommittable`）、host `--lib` **21 passed / 0 failed**（新增 `cached_terminal_view_reports_busy_until_the_flag_is_published`；`tests/engine.rs` 需 `NAI_WORKBENCH_ENGINE`）、desktop/host clippy 通过、`schema --check` 35 capabilities/327 messages 无漂移、secrets 4070 文件 0 诊断、OpenSpec **205/0**、`tests/v561` 54/54、双宿主走查 32/32、双宿主视口 36/36（90/90 断言）、34 ACC **2/1/31 未改**、`git diff --check` CLEAN；本机 `cargo xtask check --profile workbench` 仍停在 symlink 特权用例。详见 [P2 3.2 真机连续场](reports/2026-12-27-v61-p2-soak.md)。总规格 `implement-v61-night-studio/tasks.md` 按整包验收保持未勾（3.2 证据登记在 runbook §4，剩余操作员清单已移除 3.2）；其余实施包与 34 ACC 不变。提交 `9e4ca96`（10 文件 +994 −32）已推送 `0c4e54f..9e4ca96`；CI run `52122095958` 双平台 `completed/success`（Ubuntu `14:22:20Z→14:31:10Z`、Windows `14:22:20Z→14:49:16Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `14:23:47Z→14:30:06Z` / Windows `14:24:11Z→14:40:00Z`；稀疏观测 `14:22:32Z→15:07:26Z`，完成态两次读到 `14:59:08Z`/`15:07:21Z`，3 次配额提示与 1 次解析失败不判态）。

## 2026-12-27 V6.1 P5 实施包真机验证与归档（`persist-story-and-viewer-memory`）

完成 P5 实施包唯一未勾项 2.3：新增 `scripts/check-v561-p5-memory-real.mjs`，在真实桌面宿主（`nai-v561-voice-workbench.exe`、隔离 `--data-root`、WebView2/Tauri invoke）上驱动 `v561_memory` 与 `v561_playback_checkpoint_command`，并以 `taskkill /T /F` 真实强杀并重启 6 次：**`[p5] ok 110 checks`**（约 20s，`target-windows/tmp/v61-p5-memory-real/`）。I03 验证：七域初始状态、同名异人（同房内不同 UID 的「阿甲」互不可见）、同 UID 跨房不串用、无 UID 仅临时上下文且观众域拒绝、范围过滤与摘要仅 program/persona、已播事实计数不变、`Partial`/`Unknown` 续讲游标被拒且仅 `Complete` 提交、纠错 version 1→2 与旧代次预取失效、遗忘墓碑/再忘 `MEMORY_NOT_FOUND`、过期条目查询隐藏与 `purge-expired` 清理（`tombstone_count=2`、`prefetch_epoch=12`、`resume` 不变）、跨进程重启后 5 条目/2 墓碑/1 已播事实/游标逐字段保持。D03 验证：四类崩溃点真实强杀后重启——待合成与合成未播均清退（`restart-before-first-sample`，不产生 Partial/Unknown/提交），首采样后置 `Partial`（`last_played_sample=1200`、取消预取、旧 epoch 采样与迟到回执 `CHECKPOINT_STALE_EPOCH`），末采样后提交前置 `Unknown`，经 `explicit-complete-after-verification(4800)` 提交一次（`committed_tx_count=1`、再次处置 `CHECKPOINT_STATE_CONFLICT`、重复 `device-complete` 幂等）、第二个 Unknown 经 `explicit-discard` 留痕不提交、正常任务重复回执不重复提交（`committed_tx_count=2`、epoch 2 `CHECKPOINT_STALE_EPOCH`）、`restart_epoch=5`；未改生产代码与 34 ACC。门控：桌面串行 **169/0/6**、host `--lib` **21/0**、桌面 clippy 通过、`tests/v561` **54/54**、schema **35/327 无漂移**、secrets **4072 文件 0 诊断**、OpenSpec 205/0（归档后修 Purpose 复验）、registry 34 ACC 2/1/31 未改、`git diff --check` CLEAN；双宿主走查/视口沿用本轮前序 32/32、36/36（未改前端/Rust）。已勾任务 2.3 并归档为 `openspec/changes/archive/2026-12-27-persist-story-and-viewer-memory/`，主规格 `openspec/specs/seven-domain-memory/spec.md`（Purpose 已补写，3 需求）。详见 [P5 真机记忆与归档记录](reports/2026-12-27-v61-p5-memory-real.md)。总规格 6.1/6.2 证据已登记 runbook §4 但按整包验收保持未勾；其余 6 个实施包与 34 ACC 不变。提交 `553018a`（12 文件 +828 −15，4 项 rename）已推送 `62859ab..553018a`；CI run `52132305387` 双平台 `completed/success`（Ubuntu `15:45:01Z→15:52:35Z`、Windows `15:45:03Z→16:13:05Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」success：Ubuntu `15:45:58Z→15:51:39Z` / Windows `15:46:57Z→16:03:34Z`；稀疏观测 `15:45:11Z→16:21:47Z`，完成态三次读到 `16:13:34Z`/`16:17:39Z`/`16:21:43Z`，无配额提示）。

## 2026-12-27 V6.1 P6 实施包真机验证与归档（`add-unattended-safety`）

完成 P6 实施包唯一未勾项 2.3（S01 无人值守五类故障/硬截止/租约/恢复重检真实宿主静音延迟 + S02 复盘证据/追踪/脱敏/费用/回滚演习），并归档实施包：新增 `scripts/check-v561-p6-safety-evidence-real.mjs`，起真实桌面宿主（`nai-v561-voice-workbench.exe`、隔离 `--data-root`、`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox`、WebView2 CDP + `window.__TAURI__.core.invoke`），以宿主真实墙钟计时，阶段间 `taskkill /PID /T /F` 强杀后重启同数据根（`l1-safety-evidence`/`l2-restart-rollback`/`l3-final-persistence` 共 3 次启动）；**`[p6] ok 346 checks`**（2026-12-27T16:40:05Z→16:40:35Z，`target-windows/tmp/v61-p6-safety-real/`，`result.json` + `data/nai.db` 106496 B）。S01：五项预检（clock/route/authorized/content/call-cap）逐项拒绝且不留下半就绪会话/输出、7 项非法 `begin` 拒绝、会话 `p6-faults` 五类故障注入（`clock-stopped`/`model-hung`/`database-locked`/`media-lost`/`no-response`）在 `fault_grace_ms=300` 到期后下一次 `tick` 静音，实测延迟 250/265/248/247/242 ms，静音后 `arm` 拒 `SAFETY_RECOVERY_REQUIRED`、旧 epoch `SAFETY_EPOCH_MISMATCH`、缺项 `SAFETY_AUTHORIZATION_REQUIRED`，全项恢复核验 `verified` 仍静音、`tick` 不自动出声、显式 `arm` 递增 epoch（会话末 epoch 12）；人工例外超时 `end`（`no-response-end` 延迟 331 ms，`lifecycle=ended`）与 `skip`（保持 armed）、结束后 `tick/arm/spend-call` 均 `SAFETY_SESSION_ENDED`；硬截止 900 ms 到期 `tick` 记 `hard-deadline` 静音延迟 439 ms，事后所有动作 `SAFETY_HARD_DEADLINE_REACHED`；租约 400 ms 心跳续期不增 epoch、到期静音 301 ms、过期心跳 `SAFETY_LEASE_EXPIRED` 且静音 297 ms；未授权 `batch` `SAFETY_BATCH_NOT_AUTHORIZED`、付费重试 `SAFETY_PAID_RETRY_FORBIDDEN`、上限 2 第三次 `SAFETY_BUDGET_EXHAUSTED` 且 `fallback` 只记一次、`finish-call` 完成 120000/失败未知分别计数、重复/未知/`pending` 拒绝；授权批量 + `end` 出口 `budget-exhausted-end` latency 0；会话 `p6-persisted`（lease 900、grace 400、cap 3）武装态被强杀，重启后状态/epoch/calls 原样恢复、`lease_expires_at_ms < 重启时刻`，首个 `tick` 静音 `media-lease-expired` 4714 ms，恢复武装后再注入 `model-hung` 静音 249 ms，第二次强杀重启后再次过期租约静音 2547 ms，最终 `running/armed`、`lease_epoch=30`、3 条静音、`calls_used=2`、`calls_unknown_cost=1`。S02：`ev-p6-1`（策略版本 7）13 事件/4 请求（`req-1`..`req-4`），五层闭世界仅 `simulated,local` 确认（obs/platform/audience 全零），`req-1` 阶段链 received→returned 设备采样 115200、`req-2` failed at sampled、`req-3` pending decided、未知请求报错，4 笔调用（完成 2/失败 2）费用 `mixed` 显示「已知 ¥1.450000 + 2 笔未知」且未知从不折算为零；加盐脱敏导出 `uid:<16hex>`/`nick:<16hex>`/`[redacted:6chars]`，导出文本不含原始身份与正文，换盐变化、跨重启稳定，无 `request_id` 时 `trace:null`，终止原因 `operator-stop` 后拒绝写入，两次重启保持。回滚演习：`v561_memory` 初始空状态回滚 `MEMORY_NO_PREVIOUS`；提交 `base`/`added`/已播事实/`scratch` 后 `rollback` 撤销 `scratch`、保留 2 条目与已播事实、epoch 回到提交前（3→2），S01/S02 不受影响；再追加已播事实并两次强杀重启后条目 2/已播事实 2/epoch 2 保持、跨重启回滚成功且 `scratch` 不复活。真机验证发现并修复两处纯单测覆盖不到的宿主缺陷（未改存储守卫、命令名、权限、前端与 34 ACC）：`v561_unattended_safety.rs` 预检键 `authorization` 被存储 `validate_no_plaintext_secrets`/`is_sensitive_key` 判为明文密钥致真实宿主 S01 写入全失败（且被 `let call_id = result?; save?;` 顺序掩盖）→ 改键 `authorized`（`item_passed`/`blocker_code` 同步，阻断码仍 `SAFETY_AUTHORIZATION_REQUIRED`）；`v561_seven_domain_memory.rs` 的 `previous` 仅内存且宿主每命令重开实例、`commit` 把提交后快照存 `previous` 致 `rollback` 恒 `MEMORY_NO_PREVIOUS` → `Persisted` 增可选 `previous`（`serde default`/`skip_serializing_if`，旧状态兼容）、`open` 恢复、`commit` 以上次已持久化快照为回滚目标并随状态保存，新增单测 `persisted_rollback_restores_previous_commit_and_keeps_facts_across_reopen`（七域记忆 8/8）。门控：桌面串行 **170 passed / 0 failed / 6 ignored**（22.02s）、桌面 clippy 通过（16.04s）、host `--lib` **21/0**（0.67s）、`tests/v561` **54/54**（4.81s）、schema **35/327 无漂移**、secrets **4075 文件 0 诊断**、OpenSpec **206/0**（归档新增两个主规格并手写 Purpose）、registry 34 ACC 2/1/31 未改、`git diff --check` CLEAN；未改前端与命令契约，双宿主走查/视口沿用 32/32、36/36；本机 `cargo xtask check --profile workbench` 仍受 symlink 特权限制（沿用 CI step 12 读数）。已勾任务 2.3 并归档为 `openspec/changes/archive/2026-12-28-add-unattended-safety/`（UTC 2026-12-27T16:40Z，本地 2026-12-28），主规格 `openspec/specs/unattended-safety/spec.md` 与 `openspec/specs/session-evidence-review/spec.md`。详见 [P6 真机无人值守与复盘证据](reports/2026-12-27-v61-p6-unattended-real.md)。总规格 7.1/7.2 证据已登记 runbook §4 但按整包验收保持未勾；其余 5 个实施包与 34 ACC 不变。提交 `e54dc00`（16 文件 +1471 −20，含 4 项 R100 + 1 项 R050 rename）已推送 `7bd5234..e54dc00`；CI run `52139994537` 双平台 `completed/success`（Ubuntu `16:47:01Z→16:56:10Z`、Windows `16:47:03Z→17:15:58Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」success：Ubuntu `16:48:19Z→16:54:59Z` / Windows `16:49:01Z→17:05:44Z`；稀疏观测 `16:47:02Z→17:16:29Z`，17:16:27Z 读到完成态，无配额提示）；报告 §6、工程档案 §6 已回填。

## 2026-12-27 工程档案同步：`project-engineering-file.md` 更新至 12-27 收尾状态

把停在 2026-12-26 的 `project-engineering-file.md` 同步到 12-27 收尾：补充夜航 UI 重构（`ui/night/` 深色 6 入口 16 页、旧两页退役、统一未保存离开守卫）、`add-narrative-library` 归档与 P3–P7 实施包已勾/待真机状态、策略修订/试算/设备电平/任务分配与系统设置 ADR、接口约定（`expectedRevision` 与 `POLICY_REVISION_*`、`output_peak_q16`/`output_rms_q16` 与 `ProgressPump`、`v561_*_settings read` 的 `BUSY` 顺序重试、试算镜像边界）、验证基线（`tests/v561` 54/54、双宿主走查 32/32、视口 36/36（90/90 断言）、桌面串行 167/0/6、功能提交 `d142985` CI run `52102940469` 双平台 success）、已知风险（symlink 特权、内存、真机场次、试算镜像同步、rustfmt 0 字节、WebView2 参数与重编 exe）与待办（操作员真机证据、7 个活动包归档、实机截图、34 ACC 2/1/31）。不勾任何 OpenSpec 任务、不改 34 ACC、不改 `tests/v561/registry.yaml`，不宣称真机验收。提交 `a69843d`（`docs: sync project engineering file to 2026-12-27 closeout`，3 文件 +67 −21）已推送 `353248e..a69843d`；CI run `52108039544`（head `a69843ddd38469af77d07e703472d5ea89264b18`）双平台 `completed/success`：Ubuntu `12:24:06Z→12:32:09Z`、Windows `12:24:07Z→12:53:26Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success（Ubuntu `12:25:06Z→12:31:05Z` / Windows `12:25:59Z→12:43:11Z`）；观测窗口 `12:24:30Z→12:56:56Z`，其中 4 次匿名 API 配额提示不判态。提交前复跑 `openspec validate --all --strict --no-interactive` 205/0、`check-v561-registry.mjs` 34 ACC 2/1/31 未改、`git diff --check` CLEAN。

## 2026-12-27 V6.1 非真机界面剩余项：任务分配总览与系统设置快捷键/数据位置区块（非真机界面缺口清零）

处理走查 §2 剩余的两项非真机界面缺口（不改 Rust 源码、命令名、权限、protobuf、OpenSpec 与 34 ACC）：新增纯数据模块 `apps/workbench-desktop/ui/night/task-routing-model.ts`（`buildTaskRouting` 汇总默认文本模型、默认语音配置、本场肖像与 FlashHead 目录三行与 `TASK_ROUTING_UNAVAILABLE`，不调用模型/命令）与 `apps/workbench-desktop/ui/night/settings-model.ts`（仅 `Alt+M` 一项真实快捷键行、`SHORTCUT_NOTE`、单一数据根目录清单、`--data-root <目录>` 与三条边界说明）。`pages-ops.tsx` 的「模型配置 → 任务分配」占位卡替换为只读「任务分配总览」：经既有 `v561_tts_settings`/`v561_semantic_settings` 的只读 `read` 顺序读取（`BUSY` 重试一次；首轮并发读命中宿主导入锁导致 LLM 显示尚未读取，改顺序读后通过），提供刷新与「前往 LLM 文本模型 / TTS 语音模型 / 视频模型」页签内跳转（经既有 `selectTab` 未保存守卫），明示「按用途路由尚未接入：没有按用途选择模型的开关或字段，当前所有任务固定使用各模型的默认配置」；浏览器预览仅离线说明；`SettingsPage` 左列追加只读「快捷键」卡、右列追加只读「数据位置」卡（本页不读取/显示数据根绝对路径，不提供迁移/清理假控件）；`ui.tsx` 的 `Card` 增加可选 `ariaLabel`。验证：新增 `tests/v561/task-routing-settings-ui.test.cjs` 4 项 → `tests/v561` **54 passed / 0 failed**（上轮 50）；`build-v561-voice` 74 模块（css `v561-voice-CT3tAG2A.css` 41.20 kB / js `v561-voice-CSzpSlzA.js` 450.02 kB，4.75s）、重编 exe 24.02s、`workbench-frontend` 通过（6.02s）、桌面 clippy 通过（13.28s）、双宿主走查 `target-windows/tmp/v61-pages-settings2` **32/32 clean**（模型配置任务分配 1 卡只读总览、系统设置 4 卡含快捷键/数据位置，`guard`/`ledger`/`skills`/`policy trial`/`persona trial` 全回归，运行期异常 0）、双宿主视口 `v61-night-ui-both16` **36/36**（90/90 断言）、`schema --check` **35/327 无漂移**、secrets **4068 文件 0 诊断**、OpenSpec **205/0**、34 ACC **2/1/31 未改**、`git diff --check` CLEAN；未改 Rust，桌面串行 167/0/6 沿用上轮。详见 [任务分配总览与系统设置区块](reports/2026-12-27-v61-task-routing-settings.md)。走查 §2/§4/§7 与 runbook §8 已更新；按用途路由与数据根绝对路径/迁移、自定义快捷键均无后端契约，界面明示未接入不伪造控件。提交 `d142985`（10 文件 +510 −13）已推送 `a00d719..d142985`；CI run `52102940469` 双平台 `completed/success`（Ubuntu `11:39:41Z→11:50:42Z`、Windows `11:39:42Z→12:01:21Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `11:41:04Z→11:49:16Z` / Windows `11:41:09Z→11:54:03Z`，head `d14298560786122208bfc7452dc3481ad5381852`）。

## 2026-12-27 V6.1 角色与人设：角色试读草稿与回复规则编辑（补齐「角色与人设无独立试读区」遗留）

在角色页「评论互动」补齐此前只能在运行面「回复规则」抽屉编辑的字段并加入纯前端试读（不改 Rust 源码、命令名、权限、protobuf、OpenSpec 与 34 ACC）：新增 `apps/workbench-desktop/ui/night/persona-trial-model.ts`——`splitBlockedWords`（`[\n、，,]` 切分去重）、`validatePersonaDraft` 镜像 `ConversationPreferences::normalize`（人设 ≤240 字、回复规则 ≤480 字且允许换行拒绝其他控制字符、屏蔽词每项 ≤32 字无控制字符且最多 64 个、单条回复字数上限 16–96 整数、拒答 ≤96 字无控制字符）、`trialPersonaDraft` 镜像宿主确定性闸门（评论命中屏蔽词 → `blocked_comment`/`rule_blocked` 不进入 FAQ 或模型；无模拟回复 → `comment_only`；模拟回复超上限或命中屏蔽词 → `blocked_reply`/`reply_blocked` 不播报；否则 `pass`；按业务/闲聊/混合给分流走向，并按 `speakRefusal` 给自定义/默认拒答话术或不播报标记「需人工」）。`panels.tsx` 的 `ConversationSettings` 新增回复规则 `#conversation-rules`、合规基线说明、屏蔽词 `#conversation-blocked-words`、字数上限 `#conversation-max-chars`、`speak_refusal` 复选框、拒答话术 `#conversation-refusal`，差异块改对 `draftPrefs` 计算，保存仍为唯一 1 处带 `expectedRevision` 的 `configure_conversation`；表单内新增「角色试读」区（`#persona-trial-comment`/`#persona-trial-reply`/`#persona-trial-run`、校验块 `aria-label="角色试读校验"`、结果块 `aria-label="角色试读结果"` 与「草稿尚未生效：仅为试读，不保存、不播报、不修改已应用修订 N。」），并披露只检查确定性规则、不调用模型、语气与自由规则仅在模型判定时生效。`pages-plan.tsx` 角色页底部说明同步更新。验证：新增 `tests/v561/persona-trial-ui.test.cjs` 3 项（校验镜像、试读语义与边界、表单接线与模型纯度）→ `tests/v561` **50 passed / 0 failed**（上轮 47）；`build-v561-voice` 71 模块（css `v561-voice-CT3tAG2A.css` 41.20 kB / js `v561-voice-0t95GXN0.js` 444.44 kB，6.74s）、重编 exe 28.64s、`workbench-frontend` 通过（6.16s）、桌面 clippy 通过（11.36s）、双宿主走查 `target-windows/tmp/v61-pages-persona2` **32/32 clean**（WebView2 `persona trial: ok`，`blockedComment`/`draftNotSaved`/`replyBlocked`/`replyPassed`/`validationShown`/`validationCleared`/`stillNotSaved`/`diffShown`/`saved`/`restored` 全真，修订 2→3→4；`policy trial: ok` 与 guard/ledger/skills 回归，运行期异常 0）、双宿主视口 `v61-night-ui-both15` **36/36**（90/90 断言）、`schema --check` **35/327 无漂移**、secrets **4064 文件 0 诊断**、OpenSpec **205/0**、34 ACC **2/1/31 未改**、`git diff --check` CLEAN；未改 Rust，桌面串行 167/0/6 沿用上轮。详见 [角色试读草稿与回复规则编辑](reports/2026-12-27-v61-persona-trial-draft.md)。走查 §2「智能体 / 角色与人设」行、§4/§7 与 runbook §8 已更新；试读为界面侧镜像（宿主保存仍以 `CONVERSATION_PREFS_INVALID` 为准），人设/规则语气仅由模型判定时生效，在途播放/候选下的真实转换属操作员真机场次。提交 `d0e1810`（10 文件 +580 −14）已推送 `dc2fd4f..d0e1810`；CI run `52097299970` 双平台 `completed/success`（Ubuntu `10:49:20Z→11:00:15Z`、Windows `10:49:20Z→11:16:22Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `10:50:44Z→10:58:48Z` / Windows `10:51:04Z→11:06:56Z`，head `d0e1810a5cf50e6ba533f20eba497da4ae4ca52d`）。

## 2026-12-27 V6.1 自主直播策略：致谢策略草稿试算与校验提示（补齐「致谢策略无试算入口」遗留）

在互动致谢表单内补齐草稿试算与校验提示（不改 Rust 源码、命令名、权限、protobuf、OpenSpec 与 34 ACC）：新增 `apps/workbench-desktop/ui/night/gift-trial-model.ts`——`renderGiftTemplate` 镜像 `v561_gift_thanks::render`（仅 `{昵称}`/`{礼物}`/`{数量}`、拒绝未知占位符/多余或未闭合花括号/输出超过 256 字、替换文本不被二次解释），`validateGiftPolicy` 镜像 `Policy::check`（窗口 `merge_secs`/`welcome_secs` 0–10、`follow_secs` 0–25、`like_secs` 1–25、`like_min` 1–100000、重点礼物 ≤16 个/≤32 字/无控制字符、普通/重点/合并必含 `{礼物}`、进房/关注禁 `{礼物}`、点赞必含 `{数量}`、96 字上限与样例渲染），`trialGiftDraft` 按当前草稿模拟单条礼物（重点/普通）、合并普通礼物（窗口 0 关闭、重点不合并）、进房/关注（单人/合并）与点赞（阈值/窗口说明）并给出命中规则与渲染输出。`panels.tsx` 的 `GiftThanksSettings` 新增「试算草稿」区（`#gift-trial-kind`/`#gift-trial-nick`/`#gift-trial-item`/`#gift-trial-count`/`#gift-trial-run`），实时列出「致谢草稿校验」问题并在有问题时禁用试算，结果块「致谢试算结果」显示命中规则/试算输出/说明与「草稿尚未生效：仅为试算，不保存、不播报、不修改已应用策略。」，草稿或输入变动即清除旧结果；保存仍只有 1 处 `configure_gifts` 带 `expectedRevision`。`policy-trial.tsx` 预判说明补「（表单内含草稿试算）」。验证：新增 `tests/v561/gift-trial-ui.test.cjs` 4 项 → `tests/v561` **47 passed / 0 failed**（上轮 43）；`build-v561-voice` 70 模块（css 41.20 kB / js 436.71 kB，`v561-voice-CnTlW2kL.js`，5.14s）、重编 exe 28.17s、`workbench-frontend` 通过（6.04s）、桌面 clippy 通过（11.80s）、双宿主走查 `target-windows/tmp/v61-pages-gift1` **32/32 clean**（WebView2 `policy trial: ok`，新增 `giftTrialOk/giftTrialShown/giftTrialNotApplied/giftValidationOk` 全真，`giftTrialText` 为「命中规则：普通礼物话术（未命中重点礼物名称 未指定）试算输出：谢谢观众送来的鲜花！！草稿尚未生效：仅为试算，不保存、不播报、不修改已应用策略。」，`giftProblemsText` 为「当前草稿有 1 项校验问题（保存将被拒绝，请先修正）：普通礼物话术必须包含 {礼物}。」；guard/ledger/skills 回归）、双宿主视口 `v61-night-ui-both14` **36/36**（90/90 断言，异常 0）、`schema --check` **35/327 无漂移**、secrets **4061 文件 0 诊断**、OpenSpec **205/0**、34 ACC **2/1/31 未改**、`git diff --check` CLEAN；未改 Rust，桌面串行 167/0/6 沿用上轮。详见 [致谢策略草稿试算与校验提示](reports/2026-12-27-v61-gift-trial-draft.md)。走查 §2/§4 与 runbook §8 已更新；试算/校验为界面侧镜像（宿主保存时仍以 `GIFT_POLICY_INVALID` 为准）。提交 `c960c2b`（9 文件 +472 −5）已推送 `c36376c..c960c2b`；CI run `52091517212` 双平台 `completed/success`（Ubuntu `09:58:41Z→10:08:10Z`、Windows `09:58:41Z→10:25:27Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `09:59:57Z→10:06:53Z` / Windows `10:00:21Z→10:16:14Z`，head `c960c2bb4e14eeb11b6748a0137ca60e6b453c91` 与本地一致）。

## 2026-12-27 V6.1 自主直播策略：语音会话互动模式运行中生效（修订生效点闭环）

核查「有在途播放/候选时的修订观察」时发现：`ConversationPreferences.mode` 只在会话启动（`begin_narration` → `StartVoice`/`StartChat`/`StartMixed`）读取一次，`apply_conversation_preferences` 保存修订只持久化偏好与递增修订，不改写运行中的 `inbox.conversation`/`inbox.mixed` 路由标志——界面反馈「生效点：下一次回复判定起」，实际语音会话中修改默认互动模式要等重启才生效。本轮补齐（不改命令名、权限、protobuf、OpenSpec、34 ACC）：`apps/workbench-desktop/src/bin/v561_voice_workbench.rs` 的 `apply_conversation_preferences` 记录 `mode_changed`，在 `voice_mode` 会话中按 `Business => (false, false)`、`Chat => (true, false)`、`Mixed => (true, true)` 同步路由标志；不中断在途 `spoken_event`/`automatic_voice`/`narration`，不触碰待播候选、排队候选、运行态开关与导演许可/epoch；旧修订仍在写入前返回 `POLICY_REVISION_STALE` 且不改路由/持久化；音画自动回复（`EnableAvatar` 绑定混合路由）不由模式修订改写；`ConversationMode` 补 `Debug`。界面「评论互动」提示行补「语音互动会话中修改默认模式自下一次回复判定起生效，已判定候选与在途播报保持不变；音画自动回复沿用混合路由。」验证：新增 Rust 测例 `live_inbox_tests::policy_revision_mode_applies_to_next_decision_without_interrupting_in_flight`（无会话不改标志、音画绑定不改写、语音会话 Chat→Business 路由同步且在途候选/许可/开关不变、旧修订 STALE 不改路由与持久化、回到 Mixed、致谢修订清待确认预览但不动在途与许可、风格变更沿用已披露行为、重开读回 `{5,1}`）→ 桌面串行 **167 passed / 0 failed / 6 ignored**（上轮 166/0/6）；`tests/v561/policy-revision-ui.test.cjs` 补新提示断言 → **43/43**；`build-v561-voice` 69 模块（css 41.20 kB / js 428.88 kB，`v561-voice-CT3tAG2A.css`/`v561-voice-DqZRHXdH.js`，1.72s）、重编 exe 20.78s、`workbench-frontend` 通过（2.12s）、桌面 clippy 通过（7.43s）、双宿主走查 `target-windows/tmp/v61-pages-mode1` **32/32 clean**（`policy trial: ok` 且 `revisionOk/draftOk` 全真，guard/ledger/skills 回归，运行期异常 0）、双宿主视口 `v61-night-ui-both13` **36/36**（90/90 断言）、`schema --check` **35/327 无漂移**、secrets **4058 文件 0 诊断**、OpenSpec **205/0**、34 ACC **2/1/31 未改**、`git diff --check` CLEAN。详见 [互动模式运行中生效](reports/2026-12-27-v61-policy-mode-live-apply.md)。走查 §2/§4/§7 与 runbook §8 已更新；真实直播场次中有在途语音/候选的模式切换观察仍属操作员真机场次。提交 `32fbacb`（7 文件 +293 −5）已推送 `c030ad8..32fbacb`；CI run `52086918896` 双平台 `completed/success`（Ubuntu `09:17:33Z→09:28:07Z`、Windows `09:17:32Z→09:45:06Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `09:18:51Z→09:26:42Z` / Windows `09:19:22Z→09:35:38Z`，40 位 `head_sha` 一致）。

## 2026-12-27 V6.1 自主直播策略：草稿试算后显式应用为修订（补齐「独立试算→应用接口」遗留）

在既有修订契约与只读试验台之上补齐「先试算草稿、再显式应用」的界面闭环（不新增命令、不改 Tauri 权限/protobuf/OpenSpec/34 ACC、未改 Rust 源码）：`policy-trial-model.ts` 导出 `modeSummary` 并新增 `draftPrefs`（拷贝已应用偏好仅替换 `mode`，复制 `blocked_words`、不改快照）、`draftChanged`、`draftSnapshot`（代入草稿后复用 `trialVerdict`）；`policy-trial.tsx` 的「策略试验台」新增仅桌面宿主可见的「试算草稿」区：`#policy-trial-draft-mode` 切换草稿互动模式，「试算草稿规则」只读调用 `v561_faq_preview` 并按草稿模式出走向（不保存、不改场次），`#policy-trial-apply-draft`「应用草稿为修订 N」在草稿与已应用一致时禁用，点击才调用唯一 1 处 `v561_live_inbox {action:'configure_conversation'}` 并携带 `expectedRevision: snapshot.revisions.conversation`，成功用响应更新快照/已应用规则/修订并反馈「草稿已应用为修订 N。生效点：下一次回复判定起（不中断当前在途播放）。」；`POLICY_REVISION_STALE` 时重读快照、保留草稿选择并显示既有冲突文案；`ui/v561-voice.css` 追加 `.policy-draft` 分隔线。验证：`tests/v561/policy-trial-ui.test.cjs` 新增 1 项纯逻辑断言并收紧结构约束（仅 1 处 `configure_conversation` 且带 `expectedRevision`，仍禁 `configure_gifts`/`confirm_faq`/`bridge_start`/`'speak'`）→ 全量 **43/43**；`check-v561-pages.mjs` 策略场景新增第 7 步（草稿「业务问答」试算结果含「试算草稿互动模式：业务问答（当前已应用：混合）」「业务问答模式只回答已发布 FAQ；未命中不会回答。」「草稿尚未生效」，试算后互动修订仍 0 且模式仍混合；显式应用后模式 business、互动修订 1、致谢修订不变、反馈「草稿已应用为修订 1。生效点：下一次回复判定起（不中断当前在途播放）。」、已应用规则显示「业务问答（只回答已发布 FAQ）」「互动修订 1」；再经同控件改回混合应用为修订 2）→ 双宿主走查 `target-windows/tmp/v61-pages-draft2` **32/32 clean**（WebView2 `policy trial: ok` 且 `draftOk/draftShown/draftNotApplied/draftApplied/draftAppliedShown/draftRestored` 全真，回归 guard/ledger/skills 通过）、双宿主视口 `v61-night-ui-both12` **36/36**（90/90 断言，溢出/越界/遮挡/异常 0）；`build-v561-voice` 69 模块（css 41.20 kB / js 428.72 kB，`v561-voice-CT3tAG2A.css`/`v561-voice-CjmjPMu5.js`，4.68s）、重编 exe 26.93s、`workbench-frontend` 通过（5.93s）、桌面 clippy 通过（12.33s）、`schema --check` **35/327 无漂移**、secrets **4057 文件 0 诊断**、OpenSpec **205/0**、34 ACC **2/1/31 未改**、`git diff --check` CLEAN；未改 Rust，桌面串行 166/0/6 沿用上轮。详见 [草稿试算后显式应用为修订](reports/2026-12-27-v61-policy-draft-apply.md)。走查 §2/§4/§7 与 runbook §8 已更新；在途播放/待播候选下应用草稿的真实转换仍属操作员真机场次。提交 `5c65fc0`（9 文件 +286 −17）已推送 `73eeb46..5c65fc0`；CI run `52082517549` 双平台 `completed/success`（Ubuntu `08:37:47Z→08:46:42Z`、Windows `08:37:47Z→09:05:31Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `08:39:07Z→08:45:35Z` / Windows `08:39:57Z→08:56:11Z`，40 位 `head_sha` 一致）。

## 2026-12-27 V6.1 自主直播策略：运行中修订、生效点与旧修订拒绝（补齐走查 §2/§7 登记缺口）

在既有 `v561_live_inbox` 上补齐策略修订契约与界面（不新增命令、权限、protobuf 字段或 OpenSpec 需求）：`V561WorkbenchSetting::PolicyRevisions` → 设置键 `workbench.chat.policy_revisions` 保存 `{conversation, gift}` 两条独立修订（初始 0，仅规范化内容相对当前已应用值确有变化时对应 +1，原样重复保存幂等）；`configure_conversation`/`configure_gifts` 新增可选 `expectedRevision`（Tauri 按名映射，`v561_live_inbox` 8 参数加 `#[allow(clippy::too_many_arguments)]`），缺失返回 `POLICY_REVISION_REQUIRED`，与当前修订不等返回 `POLICY_REVISION_STALE`（先于任何写入拒绝，已应用值与持久化内容不变），`LiveInboxView` 暴露 `conversation_revision`/`gift_revision`；`ConversationPreferences`/`ConversationMode`/`v561_gift_thanks::Policy` 补 `PartialEq` 用于变化判定，保存仍走 `persist_setting_state` 的 CAS。生效点语义：保存即显式应用，替换在 `v561_live_inbox` 互斥锁下的已应用快照发生，下一次回复/致谢判定起使用、不中断在途播放；撤权/静音/接管/停止仍立即生效。界面：评论互动与互动致谢差异块显示「修订 A → A+1」，提示行「当前已应用修订 A；保存后立即应用为修订 A+1，生效点：下一次回复/致谢判定起（不中断当前在途播放）」，成功反馈带新修订；`POLICY_REVISION_STALE` 时保留草稿、只重载最新已应用基线与修订号（不覆盖操作员输入）；实时互动「回复规则」抽屉同样携带修订并在冲突时触发刷新；「已应用规则」卡显示两修订；`core.tsx` 补 3 条错误文案。验证：新增 Rust 测例 `live_inbox_tests::policy_revisions_reject_stale_writes_and_persist`（初始 (0,0)、缺修订拒绝、0→1、幂等、旧修订拒绝且持久化不变、1→2、致谢默认不增/改动 +1/幂等/旧修订拒绝/改回 +2、重开 `LiveInbox` 读回 {2,2}）→ 桌面串行 **166 passed / 0 failed / 6 ignored**；新增 `tests/v561/policy-revision-ui.test.cjs` 4 项 → 全量 **42/42**；`build-v561-voice` 69 模块（css 41.12 kB / js 425.25 kB，`v561-voice-DVlC1bIK.js`）、重编 exe（1m15s / 增量 37.36s）、`workbench-frontend` 通过、桌面 clippy 与 sqlite clippy 通过、`schema --check` **35/327 无漂移**、secrets **4056 文件 0 诊断**、OpenSpec **205/0**、34 ACC **2/1/31 未改**、`git diff --check` CLEAN；双宿主走查 `target-windows/tmp/v61-pages-rev2` **32/32 clean**（WebView2 `policy trial: ok` 且 `revisionOk:true`，`draftRevisionShown`/`savedRevision`/`savedValue`/`savedShown`/`staleRejected`/`unversionedRejected`/`restoredRevision`/`restoredText`/`conversationUntouched` 全真，回归 guard/ledger/skills 通过）、双宿主视口 `v61-night-ui-both11` **36/36**。详见 [运行中修订、生效点与旧修订拒绝](reports/2026-12-27-v61-policy-revision-effect.md)。走查 §2/§4/§7 与 runbook §8 已更新；未在有在途语音/待播候选的真实直播场次中观察保存修订后的转换（操作员真机场次）；TTS/数字人全链路实机界面截图与操作员真机证据仍待后续。提交 `df82537`（13 文件 +498 −39）已推送 `b364af8..df82537`；CI run `52077290367` 双平台 `completed/success`（Ubuntu `07:49:12Z→07:57:48Z`、Windows `07:49:12Z→08:23:24Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `07:50:19Z→07:56:45Z` / Windows `07:51:14Z→08:11:38Z`，40 位 `head_sha` 一致）。

## 2026-12-27 V6.1 播放中实时电平进度：回执进度上报与真实输出设备实测

补齐「电平只在状态事件（带报告）更新」遗留：不改命令/权限/契约字段/OpenSpec，`apps/workbench-engine/src/v561_continuous_session.rs` 新增 `Progress`/`ProgressSink`/`ProgressPump`，在每次认证回执交换后取设备会话累计 `samples`/`played_samples` 与 `output_peak_q16`/`output_rms_q16` 快照，同一快照不重发、变更节流 100ms、句末 `flush` 强制与完成报告一致；`Session::start_with_progress` 与 `start_bounded` 新参数经 `PreparedSession::progress_callback` 进入 `v561_stream_script`/`v561_prepared_plan` 创建的会话；`v561_live_control` 新增 `progress_sink` 并在 `PlayPrepared`/`PlayPreparedObs`、`Start`、`ReplyText`/`Ask` 三个播放点设置/清除，进度发成 `Kind::Starting`+`busy` 的 `Event`，沿用当前播放 code（回答阶段 `REPLY_TEXT`/`GENERATING_ANSWER`，回答播完续播阶段 `PLAYING_PREPARED` 并累加回答样本偏移），既有 `can_interject`/`faq_playing`/`canAsk`/`observe_answer` 判定不变；未改界面 TSX/CSS、契约与 OpenSpec。验证：新增 `progress_tests` 3 项与 `progress_events_*` 2 项，引擎 `--lib` **147 passed / 0 failed / 10 ignored**；真实默认输出设备诊断 `profile_live_progress_during_real_device_playback`（合成 440Hz 正弦 24000 采样/1.0s，真实 keeper 进程 + MAC 回执）**通过**：`elapsed_ms=1129`、`progress_updates=11`、`played` 1161→24000、`output_peak_q16=32000`、累计 RMS 22627→17888，末条与完成 `Report` 完全一致；该行首批进度代入 `level-model.ts` 得「设备采样 已播 1161 / 24000」「设备电平 峰值 -6.2 dBFS · RMS -11.3 dBFS」；`tests/v561` 新增 1 项（`device-level-ui.test.cjs` 6→7）→ **38/38**；`cargo clippy -p nai-workbench-engine --all-targets -- -D warnings` 通过（31.40s）、桌面串行 **165/0/6**（首次 `subscription_reconnect_revokes_stale_candidates` 偶发失败，单测与整轮复跑均过）、`schema --check` **35/327 无漂移**、secrets **4054 文件 0 诊断**、OpenSpec **205/0**、34 ACC 2/1/31 未改、`git diff --check` CLEAN；未改前端故未重编 exe、未重跑双宿主走查/视口（沿用上轮 32/32、36/36）。详见 [播放中实时电平进度](reports/2026-12-27-v61-realtime-level-progress.md)。走查 §2/§4/§7 已更新；TTS/数字人全链路实机界面截图与操作员真机证据仍待后续。提交 `622aac5`（10 文件 +689 −14）已推送 `00d7509..622aac5`；CI run `52070274964` 双平台 `completed/success`（Ubuntu `06:41:15Z→06:49:45Z`、Windows `06:41:15Z→07:04:44Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `06:42:38Z→06:48:41Z` / Windows `06:42:53Z→06:56:50Z`，40 位 `head_sha` 一致）。

## 2026-12-27 V6.1 输出电平聚合契约：设备回执峰值/RMS 经 MAC 上报并进入直播状态

补齐「真实设备电平」遗留：在不新增命令/权限/OpenSpec 需求下，`schemas/v561/stream_audio.proto` 的 `Receipt` 新增 `optional uint32 output_peak_q16 = 14`、`output_rms_q16 = 15`（MAC 覆盖），`live_session.proto` 的 `Event` 新增 `output_peak_q16 = 15`、`output_rms_q16 = 16`，`cargo xtask schema` 同步 Rust/TS/C++/Python 生成物（35 capabilities/327 messages 无漂移）。`adapters/audio-cpal/src/stream_device.rs` 在 WASAPI 回调对实际写入设备的 PCM 样本累计峰值与能量（欠载静音不计），`LevelMeter` 换算 q16 满刻度（65535=1.0）；`v561_stream_audio_output.rs` 写入回执；`v561_stream_audio::receipt_level` 统一校验成对/越界/RMS≤峰值，`authenticate_receipt` 与 `v561_continuous_session::exchange` 复用；`Report` 携带字段，`LevelAggregate` 跨句以 `samples` 加权汇总，`v561_prepared_plan`/`v561_stream_script`/`v561_reply_playback`/`v561_stream_output` 报告与 `v561_live_control` 两个带报告事件（`send()`、`REPLY_ANSWER_PLAYED`）逐级传递；`v561_live_validation::event` 增加事件电平成对/范围校验。界面 `level-model.ts` 新增 `deviceLevel(view)`（合法 q16 对 → `设备电平 峰值 X dBFS · RMS Y dBFS` 与 `peakPercent`，否则「设备电平不可用」）；`live.tsx` 仅在 `available` 时渲染静态 `.levelMeter`（无动画），`v561-voice.css` 追加样式；缺失仍显示「设备电平不可用」，不显示假电平。验证：新增 `stream_device` `level_tests` 2 项、`v561_stream_audio` 回执电平/汇总测试 2 项、`v561_live_validation` 1 项；`tests/v561/device-level-ui.test.cjs` 6 项 → 全量 `tests/v561` **37/37**；`cargo test -p nai-audio-cpal` 8/0、`-p nai-contracts` 全通过（lib 22）、`-p nai-workbench-engine --lib` **142 passed/0 failed/9 ignored**、`-p nai-public-output-keeper` 全通过；`build-v561-voice` 69 模块（css 41.12 kB / js 423.20 kB）、重编 exe 1m17s、`workbench-frontend` 通过、受影响包 clippy（31.58s）与桌面 clippy（12.34s）通过、桌面串行 **165/0/6**、schema **35/327 无漂移**、secrets **4053 文件 0 诊断**、OpenSpec **205/0**、34 ACC 2/1/31 未改、`git diff --check` CLEAN；双宿主走查 **32/32**（`target-windows/tmp/v61-pages-level2/`，无真实回执时直播页仍 `fake=0`、`tags=['设备电平不可用','设备电平不可用']`、`samples=['设备采样未回报']`；guard/ledger/skills/policy trial 回归）、双宿主视口 **36/36**（`v61-night-ui-both10/`，18 个直播页场景 level 断言全通过）。详见 [输出电平聚合契约](reports/2026-12-27-v61-output-level-contract.md)。走查 §2/§4/§7 已更新；真实声卡播放下的非零读数与逐帧实时表计仍待真机/后续。提交 `a9ef2b0`（30 文件 +983 −94）已推送 `a207e6c..a9ef2b0`；CI run `52064037283` 双平台 `completed/success`（Ubuntu `05:40:10Z→05:50:55Z`、Windows `05:40:10Z→06:12:37Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `05:41:30Z→05:49:31Z` / Windows `05:42:06Z→06:01:25Z`，40 位 `head_sha` 一致）。

## 2026-12-27 V6.1 设备电平：不显示假电平与设备采样回报（补齐走查登记缺口）

核查后端无数字人输出电平（峰值/RMS）聚合契约与命令（`MicStatus.peak_q16` 只属人声接管；`v561_live_status` 的 `Event` 仅有设备回执样本 `samples`/`played_samples`），不新增命令、不改 Rust/契约/权限/OpenSpec。按 UI01「禁止假电平」与设计「仅使用设备聚合值画电平，缺失显示不可用」，`ui/night/live.tsx` 删除动画 `Meter`、96 根装饰 `BARS` 波形与按段号伪造的进度（`segmentIndex + 0.35`），舞台与底部状态行固定显示「设备电平不可用」；波形位置改为 `.sampleTrack` 设备采样进度，仅由 `v561_live_status` 的 `samples`/`played_samples` 驱动，缺失或非法显示「设备采样未回报」（新增纯逻辑 `ui/night/level-model.ts`：`LEVEL_UNAVAILABLE`/`SAMPLES_UNAVAILABLE`/`deviceSamples`），`ui/v561-voice.css` 追加 `.levelTag`/`.deviceLine`/`.sampleTrack` 静态样式。验证：新增 `tests/v561/device-level-ui.test.cjs` 4 项（含闭世界断言后端无 `fn v561_*level`），`tests/v561` **35/35**；`check-v561-pages.mjs` 直播页新增 `level` 指标断言（`fake=0`、存在不可用说明、1 条采样读数匹配「设备采样未回报|已播 X/Y」），双宿主走查 **32/32**（`target-windows/tmp/v61-pages-level1/`，browser/webview2 直播页 `fake=0`、`samples=['设备采样未回报']`、`track=1`；`guard`/`ledger`/`skills`/`policy trial` 回归）；`check-v561-viewports.mjs` 每视口新增「live level unavailable without fake meters」，双宿主 **36/36**（`v61-night-ui-both9/`）；`build-v561-voice` 69 模块（css 40.94 kB / js 422.24 kB）、重编 exe 31.60s、`workbench-frontend` 通过（7.84s）、clippy 15.37s、桌面串行 165/0/6、schema 35/327、secrets 4052 文件 0 诊断、OpenSpec 205/0、34 ACC 2/1/31 未改、`git diff --check` CLEAN。详见 [设备电平与设备采样回报](reports/2026-12-27-v61-device-level.md)。走查 §2 直播工作台、§4 UI01「不显示假电平」、§7 已更新：非真机界面缺口清零，真实输出电平聚合契约仍未建立。提交 `669f76e` 已推送（`b19158e..669f76e`），CI run `52057549501` 双平台 `completed/success`（Ubuntu `04:35:27Z→04:46:34Z`、Windows `04:35:28Z→05:08:40Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `04:36:54Z→04:45:05Z` / Windows `04:37:27Z→04:57:13Z`，40 位 `head_sha` 一致）。

## 2026-12-27 V6.1 自主直播策略：策略试验台与保存前差异预览（补齐走查登记缺口）

核查后端无独立策略修订/试算/生效点接口后，不新增命令、不改 Rust/契约/权限/OpenSpec，在「智能体 → 自主直播策略」右列新增只读「策略试验台」与「已应用规则」两卡：新增 `ui/night/policy-trial-model.ts`（纯函数：`normalizePrefs`/`normalizeGift`、`buildSnapshot`、`appliedRows` 13 行、`trialVerdict` 按 `v561_faq_preview` outcome × 互动模式给预判与走向、`diffPrefs`/`splitGiftLabels`/`diffGift`）与 `ui/night/policy-trial.tsx`（`Promise.all` 只读 `v561_live_inbox status`/`v561_semantic_settings read`/`v561_confirmed_faq_catalog read`，「测试已应用规则」只读 `v561_faq_preview`，不提交任务/不写回复队列；每次 invoke 8 秒超时、超时或 `BUSY` 重试一次、读取中可点刷新；浏览器仅离线说明）；`pages-plan.tsx` PolicyPage 改两列并加「当前边界」深链卡；`panels.tsx` 的 `ConversationSettings` 与 `GiftThanksSettings` 在保存按钮前显示字段级「待应用修改 N 项（保存后立即替换本场已应用设置）：字段：旧 → 新」`.policy-diff` 差异块（回到基线自动隐藏），`ui/v561-voice.css` 追加 `.policy-diff` 样式。验证：新增 `tests/v561/policy-trial-ui.test.cjs` 7 项，`tests/v561` **31/31**；`check-v561-pages.mjs` 新增策略页断言（browser 离线说明 / WebView2 试验台与「已应用规则」≥8 行）与真实 WebView2 场景 `policy trial: ok`（知识库真实 UI 发布 1 条 FAQ → 命中预判含候选答案、未命中预判无候选答案、预判前后 `review===null`/`comments` 空/`queued_reviews` 0、互动致谢改动出现差异块并还原消失），双宿主走查 **32/32**（`target-windows/tmp/v61-pages-trial4/`）、`guard.ok`/`ledger.ok`/`skills.ok` 回归；视口 **36/36**（`v61-night-ui-both8/`）；`build-v561-voice` 69 模块、重编 exe 20.16s（需 `--manifest-path apps/workbench-desktop/Cargo.toml`）、`workbench-frontend` 通过、clippy 11.62s、桌面串行 165/0/6、schema 35/327、secrets 4049 文件 0 诊断、OpenSpec 205/0、34 ACC 2/1/31 未改、`git diff --check` CLEAN。详见 [策略试验台与差异预览记录](reports/2026-12-27-v61-policy-trial.md)。走查 §2/§4/§7 已标注策略试算已补、运行中修订差异/生效点仍无后端契约。提交 `21a87d8` 已推送（`60d193b..21a87d8`），CI run `52052515382` 双平台 `completed/success`（Ubuntu `03:46:08Z→03:54:32Z`、Windows `03:46:09Z→04:12:16Z`，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success：Ubuntu `03:47:23Z→03:53:33Z` / Windows `03:47:50Z→04:03:18Z`，40 位 `head_sha` 一致）。

## 2026-12-27 V6.1 技能管理字段聚合（补齐走查登记缺口）

「智能体 → 技能管理」由索引页升级为运行态面板：新增 `ui/night/skills-model.ts`（纯函数：7 技能元数据、快照类型、`buildSkills` 输出输入/权限/成本/依赖/停用原因、`skillCounts`）与 `ui/night/skills.tsx`（桌面宿主顺序只读调用 `v561_confirmed_faq_catalog read`、`v561_live_inbox status`、`v561_narrative_library list`、`v561_story_skill status`、`v561_memory status`、`v561_unattended_safety status`、`v561_session_evidence status`，7 张技能卡 + 顶部计数与刷新；浏览器预览仅离线说明与索引；不提供技能开关，页头声明禁止模型自行授权）；`pages-plan.tsx` 移除旧 `SKILL_ROWS`/`SkillsPage`，`shell.tsx` 改从 `./skills` 导入。未新增命令/权限、未改 Rust 源码、契约与 OpenSpec。首轮 WebView2 暴露 `interact`/`unattended` 快照字段映射错位（写入 `raw.interact`/`raw.unattended` 而模型读 `raw.inbox`/`raw.safety`），以 `SOURCES.field` 修正并加结构断言。验证：新增 `tests/v561/skills-model-ui.test.cjs` 4 项，`tests/v561` **24/24**；`check-v561-pages.mjs` 技能页断言（browser 离线说明 / WebView2 7 卡与页尾说明）与真实 WebView2 场景 `skills.ok:true`（场次前 7 卡可用 1/受限 6，开始 `night-ledger-1` 后刷新可用 2/受限 5、复盘证据输入含场次、卡内 0 个假控件），双宿主走查 **32/32**、`guard.ok:true`/`ledger.ok:true` 回归；双宿主视口 **36/36**（`target-windows/tmp/v61-night-ui-both6/`）；`build-v561-voice` 66 模块、`workbench-frontend` 通过、clippy 通过、桌面串行 165/0/6、schema 35/327、secrets 4045 文件 0 诊断、OpenSpec 205/0、34 ACC 2/1/31 未改、`git diff --check` CLEAN。详见 [技能管理字段聚合记录](reports/2026-12-27-v61-skills-field-aggregation.md)。走查记录 §2/§7 已标注该缺口闭环。提交 `05b33f8` 已推送，CI run `52043556431` 双平台 `completed/success`（40 位 `head_sha` 一致、各 22 步 `BAD []`、step 12「Workbench engineering scope」双平台 success，Ubuntu `02:21:18Z→02:29:35Z` / Windows `02:21:58Z→02:42:33Z`）。

## 2026-12-27 V6.1 运行记录逐请求台账入口（补齐走查登记缺口）

在「复盘 → 运行记录」新增「逐请求台账」卡片：新增纯函数模块 `ui/night/ledger-model.ts`（阶段链、终态、色调、设备采样、调用摘要、场次文案）与 `ui/night/ledger.tsx`（`RequestLedger`）。挂载调用既有 `v561_session_evidence {action:'status'}` 列出当前场次与可追踪请求，点击请求或输入请求 ID 调用 `trace`，按真实 `TraceReport` 展示阶段链、终态、设备采样、调用与费用、场次；无场次/无请求有明示空态，浏览器预览明示仅桌面宿主可用且不调用原生；`pages-ops.tsx` RunsPage 改为操作日志 + 台账两列；`core.tsx` 补 6 条 `EVIDENCE_*` 错误文案。未改 Rust/契约/权限/OpenSpec，记录事件与脱敏导出仍在直播复盘「复盘证据」。验证：新增 `tests/v561/request-ledger-ui.test.cjs` 2 项，`tests/v561` **20/20**；`check-v561-pages.mjs` 新增真实 WebView2 台账场景 `ledger.ok:true`（空态 → 无场次提示 → 开始场次 `night-ledger-1` → 记录 `req-ledger-1` 收件/归位 → 列表追踪显示「收件 → 归位 / 已归位（本机）/ 设备采样未记录 / 调用 0 · 未调用」→ 未知请求错误文案），双宿主走查 **32/32**（各 16/16）、`guard.ok:true` 回归；双宿主视口 **36/36**（`target-windows/tmp/v61-night-ui-both5/`）；`build-v561-voice` 64 模块、`workbench-frontend` 通过、clippy 通过、桌面串行 165/0/6、schema 35/327、secrets 4041 文件 0 诊断、OpenSpec 205/0、34 ACC 2/1/31 未改、`git diff --check` CLEAN。详见 [逐请求台账入口记录](reports/2026-12-27-v61-request-ledger-entry.md)。走查记录 §2/§7 已标注该缺口闭环。提交 `7a138ba` 已推送，CI run `52037665430` 双平台 `completed/success`（40 位 `head_sha` 一致、各 22 步 `BAD []`、step 12「Workbench engineering scope」双平台 success）。

## 2026-12-27 V6.1 夜航外壳统一未保存离开守卫（补齐 workbench-navigation「未保存离开」）

新增 `ui/night/draft.ts`（纯逻辑草稿注册表 + `savePending` 失败即停）与 `ui/night/guard.tsx`（`DraftContext`/`LeaveContext`/`useDraftGuard`/`useLeave`）；`shell.tsx` 所有 `go()` 与策略/模型页签切换经 `leave()` 拦截，弹出「未保存的修改」：保存并离开 / 放弃并离开 / 取消（取消恢复原焦点，保存失败停留本页并显示错误）。接线 7 个配置面板：TTS、LLM（含密钥触碰）、直播平台接入（含切换平台）、本机弹幕桥地址、评论互动、互动致谢、已确认 FAQ；保存函数统一返回 `{ok,error?}`，沿用各面板后端命令与错误文案，未改 Rust/契约/权限/OpenSpec。验证：新增 `tests/v561/leave-guard-ui.test.cjs` 使 `tests/v561` **18/18**；`scripts/check-v561-pages.mjs` 新增真实 WebView2 守卫场景（取消保留草稿与焦点、页签拦截、保存失败停留并显示 TTS 校验错误、放弃离开恢复初值、保存离开后重载回显「夜航守卫验证」）`guard.ok:true`，双宿主走查仍 16/16；双宿主视口复测 **36/36**（`target-windows/tmp/v61-night-ui-both4/`）；`workbench-frontend`/`build-v561-voice` 通过、clippy 通过、桌面串行 165/0/6、34 ACC 2/1/31 未改、`git diff --check` CLEAN。详见 [未保存离开守卫记录](reports/2026-12-27-v61-unsaved-leave-guard.md)。走查记录 §3/§7 已标注该缺口闭环。提交 `1f60be4` 已推送，CI run `52032998402` 双平台 `completed/success`（40 位 `head_sha` 一致、各 22 步 `BAD []`、step 12「Workbench engineering scope」双平台 success）。

## 2026-12-27 V6.1 P0 1.1 夜航 16 页逐页走查与缺口登记

新增 `scripts/check-v561-pages.mjs`：双宿主（隔离 Chrome + 真实 WebView2，干净数据根、`--no-sandbox` 测量条件）经六入口 rail 与组内子导航逐页访问 16 页，断言标题/子导航选中、溢出、遮挡、壳层横幅与运行期异常，遍历策略/素材/模型 14 个页签与 5 个「未接入」占位说明，核对直播节奏页「安全与接管」页内切签，并为每页与占位页签保存 1440×900 截图。读数：browser **16/16**、webview2 **16/16**（溢出/遮挡/异常 0），浏览器弹窗打开时 `Alt+M` 未知回执通过；重建前端（5.09s，60 模块）与 exe（24.36s，重新内嵌前端）后双宿主视口复测 **36/36**（`target-windows/tmp/v61-night-ui-both3/`），`tests/v561` 15/15、`workbench-frontend` 通过、34 ACC 2/1/31 未改。顺带修复 `pages-plan.tsx`「直播节奏」页内「安全与接管」按钮误调 `go(3)` 不切页签 → `setTab('safety')`（脚本 `selfLink` 断言先在 WebView2 因旧内嵌前端失败、重编 exe 后通过；记录 exe 编译时内嵌 `target-windows/v561-voice-ui` 的构建事实）。逐页表、UI01–04 核对与「故事电台/纯聊天/无人收尾」缺口登记见 [P0 1.1 走查记录](reports/2026-12-27-v61-p8-1-1-walkthrough.md)；已登记缺口：面板级未保存拦截、真实设备电平契约、策略试算/差异预览界面、技能管理字段、运行记录逐请求台账入口；`implement-v61-night-studio` 任务按整包验收保持未勾。提交 `b017d29` 已推送，CI run `52027618938` 双平台 `completed/success`（40 位 `head_sha` 一致、各 22 步 `BAD []`、step 12「Workbench engineering scope」双平台 success）。

## 2026-12-27 V6.1 夜航工作台按原型重构（旧两页 UI 退役）

对照 `docs/nai-studio-night.html` 审视确认旧 `v561-voice.tsx` 两页（直播/设置）与新原型不是同一信息架构与主题；按运营方要求不考虑向前兼容直接重构：旧文件退役为 9 行引导入口，新增 `ui/night/` 十模块（`core/session/nav/ui/shell/live/pages-plan/pages-content/pages-ops` + 原样迁移的 `panels.tsx`），落地 86px 六入口图标栏、组内子导航、16 页路由、三栏场控主屏（舞台/波形/transport/自主导演/实时互动/底部状态条）与深色原型主题，未接入能力（图片/音频/预录动作素材、任务分配、直播节奏）以说明卡明示。修复 390×844 直播页模式选择框遮挡（≤850 时 `#root` 纵向 flex、`main` 独立滚动、底导为流内兄弟节点）。权限侧把新壳调用但未开放的 11 条已注册命令补入 `build.rs` 清单、`allow-v561-voice-control`（19→31 条）并提交 11 个 autogenerated 权限文件，重建 exe 后运行期探针 0 条 `not allowed`；边界测试改为「注册命令必须同时出现在构建清单与权限授予」闭世界断言，4 个 UI/边界测试改写后 `tests/v561` **15/15** 通过。门控：clippy 通过、桌面串行 **165 passed / 0 failed / 6 ignored**、隔离冒烟 READY、`build-v561-voice`（60 模块）与前端检查/构建通过、双宿主视口 **36/36**（browser 18 + WebView2 18，溢出/越界/遮挡/异常 0）、16 页逐页巡检 16/16、schema 35/327、secrets 4031 文件 0 诊断、OpenSpec **205/0**、34 ACC 2/1/31 未改；本机 `check --profile workbench` 仍停在已知 symlink 特权用例，以 CI 同参为准。详见 [夜航 UI 重构记录](reports/2026-12-27-v61-night-ui-refactor.md)。提交 `f43ee36` 已推送，CI run `52007426996` 双平台 `completed/success`（40 位 `head_sha` 一致、各 22 步 `BAD []`、step 12「Workbench engineering scope」双平台 success，完成态两次读到）；后续脚本补强 `9b3ac3a` 把残留旧选择器替换为新壳 `aside#side`/`.panel .cols` 并为设置页补两列/单列断言，双宿主复测 36/36（`target-windows/tmp/v61-night-ui-both2/`），CI run `52011247943` 双平台 `completed/success`。

## 2026-12-27 V6.1 P8 9.1 WebView2 提交 CI 通过（acda5d8）

提交 `acda5d8`（`fix(v61): unblock WebView2 viewport checks and wrap live action rows`，6 文件 +97 −5）已推送 `3b67706..acda5d8`，CI run `51998388161` 双平台 `completed/success`：`head_sha=acda5d86e90609016242dbf8ecca9a5dd6b97762`，Ubuntu `19:38:57Z→19:47:42Z`、Windows `19:38:56Z→20:13:00Z`，各 22 步全绿 `BAD []`；观测窗口 `19:39:04Z→20:17:08Z`（完成态 ≥2 次读取，约 38 分钟），期间 1 次匿名 API 配额缺失不据此判态。报告 §7 已回填。34 ACC 未变（2/1/31）。

## 2026-12-27 V6.1 P8 9.1 WebView2 宿主定位与视口通过

定位非交互会话 WebView2 CDP 超时根因：渲染进程在默认沙箱下无法启动，`--no-sandbox`（经 `NAI_V561_WEBVIEW2_EXTRA_ARGS` 传给 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`）后页面正常导航到 `http://tauri.localhost/v561-voice.html`、CDP 可驱动；`--disable-gpu` 单独无效。脚本补导航后目标等待。真实 WebView2（`Edg/159.0.4402.78`）首轮 17/18，851×900 直播页「开始本机语音问答」按钮溢出被右侧卡片遮挡；`ui/v561-voice.css` 补 `.live-grid .actions { flex-wrap: wrap; }` 并重建后复测浏览器 18/18 + WebView2 18/18 全过（0 溢出/越界/遮挡、850/851 边界、125%/150% 缩放、安全键两页可见）。`qualify-autonomous-live` 1.2、2.3 已勾；9.2/9.3 长稳与 34 ACC 仍待操作员，34 ACC 仍 2/1/31，总规格任务按整包验收保持未勾。详见 [9.1 WebView2 记录](reports/2026-12-27-v61-p8-9-1-webview2.md)。

## 2026-12-27 V6.1 P2 实施包收口归档

`add-narrative-library` 重跑全部门控并记录真实读数（clippy 通过、桌面串行 165 passed / 0 failed / 6 ignored、隔离冒烟 READY、前端检查与构建通过、schema 35/327 无漂移、secrets 4007 文件 0 诊断、34 ACC 2/1/31）。本机 `cargo xtask check --profile workbench` 仍停在 `rejects_symlink_escape_when_parent_exists`（`os error 1314`，未放宽断言），以 CI run `51986407135`（head `523c947`）双平台 step 12「Workbench engineering scope」同参通过为真实读数。任务 3.1 已勾选，实施包归档为 `openspec/changes/archive/2026-12-27-add-narrative-library/`，新增 `openspec/specs/narrative-library/spec.md`（补写 Purpose、3 需求），OpenSpec 全量 **205 passed / 0 failed**。总规格 P2 3.2 的 30 分钟无弹幕真实连续纯语音场仍待操作员；其余实施包保持活动未归档，34 ACC 不变。提交 `8f26c4b` 已推送，CI run `51993084908` 双平台 `completed/success`（40 位 `head_sha` 一致、各 22 步全绿含 step 12「Workbench engineering scope」双平台通过）。详见 [P2 归档记录](reports/2026-12-27-v61-p2-archive.md)。

## 2026-12-27 V6.1 P8 实施包补建与发布核对口径（9.1 WebView2 仍未取得读数）

补建缺失的 P8 实施包 `openspec/changes/qualify-autonomous-live/`（proposal/design/tasks/specs，严格校验通过、`--all` 204→205 通过），登记 2026-12-26 已交付的视口脚本与 UI01 外壳修复为已勾任务，1.2（WebView2 宿主测量）、2.3（宿主复测 850/851 与安全键）、3.1–3.3（长稳/发布核对/归档）保持未勾。9.1 WebView2 宿主复测仍 `CDP timeout: Page.enable`；另以隔离 `LOCALAPPDATA`（端口 9377）与默认 `LOCALAPPDATA`（端口 9378）两种配置探测：数据根均已初始化、`/json/list` 秒回单个 `page` 目标但 `url=""`/`title=""`、`Runtime.evaluate` 与 `Page.enable` 10–12 秒超时、30 秒仍为空 `url`，判为本会话非交互桌面限制，未改代码掩盖。9.3 预核对报告汇总 34 项 ACC 逐项状态与操作员下一步（仍 2 passed / 1 blocked / 31 pending，registry 未改）。本轮不改生产代码、不改 ACC、不勾操作员任务。详见 [发布核对口径](reports/2026-12-27-v61-release-qualification-runbook.md)。

## 2026-12-26 V6.1 P4 2.4 故事段出声与回执提交接线（真机场次待验证）

`Narration` 来源显式化为 `Plain`/`Program`/`Story(StoryCursor)`，故事段与普通讲稿、授权内容库共用同一讲稿槽并复用 `LiveDirector` 单一许可（`play-paragraph` 先判槽可用再消费绑定版本预取，旧分支/旧版本零出声）；`settle_director` 记录 Story 回执，`commit_story_receipt` 仅 `Complete` 调 `StorySkill::commit_played` 自动提交已播历史并推进句游标，`Partial`/`Unknown` 记 `STORY_PLAYBACK_INCOMPLETE` 不写历史，旧分支返回 `STORY_STALE_BRANCH` 不写历史；`NarrationView` 增 `story` 标志，创作面板增设「播报当前段（单一许可）」与「刷新创作状态」。新增 4 项宿主测例，clippy、桌面串行回归 **165 passed / 0 failed / 6 ignored**、隔离冒烟、tsc+Vite（50 模块）、前端检查（130 模块）、浏览器视口 18/18、schema 35/327、secrets、OpenSpec 204/0、34 ACC 2/1/31 通过；2.3/2.4 真实生成场次联动仍待操作员，实施包保持活动未归档。提交 `523c947` 已推送，CI run `51986407135` 双平台 `completed/success`（40 位 `head_sha` 一致、22 步全绿、窗口约 35.5 分钟）。详见 [P4 2.4 接线记录](reports/2026-12-26-v61-p4-story-playback.md)。

## 2026-12-26 V6.1 P8 UI01 安全键与底部导航修复

新增独立安全命令 `v561_live_safety`（`Mute`/`Takeover` 分别置标志、撤权、取消在途并停止出声），`LiveInboxView` 暴露 `muted/takeover`；前端直播与设置页常驻「静音/接管/结束」安全条，2.5 秒无回执显示未知，全局 `Alt+M` 触发独立静音。CSS 堆叠断点统一到 851/850，≤850 启用固定底部导航与主滚动区（内容不进入导航条下方）。视口脚本补齐滚动裁剪可见性判定与键盘静音检查：Chrome 18/18 场景通过（溢出/越界/遮挡 0，异常 0，851 双栏、850 单栏+底导，安全键齐全），`Alt+M` 未知回执文案通过；桌面串行回归 **161 passed / 0 failed / 6 ignored**、clippy、冒烟、前端检查/构建、schema 35/327、secrets 4000 文件、OpenSpec 204/0 均通过。WebView2 宿主仍 CDP 超时（`Page.enable` 与直接 `Runtime.evaluate` 无响应），9.1 未勾、未改 34 ACC。提交 `0f26a85` 已推送，CI run `51963371321` 双平台 `completed/success`（40 位 `head_sha` 一致、22 步全绿、窗口约 42 分钟）；前序回填提交 `370f152` CI run `51962294293` 双平台 `completed/success`（22 步全绿）。详见 [P8 UI01 记录](reports/2026-12-26-v61-p8-ui01.md)。

## 2026-12-26 V6.1 P8 视口与缩放预检（9.1 未通过）

新增可重复脚本 `scripts/check-v561-viewports.mjs`（headless Chrome 或真实 WebView2 宿主经 CDP 设置 CSS 视口、测量溢出/越界/遮挡/列数/底部导航/安全键并截图）。浏览器实测 9 视口 × 直播/设置共 18 场景：无页面横向溢出、无越界或遮挡控件、脚本异常 0（Chrome `159.0.8154.108`）；但 UI01 规格未满足：堆叠断点在 900px（851 与 850 同为单列、851 应双列而提前堆叠）、所有视口无底部导航、直播页仅有「■ 停止」且设置页无「静音/接管/结束」安全键。WebView2 宿主进程与窗口存在（`Edg/159.0.4402.78`），但 CDP Runtime/DOM/Page 命令超时，5 组 WebView2 场景未取得读数。9.1 保持未勾、未改生产代码与 34 ACC。回填提交 `4008ac6` CI run `51953865401` 与预检提交 `fdc549b` 的 CI run `51956293370` 均双平台 `completed/success`（40 位 `head_sha` 一致、22 步按名字全绿、完成态 ≥2 次且窗口 ≥35 分钟）。详见 [P8 视口预检记录](reports/2026-12-26-v61-p8-viewport.md)。

## 2026-12-26 P7 场控肖像裁剪与音画共任务

独立包 `bind-director-to-avatar` 新增纯 Rust `v561_avatar_stage.rs`：`CropSetting` 裁剪比例闭区间 `[1.5, 4.0]` 与 `PORTRAIT_CROP_INVALID`、`StageResources` 五项资源闭世界固定顺序阻断码、`AvatarStage` 播放许可与 `VisualClock{round,epoch,request_sequence}` 一对一绑定与旧帧拒绝。`LiveDirector` 集成 `bind_visual`/`accepts_visual`/`bound_visual`，静音/接管/终止/epoch 递增与终态回执释放绑定，绑定未清拒绝新许可。`v561_visual_settings` 增加 `set_crop` 与 `face_ratio`/`blocker`，`default_config_for_portrait` 写入 `avatar_config.face_ratio`，`enable_avatar` 预检阻断，音画确认分支绑定时钟，场控视图暴露绑定任务，UI04 增加裁剪滑块与阻断提示。clippy（含 `--tests`）、160 项桌面串行回归、隔离冒烟、前端检查/构建、schema 35/327、OpenSpec 204/0 通过；真实插播/画面丢失/旧 epoch 场次待执行。提交 `c28dc00` 已推送，CI run `51949139181` 双平台 `completed/success`（40 位 `head_sha` 一致、22 步按名字全绿、窗口约 41 分钟）。详见 [P7 实施记录](reports/2026-12-26-v61-p7-avatar.md)。

## 2026-12-26 P6 无人值守安全与证据复盘

独立包 `add-unattended-safety` 新增纯 Rust `v561_unattended_safety.rs` 与 `v561_session_evidence.rs`：启动前五项闭世界校验、固定硬截止与媒体租约、五类故障注入到期静音与延迟记账、恢复全项重检且核验后仍须显式武装（不自动恢复公开输出）、人工例外超时与预算耗尽预设出口、本场批量授权与禁止自动付费重试；证据台账关联场次/策略版本/请求/事件/回执/终止原因，五层证据闭世界（本机完播不标记 OBS、平台或观众端），单条请求追踪、调用与失败分别计数、未知费用不为零与加盐脱敏导出。宿主接入 CAS 设置与 `v561_unattended_safety`、`v561_session_evidence` 命令面，UI04 增加「无人值守」「复盘证据」分区。clippy（含 `--tests`）、148 项桌面串行回归、隔离冒烟、前端检查/构建、schema、OpenSpec 203/0 通过；真实故障场次与真实复盘/回滚演习待执行。提交 `c5f27e1` 已推送，CI run `51946547010` 双平台 `completed/success`（40 位 `head_sha` 一致、22 步按名字全绿、窗口 ≥35 分钟）。详见 [P6 实施记录](reports/2026-12-26-v61-p6-unattended.md)。

## 2026-12-26 P5 七域记忆与提交前断点

独立包 `persist-story-and-viewer-memory` 新增纯 Rust `v561_seven_domain_memory.rs` 与 `v561_playback_checkpoint.rs`：七域隔离、观众三元组身份与无 UID 临时上下文、纠错遗忘与预取失效、已播事实只追加、`Complete` 续讲游标；D03 四类崩溃点注入、清退/部分位置/未知处置与 `(task_id, epoch)` 去重事务。宿主接入 CAS 设置、命令面与 UI04「记忆」面板；故事预取绑定记忆代次。clippy（含 `--tests`）、132 项桌面串行回归、隔离冒烟、前端检查/构建、schema、OpenSpec 202/0 通过；真实场次与真实重启崩溃验证待执行。提交 `099ed71` 已推送，CI run `51930863344` 双平台 `completed/success`（40 位 `head_sha` 一致、22 步按名字全绿、窗口约 23.6 分钟）。详见 [P5 实施记录](reports/2026-12-26-v61-p5-memory.md)。

## 2026-12-26 P4 原创故事技能与点题投票

独立包 `add-storytelling-skill` 新增纯 Rust `v561_storytelling_skill.rs`：大纲与逐段语义句守门、可靠 UID 改票（仅计最后一票、平票沿原分支）、版本化分支与旧预取/在途结果零出声、额度耗尽转授权备用或有界收尾且与事实库隔离。宿主接入已授权文本模型生成端口、CAS 设置与 `v561_story_skill` 命令面，UI04 增加「AI 创作」面板。clippy（含 `--tests`）、119 项桌面串行回归、隔离冒烟、前端检查/构建、schema、OpenSpec 201/0 通过；真实生成场次与故事段设备 `Complete` 自动归位待验证。提交 `059c4bd` 已推送，CI run `51928120629` 双平台 `completed/success`（40 位 `head_sha` 一致、22 步按名字全绿）。详见 [P4 实施记录](reports/2026-12-26-v61-p4-storytelling.md)。

## 2026-12-26 P3 互动候选统一许可与回执归位

独立包 `orchestrate-live-interaction` 将 `advance_auto_social`、`dispatch_review`、`advance_smart_review` 的出声申请归一到 `review_live_comment` 的单一 `Confirm` 闸门，由 `LiveDirector` 唯一裁决许可、主线保护与撤权；桥筛选/冷却/规则守门保持唯一落点。`settle_director` 归位五态，`settle_voice` 仅 `Complete` 记入处置与记忆。clippy（含 `--tests`）、112 项桌面串行回归、隔离冒烟、schema、OpenSpec 200/0 通过；30 分钟真实混合场待操作员执行。提交 `f1d4f0c` 已推送，CI run `51924796678` 双平台 `completed/success`（40 位 `head_sha` 一致、完成态 2 次）。详见 [P3 实施记录](reports/2026-12-26-v61-p3-interaction.md)。

## 2026-12-26 P0/P1/P2 提交与 CI 完成态

提交 `a075715`（68 文件 / +4619 −33）已推送；CI run `51912332636` 双平台 `completed/success`，40 位 `head_sha` 一致，完成态 2 次、窗口约 33.8 分钟，Windows step 12/14/15/16/17/18 与 Ubuntu step 12/13/17/18 按名字全绿。详见 [提交与 CI 回填](reports/2026-12-26-v61-commit-ci.md)。两个实施包仍因真机证据缺口保持活动，34 ACC 不变。

## 2026-12-26 P2 授权内容库与最小断点

独立包 `add-narrative-library` 新增纯 Rust `v561_narrative_library.rs` 与 `LibraryStore` 依赖倒置端口，归一化正文内容身份、目录受限扫描、三种选材策略、轮次耗尽、CAS 状态与显式回滚；接上导演许可与设备 `Complete` 回执（Partial/Unknown 禁止自动续播），并补齐 UI04 配置面与授权库开播入口。clippy(-D warnings)、107 项桌面串行回归、隔离冒烟、前端检查/构建、schema、OpenSpec 199/0 通过，整条 workbench 门控仍停在本机 symlink 特权限制。30 分钟真实连续纯语音场待操作员执行。详见 [P2 实施记录](reports/2026-12-26-v61-p2-library.md)。

## 2026-12-26 P0/P1 统一导演落地

[ADR 0210](adr/0210-v61-night-studio-director.md) 确立六入口与统一播放导演架构及与在途 v60-* 归属，[P0 走查](reports/2026-12-26-v61-p0-review.md) 逐页登记 16 页缺口。P1 独立包 `introduce-live-director` 新增纯 Rust `LiveDirector`，归一化策略、单一许可与五态回执，解除审核队列对主线的永久饥饿；clippy(-D warnings)、98 项桌面串行回归、隔离冒烟、schema 无漂移与 OpenSpec 198/0 通过，整条 workbench 门控仍停在本机 symlink 特权限制。详见 [P1 实施记录](reports/2026-12-26-v61-p1-director.md)。

## 2026-12-26 夜航工作台开发总规格

[OpenSpec 提案](../openspec/changes/implement-v61-night-studio/proposal.md)与[开发清单](../openspec/changes/implement-v61-night-studio/tasks.md)已通过严格格式校验。下一步评审三条场景并拆出统一导演实施包。22 项任务待执行，[验证记录](reports/2026-12-26-v61-night-spec.md)仅覆盖规格与登记检查。

## 2026-12-26 夜航独立视觉方案

新增 [夜航原型](nai-studio-night.html) 与[评审说明](reports/2026-12-26-night-studio.md)，保留 V6.1 原版与 V6.0 快照及各自预览图。仅供离线设计比较。

## 2026-12-26 V6.1 自主直播工作台原型

[新版原型](nai-harness-studio.html) 保留原地址，增加五种主持模式、自主导演、内容库、创作、记忆和受控恢复。[交互验证与限制](reports/2026-12-26-studio-v61.md) · [V6.0 快照](nai-harness-studio-v6.0.html)。本轮不变更生产运行时与认证。

## 2026-12-26 V6.1 自主直播设计评审

[V6.1 完整设计方案](nai-V6.1-Harness自主直播智能体与数字人平台完整设计方案.md) 已形成评审稿，覆盖自主主持、内容库、互动与续讲、异常停机及分阶段验证。[本轮核对记录](reports/2026-12-26-v61-autonomous-design.md)。下一项为自主模式原型评审，实施与验收状态未变。

## 2026-12-26 Harness 数字人工作台原型评审

[独立 HTML 原型](nai-harness-studio.html) 覆盖 11 个主页面，完成三档视口及主要交互抽测。[评审说明](reports/2026-12-26-harness-studio.md)。仅设计评审，不变更运行基线和验收状态。

## 2026-12-26 统一控制台重建与真实收件

开发版启动自检及 91 项桌面回归通过。真实 8796 直连在控制台列表快照中收到两条评论。8080 已恢复，内存余量不足，音画插播与恢复讲解待测。[验收证据](reports/2026-12-26-unified-inbox.md)。

## 2026-12-16 接电后本机音画验收

两轮 127 帧与 121467 采样完整播放。新增中途停止测试，实测设备进度 56454 采样、59 帧后取消并提交黑屏。真实弹幕插播与恢复讲解待事件流上线。[复测记录](reports/2026-12-16-avatar-midplay.md)。

## 2026-12-13 本轮音画自动回复与 Lite 分组加载

本机讲解可显式开启混合审核插播，按请求核验完播。开发版构建、自检及软件回归通过。加载工作集峰值下降约 41%，提交峰值上升 2.05 GiB。本轮设备播放失败，待接电后复测完播、停止和真实评论插播。[测量与验收记录](reports/2026-12-13-avatar-review.md)。

## 2026-12-13 FlashHead 本机音画复测

g.jpg 方形肖像与 8080 本机语音两轮短句完播。首轮曾断流，另一轮超限配置已增加预热前校验。新控制器 127 帧完整提交、121467 采样完播，加载时可用内存最低 1384 MiB。下一步优先测加载峰值并规划自动回复到音画控制器的正式接线。[实测记录](reports/2026-12-13-g-native-prefill.md)。

## 2026-12-13 直播提问准入与同问合并

已实现智能处理下的满队列让位及同场同问合并，保留原有审核和时效。Windows 回归 90 项通过，独立启动自检通过，现场窗口未切换。下一步评估 FlashHead 与 g.jpg 音画链路。[验证记录](reports/2026-12-13-question-admission.md)。

## 2026-12-13 高密度弹幕本地压测

修复展示历史滚动导致 16 条待审评论不可选、首批消息夹杂坏行导致断连。三轮本地压测通过，Windows 回归 87 项通过。未切换现场窗口。后续应验证满队列时新问题的准入策略，并单独测量音画负载。[压测记录](reports/2026-12-13-comment-bursts.md)。

## 2026-12-13 模型输出与澄清状态

已分离闲聊和混合业务指令，区分模型异常与人工处理，澄清到期保留原因。Windows 回归 84 项通过，独立启动自检通过，未切换运行中窗口。下一步验证密集队列并复测真实模型字段异常率。[验证记录](reports/2026-12-13-decision-reasons.md)。

## 2026-12-13 新版控制台 30 分钟真实纯语音抽测

同场限流放行 26 条，模型直接回答 18 条、转人工兜底 2 条，20 次设备完整播放。1 次模型输出结构异常被拦截，后续正常。结束后关闭自动处理、恢复 8796 直连。后续优先改进模型格式错误与澄清状态可见性，再做密集队列演练和音画验证。[报告](reports/2026-12-13-voice-soak.md) · [脱敏明细](reports/2026-12-13-voice-soak.csv)

## 2026-12-13 智能审核与纯语音播报调度

已分离模型等待与待播检查，新增最近一次智能评论的分阶段耗时。Windows 83 项通过，独立程序自检通过。现场仍为旧版。下一步切换新版，实测同场延迟和连续运行。[验证记录](reports/2026-12-13-voice-dispatch.md)。

## 2026-12-13 纯语音评论优先级与动态限流

已实现审核前排序、积压限流、待播超时和屏蔽词提示。81 项通过，独立程序自检通过。现场未切换。下一步测量 LLM、TTS 和排队耗时，复测真实互动。[验证记录](reports/2026-12-13-comment-scheduling.md)。

## 2026-12-13 纯语音弹幕回复状态

已拆分模型回答、FAQ、两类兜底、停止与失败。独立构建自检通过，运行中窗口尚未切换。下一步核对队列丢弃原因及连续互动。[验证记录](reports/2026-12-13-reply-results.md)。

## 2026-12-13 后台连续互动限流抽测

真实评论三条依次完播，模型直接回复两条、转人工兜底一条。仅一条匹配指定测试语句。需区分兜底状态、排查互动队列丢弃，并补长时运行。[抽测记录](reports/2026-12-13-live-stability.md)。

## 2026-12-13 本机纯语音分段与停止

Windows 调试版已编译。两句本机测试语音完整播放 284342 个采样，播放中和准备阶段均可取消。采用全部分段校验后连续播放，首声需等待合成。真实弹幕连续验证待做。[实测报告](reports/2026-12-13-segmented-voice-replies.md)。

## 2026-12-13 直播评论结构化决策

补齐输出示例、严格索引校验和失败分类。真实模型合成物流问题选对索引，问候结果未确认。新版已暂存，原窗口正在播报，尚未切换。[验证记录](reports/2026-12-13-chat-decision-validation.md)。

## 2026-12-13 真实后台语音完播

修复宽屏弹幕卡裁切。窗口最小化期间，真实评论经模型判断后由设备完整播放 104835 个采样。仍存在模型输出无效、语音超限，未认证无人值守。[同场证据](reports/2026-12-13-inbox-visibility.md)。

## 2026-12-13 弹幕后台调度与窗口恢复

Windows 工作台已将互动调度移到 Rust，支持窗口恢复同步和直连模式切换保留列表。最小化期间抽样 6 条进房，恢复后全部可见。真实后台智能播报待验收。[验证记录](reports/2026-12-13-background-inbox.md)。

## 2026-12-12 真实房间纯语音试播

同一抖音房间两次执行分别核验真实弹幕、固定 FAQ、设备完播和中途停止。完播 121467 个采样，停止复测在观察到 206 个已播采样后触发，37 ms 收到软件停止回执。视频和 OBS 实际采集待确认授权肖像与数据根。见 [试播报告](reports/2026-12-12-live-room-acceptance.md)。ACC 状态维持原登记。

## 2026-12-12 FlashHead 第七轮认证时钟准入

正式工作台引擎预览分离首批帧准备与已认证时钟复核。帧准备后最多等待 200 ms，保留既有取消、设备身份和失联保护。Windows 定向测试 3/3、两个原生设备静音演练通过。正式构建通过本机 8080 真实合成预览，38/38 帧提交窗口，36200 个源采样完整播放。帧准备与时钟等待分别为 22.426 ms 和 0.678 ms。详见 [第七轮报告](reports/2026-12-12-flashhead-round7.md)。冷启动与长时实时性能仍待验证，34 ACC 状态维持原登记。

## 2026-12-10 CI 红项闭环：database-writer 语义订正 + clippy 修复

此前两次提交（`f78d855`/`cf8b0fc`）的 CI 双平台都红在 workbench 门控 step 12，后续步骤（含
OpenSpec validation）被短路。逐层定位并清掉两个被短路掩盖的红点：

1. **database-writer 断言订正**：`tests/contracts/foundation.test.mjs` 的
   `native UI is not a second database writer` 从「Cargo.toml 不得含 sqlite 依赖名」改为
   「按实际写入口判断」——桌面壳全部 `.rs` 不得引用 foundation 写入口（`Store::open`/`root::open`/
   `foundation.sqlite` 等），engine 必须持有唯一写入口，V561 必须留在独立 `nai.db`。
   更正此前判断：该断言引入于 V5.6.1 基线采纳提交 `c486419`，非 V4.3 遗留；根因是手腕与语义
   错配（foundation 写 `foundation.sqlite`、V561 写物理独立的 `nai.db`，本无第二写入者）。
   双向验证：当前工作树 4/4 绿，注入含 `root::open` 的探针精确转红、删除后恢复绿 ⇒
   订正（加强语义）而非放宽。契约测试 39/40 → 40/40。
2. **clippy `-D warnings` 4 处修复**（均 `f78d855` 引入、被上式短路掩盖）：
   `v561_stream_audio_output.rs` 的 `Result<(), ()>` → 具名 `StreamAudioError`（`Display`/`Error`/
   `From<()>`，调用方只用 `is_err()`）；`v561_audition_control.rs` 3 处 `Timing`(Copy) `.clone()`
   移除；`v561_reply_playback.rs` 布尔式改 `is_none_or(|e| e==0)`（u64 等价）。全程未加 `#[allow]`。

提交 `549c96b`（断言订正）、`0d96e79`（clippy 修复）已推送，远端 sha 回读一致；CI run
`48561591322` 已触发（观测中）。本机逐项验证：契约 40/40、registry 34 ACC 不变
（2 passed/1 blocked/31 pending）、clippy rc=0、fmt 干净、逐包测试补 `NAI_V561_PYTHON` 后
全绿、整套 node 契约 12 文件 40/40、xtask `workbench_tests` 1/1、`deps::tests` 10/10、前端脚本通过。
**本机整条门控仍停在 `nai-foundation-sqlite v561` 的 symlink `os error 1314`**（本机无特权，
CI 走 `#[cfg(unix)]` 可过），后继步骤均单独验证通过，故本机无法给出整条 40/40 读数，如实记录。
见 [报告](reports/2026-12-10-database-writer-gate-correction.md)。

**CI 完成态（`48561591322`，提交 `0d96e79`）**：Ubuntu 平台首次全绿；Windows 平台 step 12
workbench 已转绿（证实上式修复生效），但暴露下一个被短路掩盖的红点 step 16
`Windows independent desktop build and smoke`——根因是本轮 `f78d855` 给桌面壳加
`autobins=false` 只保留 `nai-v561-voice-workbench` bin，冒烟脚本找的 `nai-workbench-desktop.exe`
不再产出；旧壳的 `--smoke`/`WORKBENCH_PREPARATION_READY` 靠前端 `frontend_ready` 触发，新前端不调用，
无法直接移植。修复：给新 bin 加 `--smoke [--data-root]` 轻量初始化模式（单数据根 + 默认配置写读，
不碰 tauri/设备/模型/网络），workflow step 16 指向新 bin，脚本改用新参数与 V6 语义 ready 串。
冒烟现在验证当前交付物。本机 fmt/build/clippy/完整冒烟链全通过。见 [报告](reports/2026-12-10-windows-desktop-smoke-gate-fix.md)。

**本轮修复的 CI 完成态（`48571459191`，提交 `e675eda`）**：双平台 `completed/success`。
两次完成态读数均 success、唯一查询参数 + `no-cache`、40 位 head_sha 回读一致，窗口 35.3 分钟。
逐平台按名字核对：Windows step 16 冒烟与 step 17 OpenSpec validation 均首次在 CI 跑通并转绿，
证实 TBD Purpose 归档 spec 修复同步生效。本机 symlink 特权限制不影响 CI 判定。至此 12-10
三个红点全部闭环，无遗留红点。

## 2026-12-09 AGENTS.md 瘦身（规则留存、历史迁出）

根 `AGENTS.md` 从 3415 行 / 377 KB 收敛为 107 行 / 7.7 KB：只保留项目与基线指针、工程铁律、
OpenSpec 与每轮验证流程、本机环境事实、**现行**命令（`check --profile workbench`；
portable/windows-local/full 已退役返回 `LEGACY_PROFILE_RETIRED`）与文档索引。
D01–D15、W02–W108、V48 及更早轮次明细原样迁入 `docs/agents-history.md`（只追溯，不构成指令）；
滚动进展仍以本文件与 `docs/reports/` 为准。新增约定：轮次明细不得回填 `AGENTS.md`。
无代码/契约变更；34 ACC 不变。

## 2026-12-08 弹幕自动回答兜底

change `v561-auto-answer-fallback`：开放问题停在「需人工」的三处根因修复——默认互动模式改
「混合」（FAQ 优先、未命中由文本模型按回复规则回答），混合模式容忍 FAQ 缺失/未发布，
LLM 未配置/失败/超时/输入超限自动生成拒答话术候选并随自动播报直接播出，模型判定 human 默认
播报兜底（`speak_refusal` 默认 true，已保存的 false 保持尊重）。屏蔽词/输出违规等安全守门
仍如实标记。Windows bin 串行 75 项、桌面 bin clippy(-D warnings)、前端 typecheck/测试/构建通过，
exe 已重建（22:52）。已保存「业务问答」偏好不会被改写，需切到混合才能开放问答；真机点验后归档；
34 ACC 不变。见 [实现与验证](reports/2026-12-08-v561-auto-answer-fallback.md)。

## 2026-12-08 danmaku v0.4 通用事件流消费适配

change `v561-danmaku-adapter`：danmaku v0.4.0 事件流改为通用 v1 信封，NAI 新增消费端适配器
（`v561_danmaku_bridge/adapter.rs`），按统一契约解析并映射：礼物仅 `settled=true` 结算事件致谢
（raw 连击只展示）、关注/进房会话内同一用户一次、点赞聚合单行、Subscribe/SuperChat 展示、
LiveStatus 只更新房间状态。`id` 幂等（512/120s）、generation 前进撤旧待致谢并拒绝旧代次迟到事件；
重连重读 `logs/.event_port`（`NAI_DANMAKU_EVENT_PORT_FILE` / `NAI_DANMAKU_ROOT`）并回退 11 端口窗口；
坏行只丢该行；统计经视图暴露、日志不含观众数据。直连能力改为按 kind 表，礼物自动感谢在事件流
模式放开（仅结算）。Windows bin 串行 73 项通过、实机 12s 事件流采样全部为 v1 信封、桌面 bin clippy(-D warnings)、前端
typecheck/测试/构建通过，exe 已重建（22:19）。真机点验后归档；34 ACC 不变。
见 [实现与验证](reports/2026-12-08-v561-danmaku-adapter.md)。

## 2026-12-08 点赞/关注/进房空闲致谢

change `v561-social-ack`：直连事件流的关注/进房/点赞进入社交行管线（关注/进房同昵称去重，
点赞合并计数），调度优先级 礼物 > 关注 > 进房 > 点赞，仅在设备空闲时每次 tick 插一句；
关注窗口默认 5s 最多 4 人一句，点赞达阈值（默认 20）或窗口（默认 20s，上限 25s）到期致谢一次。
话术策略扩展关注/点赞模板与窗口并沿用占位符校验；UI 新增两个自动开关（直连可用）、
进房自动问候直连放开、列表状态与预览按钮、设置卡扩展为「互动致谢」。Windows bin 串行 64 项、
前端 typecheck/测试/Windows 侧 UI 构建通过，exe 已重建（20:19）。真机点验后归档；34 ACC 不变。
见 [实现与验证](reports/2026-12-08-v561-social-ack.md)。

## 2026-12-08 回复规则与自动回复守门

change `v561-reply-rules`：弹幕卡右上新增「回复规则」抽屉（合规基线只读 + 自定义规则/屏蔽词/
字数上限/拒答话术），三层守门——屏蔽词评论预过滤跳过、生成侧内置合规基线不可覆盖、
回复出口按字数/屏蔽词拒播并标记需人工；human 决策可选播报固定拒答话术。规则经互动偏好
CAS 持久化，保存即生效。Windows bin 串行 61 项、前端 typecheck/测试/构建通过，exe 已重建。
真机点验后归档；34 ACC 不变。见 [实现与验证](reports/2026-12-08-v561-reply-rules.md)。

## 2026-12-08 一键开播与纯语音降级

change `v561-one-click-audio-live`：「一键开始本机讲解」更名「一键开播」，画面准备类失败
（CUDA/显存/内存/模型/超时白名单）自动降级纯语音直播并如实提示无画面；TTS 预热失败不降级。
新增纯语音讲稿播报（按句切分、循环、弹幕回复优先、失败即终止不自动重试）与桌面命令
`v561_live_begin_audio`（讲稿 + 弹幕桥/互动模式/智能审核/自动播报记者链，桥不可用容忍降级为仅讲稿）；
互斥守卫覆盖句间空闲期。Windows bin 串行 59 项、前端 typecheck/测试/构建通过，exe 已重建。
真机降级链路与播报穿插待操作员点验；34 ACC 不变。
见 [实现与验证](reports/2026-12-08-v561-one-click-audio-live.md)。

## 2026-12-08 音色克隆（上传+录制→服务端预设）

change `v561-voice-clone`：本机音色库 `<数据根>/voice-library/`（WAV PCM16 准入 2–60s/≤20MiB、SHA256 去重、权属确认留痕），注册为 audiocpp 模型级 `voice_presets`（保留其它键、原子写+备份、受控重启+轮询才标「已生效」）；删除含引用门禁与服务端回收。audio-cpal 新增有界录制（≤60s、16kHz 单声道 WAV，回调 try_lock 不占音频锁）。UI：设置→模型→TTS 页「音色库」卡片（列表/上传/录制试听/服务管理折叠区）。实测：WSL 216 项 sqlite 测试、Windows audio-cpal 8 项与桌面 bin 56 项、前端构建通过；真实 audiocpp E2E 注册（7.56s）+ 新音色合成冒烟（263KB WAV）+ 删除回收（14.61s，服务端列表确认移除）通过。排障发现并修正 voice_presets 模型级归属。录制真机点验与 UI 点击链待操作员；34 ACC 不变。见 [验证报告](reports/2026-12-08-v561-voice-clone.md)。

## 2026-12-08 工作台直播页重组（备播/直播合并）

同日追加音色选择：audiocpp `voice_presets`（对象映射）机制实证并登记首个具名预设 `zhizi-ref`；新增 `v561_tts_voices` 命令与音色下拉（服务端默认+预设列表）。上传/录制克隆待单独立项。

一级 Tab 减为「直播 / 设置」：备播并入直播页（讲稿+场次单卡、依赖清单与 setupReport 合并为本场状态栏徽标），复盘改为直播页内嵌卡片；主操作大号按钮（一键开始/常驻停止），逐步彩排、OBS、即时生成、弹幕演练、肖像收入折叠区。纯前端重组，无引擎/协议变更；前端 typecheck/双入口构建/布局测试通过，exe 已重建。34 ACC 不变，人工操作验收待补。见 [重组记录](reports/2026-12-08-v561-workbench-live-dashboard.md)。

## 2026-12-08 TTS 切换 audiocpp 后端（代码完成，实机验收待操作员）

ADR 0209 / change `v561-tts-audiocpp-backend`：TTS 主链路从 cosyvoice multipart 切到 audiocpp 一次性合成（`/v1/audio/speech`，GGUF CosyVoice3 q8_0）；`Config` 改 tagged `ProviderSpec` 枚举，旧配置形状解析期拒绝。全 workspace 1036 项 Rust 测试、schema 无漂移、v561 registry 校验、Windows bin 串行 47 项与前端构建通过；audiocpp 合成冒烟 1.26s。同场验收 run06：run-02 收件（event_id=36）与 FAQ 命中已过，TTS 段发现 harness 在 libtest 下无法 spawn 嵌入试听子进程——已改为 `NAI_SAME_ROOM_PROGRAMS` 指向真实 `nai-v561-audition-control`/`nai-v561-stream-audio-output`（生产同款拓扑），窗口放宽到 600s/阶段；run-03/04/06 窗口内事件流充盈但无测试评论，设备完播/停止证据仍待操作员同步发送。ACC-V561-TTS-01 保持 pending。见 [实测报告](reports/2026-12-08-v561-tts-audiocpp-backend.md)。

## 2026-12-08 同场纯语音验收 02（Blocked）

验收执行器经新的端口窗口扫描接入 danmaku 8797，但两次事件流采样（90s/30s）均为 0 行——事件流监听在线、房间上游静默。run01 因验收根目录未预创建中止（harness 写配置前需建目录）；run02 等待第一条测试评论 150 秒未观察匹配，Blocked，未触发审核/合成/设备输出。需在房间实际开播且操作员可同步发评论时重约。见 [验收记录](reports/2026-12-08-v60-same-room-voice-acceptance.md)。

## 2026-12-07 danmaku 直连存活与同源事件显示

修复 danmaku 弹窗有内容而直连列表渐空：进房/点赞/礼物等只有嵌套 `event` 键的事件此前被丢弃，现按事件键补齐类型并构造与弹窗一致的正文，列表观众列显示昵称；另发现事件流实际顺延至 8797（采集器源码确认基准端口起最多顺延 11 端口），直连默认地址改为同窗口扫描接入，首行须含非空 platform 验证拒绝冒名端口，界面显示实际接入端口。TCP keepalive、EOF 检测与 1–5 秒退避重连沿用既有实现；按规格空闲无弹幕不判断线。断线换代次后旧连接候选不可再审核。实机 60 秒采样（26 进房 + 1 评论）核对字段名与解析假设一致。Windows 原生 47 项测试、前端类型检查/构建与布局测试通过，34 ACC 不变。新增 scripts/danmaku-sample.mjs 只读脱敏采样工具。见 [验证记录](reports/2026-12-07-v60-danmaku-feed-continuity.md)。

## 2026-12-05 Rust 本机弹幕桥

私有语音彩排可开启 danmaku 回环接收，原生暂存评论进入 FAQ 审核与显式播报。回环 HTTP 和候选定向测试通过，真实采集器转发联调待验。见 [桥接记录](reports/2026-12-05-v60-local-danmaku-bridge.md)。

## 2026-12-05 授权房间离线回放增量

直播页新增计时与撤权示例，原生回放覆盖 30 秒过期、未来时间戳、失效乱序、重复、撤权和换房。目标应用及测试房间的真实权限待核验。见 [回放与核权记录](reports/2026-12-05-v60-douyin-timed-replay.md)。

## 2026-12-05 语音彩排计时收尾

首轮工作台 OpenSpec 已归档。原 FAQ 有实际设备完播和首 PCM/设备观测/终结的分段证据，另有起播后取消。见 [计时报告](reports/2026-12-05-v60-trial-timing.md)。现行验收注册表状态保持原值，下一阶段是授权房间。

## 2026-12-05 原 FAQ 审核完播

隔离对照使用已有明确文本的参考音，原 FAQ 原生控制台审核、55680 样本完播与复盘通过。新增 CosyVoice WAV 选择与更换后重填参考文本。首 PCM 精确观测和获准房间仍待验。见 [验收记录](reports/2026-12-05-v60-trial-reference-pair.md)。

## 2026-12-05 本机彩排设备补验

修复音频缓冲锁争用，原生子进程短句设备全播及起播后取消通过。上一轮原答复复验触发 TTS 单句样本上限，审核到原答复完播暂未闭合。见 [诊断与实测](reports/2026-12-05-v60-trial-device-diagnostics.md)。

## 2026-12-05 直播工作台优化规格

首轮工作台已接通备播、语音彩排、候选审核和复盘。Windows 原生失败路径已复验，真实完播及起播后的打断待验。见 [首轮实测](reports/2026-12-05-v60-live-console-workflow.md)。先执行 [工作台流程](../openspec/changes/archive/2026-12-05-v60-live-console-workflow/tasks.md) 与 [Harness 首轮](../openspec/changes/v60-harness-first-loop/tasks.md) 的候选确认衔接。随后推进 [授权房间](../openspec/changes/v60-authorized-room-and-replies/tasks.md)、[知识复盘](../openspec/changes/v60-knowledge-and-memory/tasks.md) 和 [发布验收](../openspec/changes/v60-release-qualification/tasks.md)。性能观测从首轮接线，实验和发布继续依现行性能预算分轨执行。34 项 ACC 与 M0 状态保持原值。

## 2026-12-05 视频模型与直播肖像

视频模型页改为本机识别、手动模型目录、逐项检查与应用。直播页独立维护授权肖像。参见 [验证记录](reports/2026-12-05-v60-visual-settings.md)。

## 2026-12-03 V6.0 OpenSpec 实施规划

高级音画配置增加 JSON 示例与中文说明导出，覆盖会话、FlashHead、CosyVoice 和 Qwen3-TTS。见 [配置指南](examples/live-session/README.md)。

控制台支持 CosyVoice / Qwen3-TTS 多配置、原生音画自动配置、自适应布局及视频目录引用。见 [控制台配置验证](reports/2026-12-04-v60-console-configuration.md)。

模型设置增加本地视频 Tab，视频库接通独立分类、复制导入和列表。在线推理等待真实服务适配。见 [视频设置和视频库](reports/2026-12-04-v60-video-settings-and-library.md)。

统一模型设置已增加 CosyVoice 地址、参考音频及提示词编辑，语音与视觉共用重载后的配置快照。工作台 LLM 配置共用于私有匹配和重载后的直播 AI 回答。见 [模型设置说明](reports/2026-12-04-v60-model-settings.md)。

设置页已采用左侧栏目和右侧配置布局。模型分为 TTS 与 LLM，视频库承载本机音画配置。见 [设置导航验证](reports/2026-12-04-v60-settings-navigation.md)。

工作台新增独立的 FAQ 语义模型设置和本机凭据可读性检查。真实 LLM 播报验收需要配置模型；真实抖音接入仍待核对应用和测试房间权限。

Windows 下载 MSI 默认采用 LZX 内嵌压缩。同一组四个程序重打包后减少约 26.7%，解包哈希一致。参见 [下载包实测](reports/2026-12-04-v561-msi-download-size.md)。

纯语音 MSI 已拆出视频控制程序，以独立安装位置交付三程序组合。隔离启动通过，试听控制的合并与播放中打断继续单独验证。

ADR 0208 将语音组合设为默认工作台包。视频组件独立安装到同一工作台固定子目录且不创建入口，后续重启工作台识别。原完整音画包保留在维护参数中。

语音默认包已合并到一个 EXE，试听和音频以私有子进程模式按需运行。单文件实测完播和起播后取消。视频组件的新版控制程序仍需独立构建与验收。

统一 EXE 已纳入视频控制，默认不启动视频子进程。单文件和内置视频控制的停止冒烟通过，FlashHead 真实渲染仍待设备验收。

设置新增「直播弹幕接入」，抖音、Twitch、YouTube 可分别保存应用与房间／聊天标识。配置检查只验证本机格式，正式平台权限和订阅后续接线。见 [弹幕连接配置](reports/2026-12-04-v60-chat-connections.md)。

抖音接入并行完成直播伴侣合成评论规范化与工作台静默回放。以原生 FAQ 规则验证同人追问，并以合成场景验证断线、重连、切房及同房重复。真实 SDK 订阅、房间授权与播报仍待验。见 [抖音评论离线准备](reports/2026-12-04-v60-douyin-comment-fixture.md)。

私有语音新增模型匹配已确认 FAQ。Windows 回环 HTTP 已验证匹配、无匹配和确认答案留在本地。操作员查看原始答案后手动播报，真实模型和后续设备完播仍待验。见 [语音优先进展](reports/2026-12-04-v60-voice-first.md)。

语音优先续轮已联接私有 FAQ 的完播回执与同人短期记忆。Windows 实测同参与者两轮分别完成 29760/29760 和 45120/45120 样本，异人澄清与播放中打断继续补验。

2026-12-04 起按 ADR 0207 优先交付本机语音 Harness。首切片接通私有试播中的已确认 FAQ 朗读。同人两轮、设备完成与打断为下一道验收，之后接入有依据的 LLM 回答。抖音只读弹幕能力并行核权，视频呈现暂缓。见 [语音优先首轮](reports/2026-12-04-v60-voice-first.md)。

2026-12-04，桌面和原生控制已接通本机声音演练的答复票据与定向撤销，授权绑定本次本机讲解。实际设备撤销和原稿归位仍待验。见 [原生票据与复验范围](reports/2026-12-04-v60-automatic-reply-permit.md)。

本机自动回复演练已接入授权、事件代次、单槽候选、期限和撤销。工作台可提交模拟事件观察 FAQ 决策。本轮候选只供演练界面查看，正式媒体授权与自动回复仍在活动 OpenSpec 中。见 [演练准入记录](reports/2026-12-03-v60-faq-event-drill.md)。

本场 FAQ 新增只读预判，复用正式 FAQ 判定逻辑，显示可答、澄清或转人工及资料修订号。自动回复仍待授权事件、任务撤销和设备实测。续轮以匹配的 Python 3.12 环境补齐两项 IPC 复验，Windows 引擎全量库测试 133 项通过、9 项显式跳过。

本场 FAQ 已接入手动标识参与者的短期追问。设备确认答案播完后才建立该参与者的主题，原稿续播期间可再次插问。跨人、过期和不匹配回执经定向测试；Windows 真实音画两轮仍待验。见 [追问配置与证据](reports/2026-12-03-v60-faq-follow-up.md)。

本机场次工作台支持保存、读取、复制和按已保存讲稿启动。最多保存八个场次，既有单草稿为第一项。副本保留来源讲稿及 FAQ 修订号，可独立编辑。参与者短期记忆仍在首轮任务中。见 [场次草稿说明](reports/2026-12-03-v60-local-scene.md)。

正式场次先接通本机已确认 FAQ。原生工作台加载单数据根的 FAQ 文件，播放已备内容时可显式查询。命中复用现有语音插问和句级归位，未命中转人工并继续讲解。场次草稿管理、自动回复与同人记忆仍在活动 OpenSpec 中。见 [配置与验证](reports/2026-12-03-v60-confirmed-faq.md)。

私有试听真实设备复验定位到流式句尾回执晚到与欠载。私有短句在整句校验后播放，Windows 设备完成 35520/35520 样本，准备阶段打断返回取消。本轮增加起播状态，Windows 原生控制子进程在确认设备已播放 442 样本后收到停止请求，181.59 ms 后返回软件取消。硬件静音、私有口型和正式场次 FAQ 归位仍待验。见 [Windows 实测报告](reports/2026-12-03-v561-windows-setup.md)。

私有试播首个增量按 ADR 0206 接通。工作台提供本机试听、打断和独立示例提问。Windows 原生实测完成 A 款规格及代词追问，展示同一作用域的答案依据。正式场次资料、自动语音、音画归位及试播口型依旧待验。

建立四个待实施变更，顺序为首个本机 Harness 闭环、版本化知识与跨场记忆、获准房间与双通道回复、分级长稳与发布验收。首轮以已确认 FAQ、同一参与者两轮追问、失败转人工和实际播出后归位为端到端判据。V5.6.1 首次预热待机、真实短句试听和 FlashHead 目标机基线沿现行验收继续。采用 ADR 与正式验收登记为首轮任务，当前代码和验收状态按现行基线管理。见 [V6.0 实施顺序](数字人直播工作台-V6.0完整设计方案.md)。

## 2026-12-03 本机一键讲解

工作台主按钮已将准备数字人、准备原稿和本机播放串成一次操作。Rust 宿主根据当前请求的成功回执推进，停止、失败或断连后清退余下阶段。逐步彩排入口保留。4 项宿主与 1 项界面定向测试、Windows 桌面离线构建通过。隔离未监听 TTS 端口的原生点击只出现预热失败，没有备播或播放目录。场次保存、FAQ 自动语音及真实音画归位仍待续验。见[执行任务](../openspec/changes/v561-one-click-show/tasks.md)。

## 2026-12-03 Windows 首轮安装准备

续验实际 CosyVoice 短句一次，PCM 结束回执通过，保存 1.16 秒 24 kHz 单声道 WAV；首 PCM 10396 ms，TTS-01 等待听感核验。启动诊断由 TCP 连通改为有界直连健康回执，区分忙碌和错误服务。最新可用提交内存 3.83 GiB，SETUP-01 仍阻塞。

现行音画桌面接通 V5.6.1 单数据根，运行目录与可写数据分开。修正版三程序 MSI 默认交互安装至第一次显示工作台耗时 39.678 秒，日志确认每用户安装无需提权。安装版逐项识别不可达语音端口、缺权重和未运行 OBS，SETUP-02 通过。原生设置页已验证越界拒绝、日志及合法导入，SETUP-03 通过。SETUP-01 仍受当前 6.24 GiB 可用提交内存限制，首次预热至待机待验。注册表依 ADR 0195 对齐 Fun-CosyVoice3-0.5B，当前 2 passed、1 blocked、31 pending。见[首轮报告](reports/2026-12-03-v561-windows-setup.md)。

## 2026-11-23 独立输出的画面缓存与音频门控

11-24 分钟级选配已实现，保持同设备及 96000 样本环形缓冲，单场可放行 128 句、90 秒源语音及 120 秒总期限。两句准备失败后改用单句 64 轮；隔离录像正常封口 29.60 秒，但第 15 轮本机只选出 27/28 帧，转发未完成，分钟级验收不通过。用户反馈说话时脸部模糊，已按动态画质失败记录。录像及窗口均为原生 768×768，抽帧可见嘴周细节下降。下阶段先同帧核对编码前、回环和 OBS 三处，再复验画质与连续帧。34 项正式验收不变。

11-24 同场次有界多轮已接通。OBS 配置可选 repetitions，默认一次，本阶段累计最多 32 句及 20 秒源语音。Windows 原生控制三轮六句完整播放 161280 样本、转发 168 帧，跨轮设备间隔均 218ms，OBS 有效画面 7.8 秒无额外黑场。129 项定向测试、前端和引擎构建通过。桌面打包组合与分钟级长稳另验，34 项正式验收不变。

11-24 两句真实备播在同一独立 OBS 场次自然完播。准备各 10.806/13.164 秒，播放 57600/57600 样本、转发 28/32 帧、零模型调用，单设备句间 215ms。45.03 秒录像正常封口，20.221–22.854 秒人像连续、有两段语音；按阈值录制中的语音静默为 660ms，独立记录。待同租约较长连续播放与 OBS 长稳，34 项正式验收不变。

11-24 修复版独立 OBS 单句自然完播通过：设备 50880/50880 样本，选中并转发 53 帧，播放零模型调用；录像实测有画面及声音，正常封口后再按播放被拒绝。四句复验首句触发准备期限，后续改用短句完成本轮；较长连续输出、四句自然完成和 34 项正式验收不变。

11-24 自然完播复验：桌面短句自然完成，设备核对 59520/59520 样本。点击因桌面并发输入延迟，OBS 已被 120 秒计时器停止，录像为黑场静音。修复首次启动日志目录竞态、收到停止回执仍能启播的问题，并在录制停止时撤销 OBS 媒体。下一次先准备讲稿再启录，补同一入口实际自然完播。长稳需同一场次租约下连续播放，不能用录制空档或短片拼接代替。

11-24 隔离新版 Windows 工作台实测：四句备播完成，缺启录回执时界面明确拒绝，隔离 OBS 启录后同一讲稿成功发送，桌面停止后显示已停止。OBS 正常封口 48.10 秒，录像内 17.021–30.521 秒为连续非黑画面，包含语音，随后切黑静音至封口。待自然播完及较长录制验收，34 项验收状态保持原样。

11-24 工作台新增独立 OBS 备播开关、回环地址和发送状态，复用同一播放设备与停止入口。引擎要求端口匹配的单场启录回执，界面保留普通本机播放。待从 Windows 工作台完成点击启停、缺回执拒绝和连续录制。34 项验收状态保持原样。

11-24 OBS 接收端退出隔离验证通过。确认隔离 OBS 已录到人像与语音且随后进程退出，主设备以同一进程完成四句、348480 样本及 363 帧，断开后再约 11 秒写出正常完成报告。待接工作台启停与长稳；未验证编码器自身崩溃或 OBS 重连。

11-24 用户确认原尺寸四句复验片符合要求，口型、清晰度及换句观感人工通过。后续转入独立源主动停止与生产进程骤停实测。

11-24 主动停播已通过真实备播隔离实录。场次租约显式撤权触发黑场与静音。进程强杀早期用例只验证到期逻辑，最终实测在旁路 `missing selected frame` 拒绝后未注入强杀；先解决首帧连续性交付，再做完整断连实录。

11-24 修复首个向前时钟合并时丢第 0 帧，媒体定向测试 16 项通过。独立 OBS 已录到真人像和口播后强杀生产探针，约 555ms 后持续黑场和静音，正常封口。待验证 OBS 断开时主播放隔离，以及工作台和长稳。

11-24 人工反馈口型与声音基本同步，发现三处换句黑场和第一句脸部模糊。正常换句改用可撤销的静音待机形象，原尺寸 768×768 隔离录制四句 14.00 秒、350 帧，三处换句未检出 100ms 以上黑场。旧录制有效人像 288×288，抽查对照显示缩放使局部额外软化；新版观感待人工复核。

11-24 同一四句备播对照达到设备句间目标：提前单实例顺序生成约 28.0 秒，播放阶段零模型调用，13.36 秒、334 帧。设备句间 201/218/217ms，隔离 OBS 原始流对照无新增 100ms 以上静音，句间仍有短黑场。人工听看与生产启停待验。

11-24 多句 OBS 丢声复测改善：黑场由单调时钟定速，等待下一句继续供流。四句 12.96 秒、324 帧，35.13 秒隔离录制中未再检出新增 100ms 以上静音，后续音频标记落在一致的 2.355 秒平移上。首个发声阈值仍相差约 43ms，句间实际等待 3.10/3.47/3.00 秒，人工听看和连续体验仍待验。

11-24 四句真实脚本首次接通单编码器与单 OBS 源。单设备完成 13.88 秒业务音画、347 帧，句间 2.866/3.334/3.512 秒。37 秒隔离录像正常封口，但存在句间黑场和独立 OBS 录制额外静音，连续体验未通过。优先对齐原始流与 OBS 多句时间戳，再缩短生成等待。

11-24：真实口播探针可在 GPU 就绪后等待隔离 OBS 本次启录确认。隔离录制可显式配置有界回环等待，避免冷准备期间媒体源提前退出；17 项握手配置检查通过。

11-24 真实短录制首验未通过：一句原生口播已完整播放 57600 样本及 60 帧，独立 OBS 已同时取得真实画面和语音，但旁路报选帧超时，录像出现截断、画面迟到和冻结。下一项修复旁路会话结束与选帧超时的边界，记录独立编码提交及捕获时间，再复测句首尾。

11-24 复验已修正旁路正常收尾。诊断预览停留之前交付完成回执并关闭帧通道，真实短句 61 对、58560 样本正常提交，FFmpeg 排空耗时 29ms。OBS 仍出现画面晚于声音和冻结，进入原始流与录制对照。

11-24 同次 UDP 留存证实编码流完整解码 65 帧及双段语音，直接捕获的 OBS 录像截断后半句。用相同流加 3 秒黑场静音引导及 2 秒尾部，预生成后定速重放，隔离 OBS 录到完整语音活动区间，画面在首个非静音前约 248ms 出现，黑场尾部正常。待把引导接入实时独立源及复测，10–20 秒任务仍未验。

11-24 实时引导通过单句短验。Windows 本机生成并播放 57600 样本和 60 帧，独立 OBS 完整保留真实口播两个发声区间，动态区无 500ms 以上冻结，句后返回黑场。10–20 秒连续播放和人工口型仍待验。

生产播放的正常完成样本数已接入编码排空。只在相同会话确认正常完成后补足不足 40ms 的最后一块，保留原样本；Windows 定向测试通过，真实录制待验。

11-24：独立编码器新增两秒有界正常排空，结束输入后等待 FFmpeg 完成双轨编码。Windows 回环夹具完整解码 75/75 帧；主播放正常完成回执、非整块 PCM 处理与真实 OBS 尾音仍待接入。

11-24：原生口播探针新增显式 OBS 回环选项。独立线程消费真实播放的联合订阅，匹配设备时钟及会话，按 960 样本配对写入私有编码管道；错位或缺帧停止旁路。真实业务 OBS 录制及客户端接入待验。

独立编码器改用继承 stdin 交错输入画面和 PCM。Windows 本机夹具回环产物 2.92 秒，实际解码 H.264 72 帧及 24kHz 单声道 AAC。正式口播订阅接线及 OBS 实录未完成。

独立 FFmpeg 编码器使用合成音画跑通 Windows 本机 MPEG-TS，双轨实际解码。原始输入使用临时 TCP 回环，仍缺对端认证，保持测试专用。生产采用私有媒体输入后再接真实口播及 OBS。

独立 OBS 旁路具备同源样本对齐内核。校验会话、设备代次、连续 PCM 偏移和容量，按设备时钟换算 16 kHz 帧位置到 24 kHz PCM。Windows 定向 2 项通过，旁路消费装配与实际编码传输仍待交付。

同一次播放的帧与 PCM 已合并订阅，共用撤权状态。PCM 溢出停止两路待取交付，主播放继续。Windows 流播放 15 项通过，跨进程消费者与 OBS 仍待装配。

生产语音输入新增可选单次 PCM 观察，与画面绑定播放会话及设备代次，并提供源样本偏移。旁路满时关闭该旁路，主设备提交继续，消费时检查取消。Windows 相关 15 项通过、显式性能分析 1 项未跑。尚待跨进程装配和真实 OBS。

生产播放新增可选单帧观察入口，保留校验凭证及设备时钟身份，队列满时丢掉本次快照，不等待消费者；交付前复检期限及任务状态。Windows 相关 14 项通过、显式性能分析 1 项未跑。PCM、跨进程传输及 OBS 尚未挂接。

生产音频执行器故障注入通过：已实际播放 771 个样本后强杀隔离执行器，根侧返回 IO_FAILED，时钟通道断开且无停止回执。该结果覆盖设备进程与根时钟边界，未录制工作台窗口，也未接入独立 OBS 生产输出。

生产流播放发现设备时钟发布端断开被当作暂时无观测。已在产线消费循环分开处理，未收到匹配会话的停止回执就断开时立即走取消与黑屏，失败原因记录 CLOCK_DISCONNECTED。Windows 引擎编译及现有 5 项相关时钟测试通过，生产故障注入和独立 OBS 仍待验。

隔离 OBS 主动停播已验，正常结束、断连与主动停播分别报告。停播后约 62 ms 持续黑屏、43 ms 持续静音，剩余 26 帧未播。诊断指令从帧管道发送，真实工作台 P0 仍需独立控制路径。

诊断传输加显式完成计数，意外 EOF 立即撤权。Windows 原生定向 8 项通过，正常 168/168 帧；隔离 OBS 串行复测强杀后约 62 ms 持续黑屏、44 ms 持续静音。仍待工作台主动停止和真实生产接线。

隔离 OBS 补验独立诊断供帧进程强杀：4.90 秒录像正常封口，强杀后约 1.34 秒持续黑画、约 1.62 秒持续静音，和暂停供帧的结果接近。诊断传输将进程强杀与正常关输入均观察为 EOF，已排队媒体仍继续播放；后续需显式结束凭证区分正常排空和断连撤权。真实主线进程与主动停播另验。

隔离 OBS 首次同时录到诊断窗口和进程测试音。4.80 秒录制正常封口，暂停供帧后约 1.30 秒进入持续黑画、约 1.57 秒进入持续静音，两者包含已排队媒体。此证据只覆盖供帧暂停，主动停止、生产端强杀和生产 PCM 尚待实测。

隔离 OBS 启动器新增显式诊断捕获，窗口和音轨必须指向同一标题，启录前核对 E 盘进程路径、PID 和唯一窗口。14 个配置场景通过，仍待启动隔离实例录制。

Windows 原生共享帧诊断实测：正常收尾显示 168/168 帧；供帧暂停及输入断开均在已经提交窗口帧后失败关闭。从最后一次发送或关闭输入到进程退出分别 2.109 秒及 1.281 秒，包含设备和进程清理，不作为 OBS 切黑或静音时延。实际 OBS 和主动停止／生产端强杀仍待验。

诊断音频执行线程已独立复检 500ms 选帧期限。窗口循环卡住时，音频执行无需等待窗口清理即可拒绝继续提交。Windows 诊断定向测试 2 项通过，设备及 OBS 断流实测仍待执行。

Windows 独立音画诊断已消费共享帧校验凭证并接通选帧租约。超时退出，关闭音频许可后提交黑帧。Windows 诊断二进制编译及既有完成判定测试通过；实际断流、设备尾音和 OBS 录制待验。

调度器新增已选帧导出，按设备时钟选帧、保留已有校验摘要并拒绝重复序号。Windows 媒体定向测试 15 项通过。独立输出生产接线仍待完成。

Rust 回调接口已验证超时或主动停止时主动清零调用方的画面和 PCM 缓冲，PCM 代次不符时静音。下一步连接按设备时钟选中的生产帧与同会话 PCM，再验证 OBS 实录。

独立输出状态仅保留最近一张校验通过的帧，读取画面与放行音频时均复检租约。无首帧、超时或停止时拒绝输出，迟到帧无法恢复已撤权实例。Windows 媒体定向测试 14 项通过。独立进程的真实帧与 PCM 接线、下游缓冲清空及 OBS 进程骤停录制仍待验。见[报告](reports/2026-11-23-v561-frame-lease-core.md)。

## 2026-11-22 显示区域门控交付核对

复盘311ms尾样本，91ms在上一句设备结束到下一句入口之间，220ms在下一句入口到首样本之间，已校验预取命中。补齐最终待机提交后的零客户区复检，2项定向测试及clippy通过；真实最小化仍待验。

WSL重启后CosyVoice健康且空闲，Windows可用提交17.71GiB，WSL仍约15GiB。新版真实短回归303.654秒原生通过，三问自动归位、63次复播、停止74ms无迟到恢复。隔离OBS正常封口，305.50秒完整解码9165帧，仅检出初始绑定和主动停止黑段。63个缓存句间最大311ms，1个超300ms，性能门未过；受控最小化及30分钟联合仍待验。见[报告](reports/2026-11-22-v561-window-area-guard-status.md)。

按顺序补验仍受7.66GiB提交余量限制；零模型原生UI测试因输入几何不可用/用户输入检测未完成，保留not_verified。仅调整UI测试维护期限，不改变生产模型45秒期限。L06e7及OBS短回归继续待验，不误标完成。

新体验包已补通过零模型原生IPC故障1项（TTS不可用/忙碌停止，1.42秒）；供应商/GPU调用0。完整音画复验因当前7.8GiB可用提交空间低于既有16GiB前提暂未启动，等待释放资源。该IPC检查不授予零区域故障或OBS通过。

5分钟同步记录将一类长黑段定位到原生客户区0×0、提交缓冲区仍非黑；已实现取消共同任务和明确反馈OUTPUT_WINDOW_UNAVAILABLE，不以失焦判断不可见、不自动恢复。5项定向测试及lib clippy复跑通过。修正故障测试错误断言，保留失败报告；真实完整故障验收仍未通过，上次零模型测试没有完成回执。下一步受控最小化验证与有效显示状态OBS短回归，L06/34ACC/M0不升级。见[报告](reports/2026-11-22-v561-window-area-guard-status.md)。

## 2026-11-19 30分钟原生混合通过，OBS捕获长黑段待定位

人工反馈已澄清：用户看到的是后续色条/灰色遮挡探针，未观察此前正式人像窗口，不能据此归因正式黑屏。探针标题及诊断捕获目标已与数字人窗口分离；后续优先同步实际像素见证与短复现，不再要求回忆未观察窗口。正式录像黑段仍未解决。

首轮208.64秒在原稿准备失败，保留原记录并补齐逐句安全原因/阶段/耗时与共同Operation状态；2项定向测试、clippy及引擎构建通过。诊断版第二轮原生1项通过，混合1801.445秒，3次真实问答/自动归位、497次完整复播、31,012,800样本一致；gap最大285/P95=248ms，停止软件回执61ms且无迟到恢复，同worker/窗口。隔离OBS自动正常封口，1803.20秒/54096帧完整解码，但检出约599.933和570.467秒等长黑段，故联合验收仍未通过，不归档L06、不升级34ACC/M0。零模型WGC/BitBlt受控遮挡短探针均无稳态长黑，未据此更改默认；待核对锁屏/熄屏/最小化状态，再定位真实显示与捕获边界，不先重跑长稳。见[报告](reports/2026-11-19-v561-mixed-native-public-capture.md)。

## 2026-11-19 隔离OBS失败正常提前停止闭环

L06e5完成：固定本地Lua看门狗、本次nonce、实际录制停止事件与日志/进程核对接通；启动器可监测验收进程，在失败退出/完成后finally正常停止。8项边界检查、两次真实短录制（错误nonce拒绝、模拟失败码7自动封口、重复停止）及完整解码通过。未调用模型、不改用户OBS或桌面包。L06整体及34ACC/M0保持未完成；下一步重跑默认512生成余量下的完整30分钟真实混合/OBS，保留旧截断失败。见[报告](reports/2026-11-19-v561-isolated-recording-stop.md)。

## 2026-11-18 30分钟尝试在第10分钟截断，修复生成余量

长稳第二问返回RESPONSE_TRUNCATED（256 token），harness715.90秒后结束，30分钟未通过。失败前176次完整复播样本一致，gap最大248/P95=233ms、无超300ms；保留约10分钟短程证据。已将实时LLM生成额度配置为默认512/范围256–1024，朗读32字、网络15秒/整体45秒不变，截断明确拒播/不重试。同问题真实短链101.08秒通过，51840样本全部消费、停止61ms无恢复；这不替代长稳。7项定向Rust、5项Node、相关构建/clippy通过，新独立包已准备。L06仍待完整30分钟；先完善隐藏OBS失败中止控制。34ACC/M0不变。见[报告](reports/2026-11-18-v561-30min-truncated-reply.md)。
## 2026-11-18 重复像素SHA消除，八次句间余量改善

阶段诊断定位为帧覆盖预缓冲前重复SHA；新增不可变owned帧凭证，保留内容校验与全部动态准入，未降低画质/预缓冲或放宽预算。八次真实候选gap172–233ms，中位基线280→204ms（约27%），首包等待140→77ms；候选句子38帧、基线30帧，并非同音频字节AB，不作精确因果或长稳声明。调度10/资产8项及真实设备诊断、原生基线/候选通过。新增单脚本录制握手，6项边界检查及独立20秒OBS启动诊断通过，ready约71ms，修复手动操作30秒空档。L06总体仍待候选完整混合/OBS及30分钟长稳；旧失败保留，34ACC/M0不变。见[报告](reports/2026-11-18-v561-audio-transition-profile.md)。
## 2026-11-18 公共窗口复用与5分钟混合/OBS验收

修复插问时关闭/重建公共窗口：LLM等待、真实回答、原稿恢复沿用同一窗口，等待显示有效静态图且保持取消。302.508秒混合段三次真实问答、65次零生成缓存复播、停止62ms后无恢复通过；同worker/窗口。隔离OBS320.07秒正常封口/完整解码，问答与停止均覆盖，初始绑定/主动清黑外无检出黑屏；混合尾部约12.6秒复播未被录到。用户确认24秒首轮实录音画与同步可接受。句间P95=297ms、最大314ms（1/65超300）仍未通过全样本门；30分钟混合长稳未执行，L06保持未完成，34ACC/M0不变。下一步先定位尾延迟并修正录制握手覆盖，再做更长时真实使用。见[报告](reports/2026-11-18-v561-mixed-reply-window.md)。
## 2026-11-18 Agnes真实问答与自动归位已贯通

L05完成：Ask窄命令、已存Agnes模型显式一次性导入、共享45秒取消链、短回答校验和UI提问入口接通。保留原稿准备超时和连接超时失败；修正实时问答固定3秒建连截断后，独立真实正文及166.96秒原生整链通过。Agnes4594ms，回答后同worker新epoch恢复第二句，58560样本全部消费、恢复零生成；等待中停止软件回执43ms且无恢复。19项策略/契约/宿主/调度、3项HTTP取消与7项Node、相关构建及生成检查通过；新增连接预算边界测试已通过。供应商尝试4次（成功2、失败/取消2），金额unknown。新桌面壳已构建并成套放入独立体验包，未更新旧运行版；下一步L06持续混合负载/人工等待体验与OBS。34ACC/M0不变。见[报告](reports/2026-11-18-v561-llm-reply.md)。
## 2026-11-18 真实插播回答与按句恢复通过

已有回答文本的 Windows 原生整链 1 项通过（194.27秒）：首句消费后插播、回答完成自动恢复第二句、同 worker/新 epoch/原稿恢复零生成；124800 样本全部消费。等待中 Stop 软件回执142ms，后续无恢复。仅固定回答，不是LLM/主观音画/OBS或长稳通过；本地TTS总量4–5次，无云调用。L04b完成，下一步L05真实LLM入口，再L06混合负载与OBS；未更新安装版，34ACC/M0不变。见[报告](reports/2026-11-18-v561-reply-native.md)。
## 2026-11-17 插播与按句恢复已装配root，真实验证待释放内存

新增明确的已有回答文本私有命令，root通过实际设备完整回执更新句游标，单实例回答后按剩余原稿消费；用户Stop清除恢复意图，插播让位保留。326消息生成无漂移，19项定向Rust、3项Node、构建及clippy通过。独立原生组合已准备，但可用提交12.35–14.08GiB低于16GiB加载前提，GPU/模型均未调用；L04b不得授实测通过。下一步验证第二句插播归位及等待中停止，再接LLM入口。没有新Tauri按钮或AI问答成功声明，未更新体验版，34ACC/M0不变。见[报告](reports/2026-11-17-v561-reply-root-assembly.md)。

## 2026-11-17 问题任务契约与单槽调度内核完成，生产装配待接

L03及L04a完成：新增问题/结果/恢复意图Protobuf，正式325消息生成无漂移；引擎独立单槽状态机与完整句游标覆盖取消、迟到、期限、身份/过期/失联及部分样本拒绝。7项调度、4项契约、1项真实TS/Python编解码通过，clippy/strict/注册表通过。root未装配该内核，无问答入口或自动归位声明，34ACC/M0不变；未调用模型、未更新体验版。下一步L04b接真实计划身份、逐句设备完成回执和插问取消/按游标恢复，再L05真实LLM、L06Windows混合负载。见[报告](reports/2026-11-17-v561-question-coordinator.md)。

## 2026-11-17 用户选择完全本机等待，转向回答/归位主线

用户明确接受新回答等待数秒，ADR0205限定旧3秒硬门适用范围，保留历史失败及既有取消/缓存预算。核实正式worker已启用块级和VAE编译，FP8/图/TRT旧结果无两倍证据，不再重复微调或启用外部GPU。新活动规格v561-local-waiting-reply已strict；L01/L02完成：生成或播放的真实说明、单调已用时间、结束清理、已备来源分离与停止可用。5项UI及TS/Vite构建通过，未更新桌面体验版、0模型调用。L03契约/游标→L04 root单槽取消/恢复→L05真实LLM→L06持续混合验收未实现，下一步从L03推进，不称当前手填文本是AI回答，不升级34ACC/M0。见[报告](reports/2026-11-17-v561-local-waiting-reply.md)。

## 2026-11-17 实时新回答可行性下界失败，停止用缓存验收替代

单worker/单TTS真实缓存讲解→显式停止→未缓存回答→显式恢复，两轮功能完成（原生141.14秒），5次本地TTS/0云付费/复播0调用。768/4不含LLM首声下界6467/6584ms，生成供给RTF2.459/2.444、计算RTF1.613/1.597，3秒和持续实时容量均未通过；队列不能弥补供给赤字。采样显存最大12396MiB、GPU频率最高2640MHz，可用提交最低2.67GiB，不把原因单归低频。诊断/3项判据测试/clippy通过；实验轨不改34ACC/M0，不更新体验版。并行缓存/生成、LLM自动插问和自动归位仍未实现。下一步优先证明同画质后端至少约2倍计算提升，否则明确部署/等待模式决策，再集成调度，停止重复缓存短片。见[报告](reports/2026-11-17-v561-fresh-reply-feasibility.md)。

## 2026-11-17 静态待机短程OBS闭环

最终代码原生整链及120.07秒隔离OBS完整解码通过：两轮首声1780/563ms、句间202/185ms，自然结束/重播无非预期黑区；两次主动停止和worker失联按预期清黑。OBS定时器正常停止封口，3次本地生成/复播0调用；另一次接入等待超时3次调用保留。累计22次本地调用，0云付费。短程静态待机规格收尾，不覆盖四句/30分钟尾部gap失败，不升级34ACC/M0，不声称体验版已更新。下一步成套更新体验版，再定向解决长稳尾部衔接；真实AI插问仍单列未完成。见[报告](reports/2026-11-17-v561-prepared-standby.md)。

## 2026-11-17 静态待机工程实现与自动回归通过，OBS可见性复核待补

新增经SHA校验的独立静态Image/View，绑定控制代次、最短TTL及worker存活；自然完成/等待回退，停止/取消/失联清黑，显式恢复先重绘再开设备。待机停止按钮可用，渲染统一源尺寸，说明公共输出窗口需保持展开。22项Rust、3项UI、类型检查/前端构建、clippy及最终两句原生通过：首声1815/723ms，gap187/236ms，停止20/73ms软件回执，真实worker退出不可用。四句曾有328ms偏差，未被两句覆盖。总16次本地生成，失败保留，未更新体验版。前一OBS录像仍有黑区且窗口被最小化；最终准备态快照可见，但最终全路径可见窗口OBS复核未做。活动规格保留，下一步只补短程可见性/自然衔接/停止，不直接重跑长稳；34ACC/M0不变。见[报告](reports/2026-11-17-v561-prepared-standby.md)。

## 2026-11-17 优化组合30分钟功能完成，黑屏与尾部衔接待修

173轮692句、30分7.875秒功能完成，5次本地合成/0重播调用；首声最大1204ms全部通过。519个gap中53个超300ms，中位260/P95 327/最大421ms，性能仍失败。38058/38060源帧提交窗口，提交表现改善；真实33分33秒OBS副本完整解码，却发现轮次切换约0.5秒反复黑屏，不能授视觉连续性通过。隐藏OBS在保存验证副本后清理，正常停止按钮未验；用户Esc终止Computer Use，已停止界面操作。下一项规格化自然完成/轮次切换稳定待机与有界衔接，保留故障清黑，再做短程验证；不重复盲跑长稳、不降画质。完整34ACC/M0不变，体验版未替换。见[报告](reports/2026-11-17-v561-optimized-soak.md)。

## 2026-11-16 优化构建正式进入常规dev，短程体验预算通过

新增父等待与音频分阶段计时，native-05四句两轮首声2560/675ms、gap171–204ms，538/538源帧提交窗口，停止62ms软件回执及新epoch恢复通过。首次会话1984ms由spawn858ms/设备1070ms等解释，未复现前轮6714ms失败，长期首声分布仍待验。OpenSpec规范后应用dev包opt-level=2，普通构建SHA与实测候选一致；12单元/1真实原生、clippy通过。5次本地生成，重播0调用，未更新体验版。下一项优化组合30分钟+独占OBS和首次启动分布；AI插问随后，34ACC/M0不变。见[报告](reports/2026-11-16-v561-playback-optimized-build.md)。

## 2026-11-16 资源恢复后真实播放通过，首次会话启动仍超预算

同一优化候选native-04真实四句两次完成，六个device gap187–235ms，528/528源帧提交窗口；停止62ms软件回执、新epoch恢复和改正文拒绝通过。5次本地合成，重播0调用。首声6714/633ms，首次未过3秒，独立预算仍failed；约6261ms在首句play-entry之前，已补连续会话spawn/pipe/OpenScript计时；无PCM三次启动355–1127ms，未复现6.26秒冷首次等待，下一步带阶段指标复验冷首次，不能把缓存热点改善冒称全部达标。未激活体验版，未重复30分钟/OBS，34ACC/M0不变。见[实测补录](reports/2026-11-16-v561-playback-cpu-profile.md)。

## 2026-11-16 缓存播放CPU热点已定位，优化候选待音画复验

768像素转换原构建三组P50 20.5–21.4ms，应用opt-level=2候选0.193–0.210ms，约减少99%；已加入设备准备/转换/窗口提交有界计时，保留原媒体检查。颜色/CPU2项、缓存9项通过，候选构建完成；E盘现有依赖恢复OpenSpec strict及34ACC注册表检查。未修改默认构建或更新体验版。CosyVoice已恢复；首次冷参考合成超45秒，第二次热TTS准备通过但视觉准备超240秒，三次证据保留；最后一次准备通过但内容超时，仍未进入播放。生成时实测GPU180MHz/约21W、可用提交约4.2GiB，待用户核实供电和释放资源。真实首声/gap/显示改善仍未验证，不能据微基准升级验收。下一步先定位视觉导入/权重/编译预热与成功环境的差异，恢复准备后再四句+停止/恢复真实对照，再决策激活与OBS长稳。见[测量报告](reports/2026-11-16-v561-playback-cpu-profile.md)。

## 2026-11-16 长稳留存证据收尾

2026-11-12原生重播1810秒、151轮604句功能完成，重播0模型调用，首声最大1634ms；453个gap中240个超过300ms，最大425ms，性能仍失败。独立评估器与3项测试通过，程序/配置指纹未变。OBS分段外部操作已获用户确认，不授予连续30分钟录像通过。下一步先定位缓存消费/显示/设备握手并评估优化构建，再补性能与OBS，随后真实AI插问归位；34ACC/M0不变。见[最终记录](reports/2026-11-12-v561-prepared-soak.md)。

## 2026-11-12 OBS短片人工验收通过

用户已确认11.6秒真实OBS录像“开头完整，音画可接受”。短程已备讲解的工程与本段主观证据闭合；未增加模型调用。后续未完成项为30分钟连续验收、插问未命中生成/失效与归位，34ACC/M0不变，OpenSpec整体仍活动。见[人工补录](reports/2026-11-12-v561-prepared-obs.md)。

## 2026-11-12 已备会话常驻输出与真实OBS音轨修复

已备计划发布后创建非置顶公共窗口并在重播间保留，固定标题/空闲消息泵/停止清黑/退出释放已接通。真实OBS发现临时窗口音轨重绑和上层Tauri进程树全静音，最终改用control直接音轨，151.7秒实录确认有人物与声音，11.6秒完整讲解样片已交人工反馈。最终两次首声1838/633ms、gap172–237ms、停止51ms软件回执，0重播模型调用；本轮受控15次本地TTS、0云付费，失败记录保留。9资产Rust/Windows整链1/邻接Node8、clippy和生成/规格通过。人工听感、插问归位及30分钟仍未闭环，34ACC/M0不变。见[报告](reports/2026-11-12-v561-prepared-obs.md)。

## 2026-11-12 已备四句短程性能门通过

单个未来句的完整验证快照（256MiB可配置）及就绪PCM块不再额外sleep10ms已交付。最终768/4两次四句首声上界1529/624ms、gap186–251ms全部低于300ms；播放中停止41ms软件回执，显式恢复新epoch，重播0模型调用。三轮共15次本地TTS、0云付费，保留前两轮310/311ms失败。9资产/计划+2音频Rust、6相邻Node+2预算检查、生成/clippy/OpenSpec通过。只授短程已备来源，34ACC/M0不变。下一步人工体验/OBS，再接插问归位与30分钟；见[报告](reports/2026-11-12-v561-prepared-verification-prefetch.md)。

## 2026-11-12 四句已备整段播放工程闭环，连续性能仍待优化

有界整段原子准备、统一复检、同窗口/设备四句消费已接通；独立768/4真实验收完成两次重播、播放中停止及新epoch恢复，5次本地TTS（预热1+正文4）、重播0调用，199680样本完整。首声上界1914/647ms，停止41ms软件回执；gap279–408ms仍超300ms，不称无缝。7项Rust与匹配契约/UI/互通、构建和生成无漂移通过。下一步定位缓存校验/读取等待，再做单槽预取、插问归位与30分钟/OBS；34ACC/M0不变。见[报告](reports/2026-11-12-v561-prepared-plan.md)。

## 2026-11-11 已备音画首个纵向闭环：一次准备、多次播放

768/4质量不变，当前会话单条资产、256MiB/30分钟有界，支持显式准备内容/重复播放。两轮Windows实际重播首声上界2048/675/1677/723ms（中位1200ms），每次样本完整、新epoch、0模型生成；实际播放推进9帧后停止51ms软件回执，新epoch5可重播，修改正文拒绝无重试。5资产/6PCM/3协议/Node11、真实2轮、生成无漂移及相关构建/clippy通过。两轮共4次本地TTS（各预热1+目标1）、0云付费。只授已备单句工程证据，未知权重不伪造跨会话共享键；新AI回答、四句连续、30分钟/OBS未闭环，34ACC/M0不变。见[报告](reports/2026-11-11-v561-prepared-narration-cache.md)。

## 2026-11-11 后续句较小缓冲被真实欠载否决，已撤回

同768/4、首句48000不变，未来句30720候选第二句实际欠载，完整失败保留并撤回生产字段/模块，不激活、不重复盲调。原48000四句完整但gap3.9–4.4秒，视频计算RTF本轮约1.40–1.55；只减缓冲不能闭合供给。9次本地合成/0云付费，34ACC/M0不变。下一完整主线是有界整句音画预生成缓存/复用，先让已备讲解连续，再单独处理新问题首声。见[报告](reports/2026-11-11-v561-future-buffer-admission.md)。

> 2026-11-11人工补验：用户确认当前768×768/4步说话清晰度可以接受，保留为独立体验质量档；512/3不默认。语音预热切片完成，后续按同档推进首声与逐句衔接；实时/长稳/OBS及34ACC状态不因清晰度确认升级。记录反馈未追加模型调用。

## 2026-11-11 语音预热接入准备；用户拒绝512/3动态模糊，体验退回768/4

显式配置短句静音预热→视觉准备、Protobuf语音/视觉双事实及Start准入已接通。核心4/契约3/Node9、Windows故障IPC1和真实四句1、质量短句1通过，前端/壳/引擎构建及生成无漂移通过。预热计入准备与调用，不播放。512/3四句首声5677–5791ms，gap1436/2010/1557ms仍失败，且用户反馈说话视频太模糊，动态质量不通过。独立体验组合恢复768/4，短句57600样本全部播放，新动态清晰度待人工确认；不称实时达标。7次本地合成/0云付费，34ACC/M0不变。见[报告](reports/2026-11-11-v561-tts-preparation-warmup.md)。

## 2026-11-11 按用户采纳调整3秒体验预算，并完成四句真实测量

ADR0204、OpenSpec v561-experience-budget及机器预算/严格时间线评估器已交付：800ms首PCM降为优化目标，就绪后端到端首声≤3秒，连续gap目标≤300ms；安全期限、单TTS/一个未来槽不变。6项Node通过，真实Windows四句完整性1项通过：13.72秒语音、4次本地调用、单窗口/单设备、样本一致；首声8641–8745ms、gap1671/1482/1199ms，新体验门仍失败，34ACC/M0不变。条件缓存miss1/hit3，跨任务整句缓存未接入，不冒称免调用。下一切片：TTS有界预热纳入准备并记录事实，再闭合单槽供给；后续插问/人工30分钟/OBS。见[报告](reports/2026-11-11-v561-experience-budget.md)。

> 2026-11-11 接电复验Flow参考对齐：两组独立进程、8次本地合成全完成；热态首PCM中位2071→1703ms，总耗时2516→2328ms，首次请求均变慢，800ms门未过。7项CPU回归通过，原服务恢复；不启用默认。人工音质/联合GPU待验，34ACC/M0不变。见[报告](reports/2026-11-11-v561-flow-reference-ac-recheck.md)。

## 2026-11-11 Flow参考对齐已实现并真实41→28；性能需先恢复供电/内存条件

默认关闭的Flow四字段/长度对齐与入口生成完成，7项CPU通过；单TTS原2次/对齐2次均完成，实测87/174→75/150、padding13→0、首块41→28。热首PCM6359→5531ms但整段未改善、冷态波动巨大，不授稳定收益或音质通过。追加1次原配置负载遥测完成，GPU高利用3点仅787–900MHz/约29–36W（全程也到2175，非固定锁频），系统电池放电/平衡方案、物理可用0.80GiB；已请用户接电并释放资源，未改系统设置。原服务恢复、默认未改，共5次本地合成/0付费云API。下一项先复核环境，再稳定首块/人工音质→联合GPU三句/取消。R03b/R04未闭环，34ACC/M0不变。见[报告](reports/2026-11-11-v561-flow-reference-alignment.md)。
## 2026-11-11 首块真实计数已取证：87参考token导致等待41个生成token

只读观测11项CPU通过；首次候选在诊断90秒启动窗超时（0合成）已恢复，纠正为原240秒维护窗后2次FP32完成并恢复原服务。实测hop25+prompt_pad13+lookahead3=41，参考87token、按前端规则对应174mel（特征shape待直接复检），非HTTP包；冷/热31.89/6.55秒异常时延保留，不授性能。下一规格v561-flow-reference-alignment已建立：仅Flow参考87→75、LLM/声纹完整、同步特征/长度和缓存隔离，理论首块41→28；算法尚未实现，须联合Flow优化才能闭合预算。原服务健康、默认未改，0付费云API，34ACC/M0不变。见[报告](reports/2026-11-11-v561-first-hop-metadata.md)。
## 2026-11-11 CosyVoice FP16可执行但未见大收益，原服务已恢复

显式--fp16入口转换及独立参考/输出探针界限共5项CPU通过。零请求前置失败保留后，原FP32两次首PCM1890/1875ms；临时同镜像FP16冷态7500ms、后续2000ms，4次完成非静音PCM、并发另1请求409。仅可行性，不满足正式稳态/音质/800ms门，不激活。原50000 FP32服务、源hash与自启已恢复，临时50001已停。发现现有initial_hop仅支持≥25整数倍，首块另叠加prompt padding/lookahead；下一项量化首批token与Flow分块约束/计算上限，禁止盲改10/15或缩HTTP包。0付费云API、未更新工作台，34ACC/M0不变。见[报告](reports/2026-11-11-v561-cosyvoice-fp16.md)。
## 2026-11-11 预填充四轮原生对照完成：未获净收益，转向TTS首块

512/3同文本，24000/48000样本各2个独立进程，共12次本地TTS，全部三句完成且未欠载；原提前就绪断言四轮均红，ready_count=0。1秒/2秒间隙中位数1244/1234.5ms，<1%视噪声，不修改默认。完整服务12条阶段记录证实FP32，首PCM中位数2254ms；首批token2wav启动约1458ms、首段耗时约778ms（嵌套墙钟非CUDA内核），音色缓存已命中。下一任务FP16单服务维护候选/首块质量与时延，再考虑首块hop/flow加速；不继续调设备容量或预填充掩盖供给。环境前导/失败断言/输出长度差异均留存；无付费云API、无运行版更新，34ACC/M0不变。见[报告](reports/2026-11-11-v561-prefill-ab.md)。
## 2026-11-11 接管Kimi：保留512/3，修复契约缺口，纠正扩容假设

sample_steps已在Rust/Python支持但Schema/生成TS缺失，现补可选2/3/4并正式生成；Node3/Rust1/Python17定向通过。保留Kimi512/3与全部账本，暂停未交付FP8常驻入口（仅撤回本轮挂接，诊断保留）。attempt11每句≤65280样本，prefill是句内前缀，设备串行处理；prefill+整句重复计数，96000扩容不是本次证据支持的优先修复。第二/三句首帧已晚418/110ms，首帧后尚等1041/874ms；下一项有界2秒→1秒prefill验证，并定位TTS真实首块，之后三句/取消/分钟级质量→OBS。0API、无运行版更新，34ACC/M0不变。见[接管报告](reports/2026-11-11-v561-kimi-takeover-review.md)。
## 2026-11-11 形象模糊根因定位为 2 步时间表，512/3 步优化接入受控播放

用户实测 512/2 视频模糊；原生分辨率脸部抽看帧证实 2 步面部细节丢失（上游 lite 默认即 4 步，2 步非蒸馏主目标），512 分辨率与流式路径排除。实验轨两候选：[1000,500,250]（4 步网格子集）抽看质量≈4 步、compiled-warm 1812ms（RTF 0.47 含 IO）采纳；[1000,500,1] 仍偏软拒绝。OpenSpec 变更 v561-avatar-512-three-step（ACC 轨）：配置面 {2,4}→{2,3,4}，3 步固定映射该子集时间表，双侧校验与测试更新（Rust 77+2 门控、Python 8+相邻 4 通过）；诊断 override_timesteps 保持实验轨。512/3 原生三句验收（attempt 11，前 4 次加载期内存 AV 账本保留，≥16GiB 且回收稳定后通过）：三句全完成、model_api_calls=3、单窗口/单设备、唯一红断言 ready_count=0（canonical 同红）；句间 gap 1459/984ms，ready 缺口收窄至 750/140ms。512/2 降级诊断用途，512/4 为质量退路；34ACC/M0 不变。见[报告](reports/2026-11-11-v561-avatar-512-three-step.md)。
## 2026-11-11 512/2 接入受控播放：三句端到端协议全绿，gap 减半，gapless 前沿重定位

OpenSpec 变更 v561-avatar-512-two-step（ACC 轨）A01–A05 完成并归档。Rust Config 可选 sample_steps（仅 2/4）、Python Backend 唯一覆盖点、双侧校验；修复 metrics 硬编码 `inference_steps != 4`（2 步 RenderComplete 必拒的根因），新增步数匹配单测，nai-workbench-engine 77 过。原生三句验收（attempt 06）：三句全完成、model_api_calls=3（本地 TTS、0 费用）、单窗口/单设备/worker 恒定、epoch=3；唯一红断言 ready_before_previous_device_end_count=0（canonical 768/4 现行代码同红，非回归）；句间 gap 由 2615–3934ms 降至 1196/1240ms，首声 3997ms。瓶颈重定位：设备队列容量上限 96000 样本 < prefill+单句 100800（EOS 必排前句播完后 +458ms）、TTS 首块 ~1.8s、渲染墙 3.4s 中 ~2s 非 GPU 开销；容量上限实验列为下一候选。环境教训：WSL 改码后 Windows cargo 可能因 DrvFs mtime 缓存误判 fresh，须核 exe mtime；artifacts 目录每次新建（create_new 冲突致一次 SESSION_EXITED）。canonical 配置就地切换推迟维护成套更新；34ACC/M0 不变。见[报告](reports/2026-11-11-v561-avatar-512-two-step.md)。
## 2026-11-11 步数×分辨率矩阵：512/2 达 RTF 0.505，确立结构性杠杆路线

ADR 0203 生效：性能预算/工作筛选/双轨流程/基线冻结至 2026-12-09（docs/performance-budget.md）。矩阵实测（同 PCM/种子/编译边界，0 次 API）：768/4 步 RTF 1.151 → 512/4 步 0.704、512/2 步 0.505，超过此前五天微优化总和。768/2 步全序列严重模糊，质量拒绝；512/2 帧抽看身份保持、无漂移，轻微柔化，人工口型/身份门未执行。512 为上游原生默认，768 退出直播路径。探针新增显式 --sample-steps 诊断参数，3 项 CPU 及 4 项相邻测试通过；正式配置未改动。下一瓶颈转为 TTS 首块（1360–6630ms）与句间间隙（2615–4351ms）。34ACC/M0 不变。见[报告](reports/2026-11-11-v561-steps-resolution-matrix.md)。
## 2026-11-11 FP8+图重放组合取得交错净收益，实时余量仍不足

同模型单图/FP8组合及逆序回收已实现，13项关联测试/OpenSpec通过。两轮Windows退出0、合计0API；三对原调用/重放交错中位数4453→3860ms（约13.3%），图72次重放/36次旁路，96帧与FP8参考完全一致，最终BF16恢复一致。源3840ms，重放范围3781–3937ms，不能授稳态实时通过。G05完成，G04正式维护候选装配/真实三句/取消/失联/长稳未执行；下一项受控真实播放入口与余量瓶颈，不默认激活。34ACC/M0不变。见[报告](reports/2026-11-11-v561-fp8-graph-combination.md)。
## 2026-11-11 单步图重放已实测，三块帧一致且有小幅收益

实现显式BF16单图/固定buffer/预算/逐步取消及失败恢复；7项生命周期和3项统计检查通过，OpenSpec有效。Windows单块与三块各单实例实测退出0，0次API；三块36次重放，所有96帧与BF16参考/恢复一致。热运行4265/4281ms，对照4406/4469ms，观察3%–5%小幅收益但仍超过3.84秒源音频，不授实时或长稳通过。默认未变。下一项先规格化FP8+图重放嵌套及逆序回收，再验证叠加收益/原三句；34ACC/M0不变。见[报告](reports/2026-11-11-v561-denoiser-graph-replay.md)。
## 2026-11-11 FP8整图瓶颈采证：计算收益被流间隙抵消

单模型/零API、同PCM32帧BF16/FP8 trace已实测，实际去噪kernel 584.80→430.95ms，但流范围786.36→835.84ms；无profiler compute均1359ms，尚无端到端收益。新增同线程归因校验，8项关联CPU和OpenSpec通过；恢复BF16帧hash一致。下一项图断点/主机提交/同步时间线及有界图重放可行性，未实现新调度候选；默认BF16、34ACC/M0不变。见[报告](reports/2026-11-11-v561-fp8-operator-pair.md)。
## 2026-11-11 全FFN候选片段已交付并获短片观感接受，整体性能未过

实现显式30层FP8 FFN作用域安装/预算/恢复，15项关联CPU通过。单模型零API生成96帧/3.84秒同语音对照，操作者反馈整体可接受，绑定hash留存；基线恢复96帧完全一致。FP8整段4906ms、BF16 4875/5125ms（含留存），没有可靠净收益；实际去噪流计时也未获改善，不将局部FFN速度外推整机。默认未变。F04a/b完成，原三句/原生取消/长稳及正式装配未完成；下一项整图算子/融合/缩放开销与公平稳态核对，34ACC/M0不变。见[报告](reports/2026-11-11-v561-fp8-full-render.md)。

## 2026-11-11 真实代表层FFN采证完成，整模型尚未接入FP8

层0/15/29在采样步0/3共6个实际输入，以原权重比较完整两层FFN：含两次量化的局部速度比1.319–1.535、相对L2约0.68%–4.49%，非全模型质量/实时通过。首轮编译图跳过后装hook导致无样本失败保留；改为显式受控eager采集后恢复原编译模块，回归32帧hash完全一致。17项定向CPU通过，捕获/权重仅内存有界，0次API，无默认修改。下一项隔离完整候选片段及累计误差/口型身份衣物质量，再接原三句性能；F04未实现，34ACC/M0不变。见[报告](reports/2026-11-11-v561-real-ffn-fp8.md)。

## 2026-11-11 FFN混合精度规格/硬件门完成，真实模型门未开始

新规格隔离FP8线性/BF16输出，质量及原三句/取消/长稳门不放宽。当前2.7.1+cu128/RTX5090实际支持FP8；eager量化抵消收益。只编译量化函数后，合成矩阵两组小样本中位数观察1.17x/1.69x（含量化），实际各1图/3内核；波动和约3.75%相对L2保留，第二组非逐位等价，不能授模型质量/整机加速。12项CPU关联检查通过，3次有目的小矩阵探针均0模型加载/API，无依赖/默认修改。下一项真实FFN输入/输出验证，未实现；34ACC/M0不变。见[报告](reports/2026-11-11-v561-ffn-fp8-hardware.md)。

## 2026-11-11 GEMM候选完成，编译环境修复但不激活默认

实现显式GEMM autotune/原维护期限/作用域恢复，13项CPU检查通过。首轮缺C编译器保留；动态发现MSVC/SDK并实际编译加载扩展后独立重验，Triton实际参与（10组最佳4组Triton，最大FFN仍ATEN）。候选1531ms/计算1344ms，对比1563/1609ms，仍超1280ms音频；32帧非等价、RGB MAE0.899/255，回归32帧完全一致。拒绝默认激活，0次API，系统持久环境/依赖不改。工具规格归档2026-11-11-v561-gemm-autotune。下一项制定FFN混合精度候选与质量门槛，尚未实现，不继续同精度微调；34ACC/M0不变。见[报告](reports/2026-11-11-v561-gemm-autotune.md)。

## 2026-11-11 去噪算子定位完成，下一项固定形状GEMM选型

当前768/四步/32新帧编译路径单块trace完成，前后/采样32帧hash一致，0次API。修正CPU归属与GPU设备事件重复视图后，从原始trace重建kernel摘要：去噪591.98ms，其中两类BF16 GEMM407.81ms（约69%）、SDPA103.19ms（约17%）。基线1500ms、回归1640ms，未授实时或加速。GPU曾P0/103–133W/91%–100%，不能解释为一直未工作。3项摘要/恢复测试及相邻7项通过，工具规格归档2026-11-11-v561-denoise-operator-trace，不升级生产能力。下一项明确为Inductor固定形状GEMM显式autotune候选，尚未实现，维持原编译期限及质量门槛；34ACC/M0不变。见[报告](reports/2026-11-11-v561-denoise-operator-trace.md)。

## 2026-11-11 音频投影复用候选闭环，微收益不激活

实现单块单槽/字节及调用限额/逐次内容与输出版本复检，14项定向CPU通过。复用现有GPU诊断入口，单模型、同3.84秒PCM和固定种子：96帧hash完全一致，12次投影降至3次，峰值2.27MiB；总耗时基线4328/4313ms、候选4266ms，仅1.1%–1.4%差异，RTF仍1.11。明确拒绝默认激活，0次API，未新增正式配置/维护打断。工具规格归档2026-11-11-v561-audio-condition-reuse（skip-specs，不升级生产能力）。下一项转向固定形状的主要去噪算子，不再叠加微收益缓存；34ACC/M0不变。见[报告](reports/2026-11-11-v561-audio-condition-reuse.md)。

## 2026-11-11 视频内部定位：去噪优先、VAE解码其次

当前编译/增量主路径加入有界视频内部计时，10项CPU测试和一次真实单句通过（实际1次本地TTS、65280样本/68帧完整）。去噪占视频流53.15%、解码34.99%、动作编码7.89%；热态每块视频1.41–1.45秒，仍超1.28秒预算。没有加速或画质调整；历史同步删除/编译模式微调无可靠收益，不重复。下一项实现去噪固定条件/形状复用候选，先等价再测净收益，尚未实现；34ACC/M0不变。见[报告](reports/2026-11-11-v561-video-internal-profile.md)。

## 2026-11-11 计算阶段定位完成：优先视频生成

每块3个CUDA事件区分特征/视频的主机调用和流经过时间，在已有同步后读取，不增阶段同步。8项CPU及一次真实单句通过：1次本地TTS，73920样本/77帧完整；业务3块特征66.95ms、视频4546.70ms，占两阶段98.55%，不是纯kernel占用率。首声8.744秒，未授性能改善。下一步细分视频去噪与VAE，保持已接受画质参数再优化；不改TTS/传输路线，不扩大缓存伪造实时。脚本更新，无二进制维护打断，34ACC/M0不变。见[报告](reports/2026-11-11-v561-avatar-compute-profile.md)。

## 2026-11-10 三句计算瓶颈取得实测证据，性能仍失败

生成缓存新增失败部分进度及完成统计，14项定向CPU、Root构建/clippy与OpenSpec通过。真实三句实际3次本地调用，全部播放，但原有提前就绪断言仍失败；句间2867/2615ms。特征+视频计算3890/3843/3454ms，对应音频2520/2160/2440ms，计算/音频1.42–1.78；传输仅30–32ms，不能归因传输或用加缓存解决持续吞吐。下一项细分音频特征与视频生成，针对主要段优化后再跑原性能门槛。候选独立，不重复维护打断；34ACC/M0不变。见[报告](reports/2026-11-10-v561-generation-progress.md)。

## 2026-11-10 一次真实单句完整通过，欠载诊断已维护交付

用户退出后，单GPU/本地CosyVoice正常联测82秒通过（含准备）：实际1次调用，62400样本全播、65帧验证/64提交、首声6.223秒，未复现欠载，不据此授故障根因或长稳通过。音频候选备份/哈希验证更新，journal underrun-diagnostics-20261110-221821为activated，工作台PID29832重开。源供给与视频门控存在耦合，共同不足不等于唯一归因；下一步生成端分阶段证据与三句性能修复，34ACC/M0不变。见[报告续接](reports/2026-11-10-v561-stream-underrun-diagnostics.md)。

## 2026-11-10 工作台准备已进入业务，句内欠载诊断原生通过

实际play-2在50帧提交后UNDERRUN失败，未完成句数0不代表从未显示。已实现同次设备拉取的PCM/视频授权/共同不足分类和数值日志，PCM相关7项、Windows适配器clippy及候选构建通过；全零PCM供给中断原生演练通过（603ms，8645样本实际进度），0次新增模型调用。未改缓存/期限/画质或以静音掩盖故障。等待退出当前持模工作台后维护更新并做最多一次本地真实性能复验；不声称欠载已修复，34ACC/M0不变。见[报告](reports/2026-11-10-v561-stream-underrun-diagnostics.md)。

## 2026-11-10 释放资源后正常准备恢复，开发工作台已更新

用户释放WSL资源后，可用提交内存约16GiB。正常生产隔离环境、原画质参数及原240秒维护期限下，零TTS真实准备测试通过（108.99秒，PID50984，Prepared后正常退出）；无CUDA同步调试、无降画质。Root与桌面备份/哈希核对更新，journal prepare-diagnostics-20261110-215827已activated，工作台PID54460重开。正常原生准备恢复已证实，实际新UI按钮待人工确认；此前CUDA错误是否同因与长稳未授通过，OpenSpec/34ACC/M0不变。见[报告续接](reports/2026-11-10-v561-prepare-failure-diagnostics.md)。

## 2026-11-10 准备失败分类已实现，正常恢复待复验

工作台两次CUDA预热失败保留；同步诊断73.407秒成功不代表生产恢复。新增零TTS正常私有IPC准备复验失败于权重加载Windows1455/MemoryError，失败后可用提交内存约9.8GiB、WSL私有19.36GiB。已贯通签名失败白名单与CUDA/显存/主机内存/超时/取消中文提示，Python4/Rust4/UI1及原生注入1通过，Root/桌面候选构建与OpenSpec严格校验通过。未改系统、未自动重试、0次模型API；当前运行版未替换。等待操作者释放内存后正常复验，再维护更新；不宣称准备修复闭环，34ACC/M0不变。见[报告](reports/2026-11-10-v561-prepare-failure-diagnostics.md)。

## 2026-11-10 未来帧已增量消费，准备中停止通过，完整性能门槛未通过

维护更新续接：用户已保存关闭，Root与wire3音频程序已成套激活到开发运行目录，备份/哈希journal见target-windows/maintenance/incremental-av-20261110-163837；工作台PID47616重开，无自动模型调用。性能门槛仍未过，规格保持活动，不更新旧安装。

完成C04b：整段单GPU Producer最多领先一句，匿名文件游标交付当前已提交PCM/帧，不再等RenderComplete开始读；移除上一整句缓存分支。资源激活准入与供应商真实EOS分离，TTS仍串行，分块队列16个有界包。真实3句172800样本/180帧完成，后两句首帧比GPU完成早1922/1652ms；原生整体仍在完整源提前就绪性能断言失败，句间3697/2702ms。另2次本地调用完成“当前未完成/未来源准备已启动→停止→退出”原生验证，19项CPU/构建/clippy通过。共5次本地调用，候选待用户关闭后成套更新；C04c性能/听感及C05尚未完成，34ACC/M0不变。下一步联合负载分阶段测量首包/首块与持续吞吐，避免再用缓存掩盖性能缺口。见[报告](reports/2026-11-10-v561-incremental-future-consumption.md)。

## 2026-11-10 未来GPU启动已与当前播放重叠，完整性能验收仍失败

C04a实现同GPU唯一未来句及有界帧临时文件，未来PCM首包流式进入GPU，后续TTS准入延后至该句成为当前句。保留三轮：重复权限绑定失败2次调用；整句TTS后准备三句全播但性能失败3次；首包接线后156480样本/163帧全播、两次GPU启动早于前句设备完成，但完整源提前准备次数仍0，原生性能断言失败。实际句间2744/3934ms，不称无缝。最终18项CPU、构建/clippy通过；共8次本地TTS，运行版未更新。C04b需要将未来帧改为增量消费，C04c准备中停止/性能/听感及C05统一更新未完成，34ACC/M0不变。见[报告](reports/2026-11-10-v561-future-video-prefetch.md)。

## 2026-11-10 Root共享设备三句与停止通过，下一句GPU生成尚未前移

完成C03b2：整段一个音频控制线程/子进程，MAC及实际设备时钟投影到各句epoch；首个真实三句单GPU44740/同窗口/同音频PID14408，180480样本全播、188帧验证，设备只开一次。首次停止补验在首句SOURCE_BUSY失败保留，修复为最多1ms且复检撤销的锁重试；补验准备取消→完整87360样本→停止→退出通过。CPU定向/构建/clippy通过，共6次本地CosyVoice调用，未更新用户运行版。句间仍4351/3190ms，C04视频有界提前准备和C05统一更新未完成，OpenSpec保持活动，34ACC/M0不变。见[报告](reports/2026-11-10-v561-shared-device-root.md)。

## 2026-11-10 单设备跨句执行器已原生验证，Root音画装配仍未实现

完成C03b1：wire3/OpenScript逐句身份与MAC回执，WASAPI只开一次，已验证句尾允许等待且静音不推进源计数，句内欠载仍失败。真实零音量三段单PID48728/同代次/14400样本、Stop/未封口未来句/旧wire及伪MAC/租约与半包共4项原生通过；PCM6/跨句6/时钟3/签名1/互通1及执行器clippy通过，322消息/21proto无漂移。0次模型调用，不更新当前工作台。集成测试构建连带重建运行中Root受文件锁及一次编译进程异常，整体命令未通过；具名测试产物已直接运行通过，限制如实保留。下一项C03b2 Root共享设备会话及句内时钟映射，再接C04 GPU准备；须成套部署wire3，不能单独替换音频程序。OpenSpec/34ACC/M0不变。见[报告](reports/2026-11-10-v561-continuous-device-executor.md)。

## 2026-11-10 单设备跨句契约及完成判定内核已验证，原生装配未完成

完成C03a：一条script_epoch绝对源时轴、逐句身份/代次/真实起点、当前加未来最多2项；样本/哈希封口不等于设备完成，旧身份/回退/重放终止跟踪器。6项媒体定向及1项TS/Python大整数互通通过，321消息/21proto生成无漂移、lib clippy通过。无设备或模型调用，不更新运行版。C03b原生单设备Root装配、C04视频预取及C05故障/交付仍未完成，规格保持活动，34ACC/M0不变。见[报告](reports/2026-11-10-v561-continuous-audio-contract.md)。

## 2026-11-10 跨句单窗口候选通过，单设备与下一句视频准备待接

新规格v561-script-output-continuity的C01/C02已完成：窗口所有权提升至整段，逐句借用；等待未来源仍处理关闭/取消，新增真实句间指标。13项CPU与1项Windows三句、构建/clippy通过。同HWND/同PID46592完成181440样本、189帧，恰3次本地TTS；设备句间仍4139/3618ms。当前工作台未更新，不为中间切片重复打断用户。下一步C03单设备跨句契约与消费、C04有界下一句GPU准备，C05统一维护更新/故障验收后才归档。34ACC/M0不变。见[报告](reports/2026-11-10-v561-script-single-window.md)。

## 2026-11-10 提前预取原生三句通过，跨句音画仍有约4秒空窗

交付续接：用户确认保存退出后，开发运行目录控制程序已重建更新，工作台PID20432重开且响应正常，无自动GPU/TTS。OpenSpec已归档2026-11-10-v561-stream-script-lookahead；旧安装不变。后续同窗口/同设备跨句音画任务仍待实现。

将预取permit从GPU全部完成提前至当前语音源实际样本/哈希/EOS验证及PCM门控封口后。native-06同PID37348完成epoch1–3、159360样本全播、166帧验证；第三句提前468ms准备好，原“至少一次提前完成”断言通过，另一句仍迟588ms。恰3次本地TTS，无付费/推流；源/EOS/PCM等14项及clippy/候选构建通过。逐句窗口/设备重建和视频等待仍造成约3.98–4.46秒空窗，不称无缝或稳定加速。候选在独立目录，待用户关闭现有工作台后更新；OpenSpec交付未勾选，34ACC/M0不变。下一主线同窗口/同设备跨句消费与有界下一句视频准备，再接插问。见[报告](reports/2026-11-10-v561-early-source-prefetch.md)。

## 2026-11-10 分句单槽已打通三句，提前预取性能目标未通过

首句流式、单TTS单未来PCM槽、整段取消及逐句同GPU装配已实现；本轮定向检查/构建/契约生成通过。native-05使用显式pread加载候选，同PID40220完成三句/epoch1–3、177600样本全播、185帧验证。原生测试仍失败：未来句分别晚于上一句设备完成158/303ms，句间首声等待约3.70/3.82秒，不能称无缝或性能闭环。此前两次准备访问冲突及首句失败保留；pread一次完整加载成功不授长稳。共6次本地TTS、无付费/推流。OpenSpec保持活动，下一步提前预取调度与同窗口/同设备跨句消费，再接插问；旧安装/34ACC/M0不变。见[报告](reports/2026-11-10-v561-stream-script-lookahead.md)。

## 2026-11-10 工作台正式音画入口已接通

新增私有live_session契约/装配Schema并生成317消息/20proto无漂移；控制进程持有PreparedSession，Stop/EOF原子撤销，不走纯语音回退。主界面准备/开始/停止、设置选配置，正式路径无诊断等待；切配置先退旧会话。11项定向检查/真实集成及构建/clippy通过：准备取消、完整66240样本/69帧、播放停止和退出实测。新版开发桌面已打开，用户确认“按钮可见，准备成功”；GUI完整播出人工听感单独待补，底层正式宿主真实播放已过。设备首声约7.1秒、单句预缓冲和持续吞吐缺口不变；未更新旧安装/34ACC/M0。下一项将分句/一句预取/插问接同一音画会话，并补输出目标与设备展示。见[报告](reports/2026-11-10-v561-workbench-stream-entry.md)。

## 2026-11-10 已准备音画会话复用与停止恢复闭环

提取PreparedSession，显式准备只加载/编译一次GPU，0次TTS；同一worker的task/epoch逐句递增，清退后归还模型所有权，不自动重建。首轮第二句stale clock失败保留，修复原丢新留旧通道为2个准备/停止事件＋1个最新运行快照，终态清旧运行；200ms/取消检查不变。19项独立定向检查及构建/clippy通过。修复后一次准备67.0秒、同PID10072完成→完成→停止→恢复完成，3句全播/最终clock、停止句不冒充完成。设备首声约6.5–7.0秒，仍有预缓冲和吞吐缺口；每句诊断提示/安全等待不算无间隙直播。共6次本地调用，无付费/推流；规格闭环，安装版/34ACC/M0不变。下一项工作台正式准备/开始/停止入口和分轴状态，再接显式本地预热与首声优化。见[报告](reports/2026-11-10-v561-prepared-stream-session.md)。

## 2026-11-10 音色条件缓存已激活，首包重复提取已消除

定位此前14.2秒服务首包中参考speech-token提取10.56秒（wall阶段证据，非唯一资源归因）。实现单项内存条件缓存，文本每次独立编码、内容键/独立张量/超限旁路，12项及相邻8项检查通过；空闲备份激活，同步持久构建补丁。两次本地验证miss→hit，实际58016字节；命中参考token提取0次，观测Root首PCM1.66秒、设备首声5.61秒，48960样本/51帧完整，停止clock通过。冷态首请求仍约12秒，不算稳定性能或跨长度加速比；指标不含GPU维护预热。下一项显式准备与常驻音画装配/有界本地预热，再接工作台正式入口；单TTS/默认配置/安装版/34ACC/M0不变。见[报告](reports/2026-11-10-v561-voice-condition-cache.md)。

## 2026-11-10 原生单句可听可见与口型同步人工闭环

用户最终确认“看到人物，声音和口型同步可接受”。修复自动模式不置顶/短句后立即关窗及误把选帧统计为提交次数，保留所有未见/超时证据。av-visible-01：62400样本全播、65帧校验、实际64次窗口提交、最终停止clock、时钟年龄最大28ms；留存实际提交首帧。一次本地TTS，设备路径首声7.88秒，首PCM3.74秒；不把单次波动改善归因于窗口修复。单句设备/窗口及停止/欠载通过，不授持续实时/OBS/长稳；工作台正式入口与首声波动/吞吐仍待解决。OpenSpec device-stream-bridge完成归档；默认配置/安装版/34ACC/M0不变。见[报告](reports/2026-11-09-v561-device-stream-bridge.md)。

## 2026-11-10 人工验收重播已执行，反馈及延迟稳定性待补（阶段记录）

手动窗口av-manual-02未触发而超时，未调用模型。按用户“重新播放一次”自动执行av-replay-01：62400样本全播、65帧/65次窗口更新、最终停止clock、最大时钟年龄30ms，1次本地TTS。首PCM14.07秒、设备路径首声19.25秒，明显延迟波动，不能授低延迟或实时通过。等待本次实际听感/可见同步反馈，B05保持未完成；下一轮应先测首包阶段波动及改善可靠的人工启动提示，再考虑正式入口。见[报告续接](reports/2026-11-09-v561-device-stream-bridge.md)。

## 2026-11-09 设备同源音画工程通过，人工体验待修复确认

外部有界PCM源已接既有认证音频执行器；真实GPU帧先入Scheduler再放行音频，设备clock驱动窗口。15项定向测试/构建/clippy及原生停止/欠载故障通过；修复预填充早于播放水位导致误欠载。av-02确认60480源样本全播、63帧/62次画面更新、最终停止clock、最大时钟年龄39ms。用户首次没听到/看到，不能授人工通过；已增加置顶/手动空格开始入口复验，当前仅检测Realtek输出。有限2秒预缓冲下设备首声约7.7秒，持续实时未解决。先完成人工确认，再接工作台正式入口和输出目标；安装版/34ACC/M0不变。见[报告](reports/2026-11-09-v561-device-stream-bridge.md)。

## 2026-11-09 同源PCM及有界画面覆盖组件

新增owner线程MediaSink与PcmGate，PCM单源顺序交媒体/GPU，EOS核对、连续帧水位/配置预填充/短句尾帧/真实欠载取消已实现，10项定向测试、构建/clippy通过。一次本地真实合成58560样本/61帧，释放源SHA一致、EOS前3840样本可释放；GPU compute3.50秒/2.44秒仍非实时。诊断只哈希不播放，本切片未接物理设备或呈现队列，安装版/34ACC/M0不变。下一项明确为现有stream_audio的有界外部PCM来源＋真实sink入Scheduler后推进水位＋认证设备clock调度，补背压/断连/停止及可听音画验收。见[报告](reports/2026-11-09-v561-source-playout-gate.md)。

## 2026-11-09 32新帧候选：质量及真实Rust联合链路通过

用户确认片段“可以接受”。一次本地CosyVoice→Rust→独立GPU完成61440样本/64帧，统一时钟首PCM3167ms、首帧5211ms、供应商完成5442ms、全完成7021ms，首帧早于完成回执231ms。Ready34.1秒另计；GPU compute3422ms/2.56秒，仍不足实时，不作跨长度TTS加速结论。41仅选为后续流式接线候选，默认49/安装版/34ACC/M0不变。下一项同源PCM设备时钟、有界缓冲与欠载处理，同时实测解决吞吐不足。见[报告](reports/2026-11-09-v561-32frame-first-packet.md)。

## 2026-11-09 32新帧候选：首包出帧通过、质量待审（阶段记录）

隔离41帧配置保持768/四步，1.36秒首包实际输出32帧；整段/增量/取消后恢复96帧逐帧一致，9项定向测试和审阅片段完整解码通过。无新模型API调用。冷预热233.8秒接近维护期限；3.84秒参考生成4.25秒，仍未实时。待人工质量反馈后再做真实CosyVoice→Rust联合首帧验证，默认49不变，OpenSpec保持活动；安装版/34ACC/M0不变。见[报告](reports/2026-11-09-v561-32frame-first-packet.md)。

## 2026-11-09 源接收与帧泵解耦、统一时钟

单TTS生产线程/容量1槽已接入，Rust在网络等待中继续复检/释放帧；10项定向测试及构建/clippy通过。真实GPU源暂停500ms期间仍推进40帧，完整/恢复96帧与参考一致。唯一真实TTS48960样本/51帧完整，同起点首PCM4852ms、供应商验证7054ms、首帧7091ms、完成8824ms，仍未EOS前出首帧；长度不同不作加速对照。CPU已验证1.36秒首包21531特征不足40帧25600、可满足32帧20480；下一项仅验证已有frame_num41（32新帧）低延迟候选及质量，默认49不变，再接首包协商/缓存预热与设备时钟。安装版/34ACC/M0不变。见[报告](reports/2026-11-09-v561-source-frame-pump.md)。

## 2026-11-09 首PCM阶段定位：未授性能优化通过

无内容阶段观察器/严格补丁和资源采样已交付，8项CPU测试通过，空闲备份激活并保留FP32/单飞。唯一真实联合调用65280样本/68帧通过，首PCM6.44秒、Root首帧8.80秒；33.65秒未复现，模型未加速，不能归功于计时补丁。服务阶段定位前端0.91秒、首token等待约1.98秒、首flow/hift约2.34秒；首音频包1.36秒小于GPU块1.6秒，还须等下一包。同期显存峰12.64GiB/23.89GiB、56°C，无耗尽证据；主机物理余量约1.89GiB，不能据此唯一归因。下一项统一计时起点、首包与GPU/滤波几何协商、音色条件缓存及有限预热，再接设备时钟；性能修复未实现，安装版/34ACC/M0不变。见[报告](reports/2026-11-09-v561-tts-first-pcm-stages.md)。

## 2026-11-09 Rust主控及真实TTS→GPU贯通

新增协议2 Rust常驻owner，复用私有启动环境、独立raw与只读Ingress，复检实际源前沿/EOS/stats，取消后认证清退且payload ID不回退。22项定向检查及两诊断构建/clippy通过；真实Rust→GPU完整96/取消10/恢复96，成功帧与固定seed参考完全一致。另一次真实CosyVoice完成回执→65280样本→68帧通过，但首PCM33.65秒、首验证帧36.02秒、完成37.87秒，性能不合格，不重试。下一优先定位共同常驻下首PCM/资源阶段，再接动态设备时钟及真实可听音画；GUI/安装版、34ACC/M0不变。见[报告](reports/2026-11-09-v561-rust-stream-owner.md)。

## 2026-11-09 真实增量worker装配：独立进程96帧及恢复通过

协议2及真实Ready/Frame/Release/RenderComplete生命周期已生成，常驻worker单模型顺序任务通过。修复头像VAE缓存前全局seed未固定导致跨进程0/96摘要一致的问题；新参考与独立worker完整/恢复各96/96逐帧一致，EOS前40帧。GPU取消读取10/释放9帧后干净恢复，半包取消32ms回执后安全退出。25项定向检查、315消息无漂移及契约clippy通过，原失败保留。父进程仍为Python诊断，不是Rust engine；约5.2–5.7秒/3.84秒未实时，无API调用或设备播放，安装版/34ACC/M0不变。下一项Rust常驻owner/协议2 Ready与帧复检/取消清退，接CosyVoice及设备时钟。见[报告](reports/2026-11-09-v561-stream-worker-assembly.md)、ADR0202。

## 2026-11-09 真实连续GPU会话：EOS前出帧及逐帧一致性通过

共享单块推理与单任务连续重采样/audio history/motion已实现，三槽和有界交付/精确EOS尾帧/所属线程清理保持。13项CPU定向测试通过；一次真实模型加载完成整段参考96帧→连续96帧（EOS前40）→第10帧取消→恢复96帧，连续/恢复与参考逐帧摘要完全一致。768/49/四步不变；连续耗时5860ms/3.84秒，未达实时，不声称首声加速。没有API调用、播放、推流或更新安装版。下一项将独立raw/签名控制/帧引用及release接入真实worker生命周期，再测CosyVoice→GPU→设备时钟。34ACC/M0不变。见[报告](reports/2026-11-09-v561-continuous-gpu-render.md)。

## 2026-11-08 独立raw PCM通道：原生传输与半包取消通过

Rust本机随机端口/随机spawn key互证发送与Python有界读取已实现，两阶段签名控制/原始消费分离；EOS后执行取消仍可达。Python状态8/真实socket4/Rust原生子进程3/互通回归1，共16项定向检查及库clippy通过。117120样本跨进程分块/重采样/签名EOS完整；半包控制取消<500ms，错误key拒绝。不授OS PID/ACL或GPU能力，生产worker6/安装版未装配，无模型API或媒体调用。下一项真实worker连续GPU/history/motion循环与未知总长帧/EOS处理，再做同源设备播放。34ACC/M0不变。见[报告](reports/2026-11-08-v561-avatar-raw-channel.md)。

## 2026-11-08 增量形象输入契约与签名消费状态

独立avatarstream.v1 Begin/原始块引用/EOS/Cancel已生成四语言，单槽签名消费状态与连续重采样内部接线通过。Python7/Rust真实编解码往返1/Node3，共11项定向检查；315消息生成无漂移及引擎lib检查通过。旧worker6不隐式声明新能力，原始OS通道/新worker握手/GPU消费未装配，安装版和34ACC/M0不变。下一项实际独立raw PCM通道及ack/取消，接单任务重采样/motion/history，再补EOS尾帧与真实设备播放。见[报告](reports/2026-11-08-v561-avatar-stream-contract.md)、ADR0201。

## 2026-11-08 连续重采样：数值基线通过

独立模型侧流式soxr状态组件已实现，单pending块/同步背压、仅已校验EOS后flush及补尾、错误终结。5项新CPU测试及相邻3项通过，1项GPU测试未执行；8长度×3分片符合现有整段librosa阈值，真实语音3种分片最大逐样本误差0.0。未改正式worker/协议6/画质或安装版，无API/GPU调用。下一步正式增量Begin/PCM引用/EOS契约生成、连续motion与音频历史装配，再做真实播放；不能将CPU数值正确视为低延迟或持续实时通过。34ACC/M0不变。见[报告](reports/2026-11-08-v561-stateful-avatar-resampling.md)。

## 2026-11-08 有界逐块输入：真实满块早于EOS

Rust新增同任务单块装配、同步背压、错误父取消和校验EOS后尾块；3项定向测试及诊断构建/clippy通过。2次真实CosyVoice输入，短/长句首满块比输入完成早68/894ms，长句117120样本连续偏移完整；不运行GPU、不播放、不推流。尚无实际首声改善，worker协议6/GUI不变。下一步正式增量PCM控制/原始传输契约生成及worker有状态重采样和motion连续消费，禁止每块重置render；明确EOS前临时计算与实际播出的区别。34ACC/M0不升级。见[报告](reports/2026-11-08-v561-incremental-avatar-input.md)。

## 2026-11-08 真实CosyVoice源接入同源音画

新增同Context有界PCM收集及完成回执后签封源，原生预演--tts沿现有唯一音画路径消费。9项源定向测试、构建/clippy通过；一次真实本地合成73920样本→77/77帧→设备73920样本完整。TTS首块15.47秒/回执16.37秒，之后首声2.76秒，合计约19.13秒，尚非低延迟在线直播。没有重试、录制或推流；安装版、34ACC和M0不升级。下一步worker有界PCM块/EOS/取消契约与音频前瞻、常驻TTS首块和GPU联合供给。见[报告](reports/2026-11-08-v561-verified-tts-avatar-source.md)。

## 2026-11-08 并行静音准备：首声约2.40秒

设备从任务开始静音准备，源门在首块、当前设备证据及有限供给余量复检后才开启；零样本Running不表示播报。初始化首回执保持3秒上限、10ms复检取消。真实设备1207ms准备、首块2062ms、准入2280ms、首声2404ms，比上一轮观测早802ms；96/96帧/92160样本完整，队列峰值52/80，无欠帧。生成中约0.5秒停止，7ms安全画面通过。10项定向检查和构建/clippy通过，协议/算法未改。仍为已封存PCM短流，生成5250ms/3.84秒，34ACC/M0不升级，不更新安装版。下一纵向任务接真实CosyVoice在线PCM块、音画同步及单TTS预取/插问取消，稳态吞吐独立验收。见[报告](reports/2026-11-08-v561-parallel-silent-preparation.md)、ADR0200。

## 2026-11-08 首块早播与有界增量帧

协议6签名块几何、首块准入、最多两块/Root256MiB像素预算及唯一增量预演路径已实现，删除整段adopt/Prepared。真实3.84秒源首块1948ms、首声3206ms，早于完整生成5511ms；窗口96/96帧、92160样本完整，队列峰值65/80。第二句停止37ms安全画面；生成中首声后约0.5秒停止，仅接收65帧且无完整生成结果，14ms安全画面通过。帧通道3/源6/Root6/前置拒绝1/Windows静音欠帧1/Python2/Node2及309生成无漂移、相关构建/clippy通过。仍为预封存PCM的有界短流，不是在线TTS/跨任务连续直播；生成吞吐未达实时，安装版/GUI和34ACC/M0不变。下一步分离设备静音准备与首块准入成本并核对供给余量，再接CosyVoice真实PCM块和连续状态。见[报告](reports/2026-11-08-v561-bounded-avatar-stream.md)、ADR0199。

## 2026-11-08 编译维护接入Rust原生执行层

用户已接受块级编译短片，签名协议5/新配置及独立240秒维护预算已接入，业务45秒和控制4秒不变；内部两块静音预热不外发，实际编译证据通过才Ready。修复原生编译日志污染控制通道的缺陷。真实模型单次加载，两任务各96帧/取消后恢复96帧通过；窗口96/96帧、92160样本全播，第二句停止12ms安全画面通过。Rust预算2/owner6/原生故障1、Python6+3+2+1、Node2、309生成无漂移及相关clippy通过；原链接路径失败保留，独立命名真实测试产物通过。生成仍约5.14–5.33秒/3.84秒，未达持续实时，未更新安装版/GUI主线、34ACC/M0不升级。下一步有界边生成边播放与连续块供给，降低首帧及补尾等待，并保留稳态吞吐门槛。见[报告](reports/2026-11-08-v561-compiled-worker-ready.md)、ADR0198。

## 2026-11-08 编译真实像素复核：已补齐人工动态评价

真实未编译/块级编译各捕获96帧、216MiB，帧身份/代次/时轴/摘要及文件长度均复检，错误捕获不可恢复为完成。流式RGB误差MAE1.753、RMSE4.877、PSNR34.37dB，末帧PSNR降至26.01dB，不能以全局均值授画质等价。两段3.84秒原语音片段全解码通过，用户反馈“整体可以接受”；3项新捕获/指标及相邻3+6项测试通过。本轮含捕获IO时长不作性能基准，安装版和34ACC/M0不变。已转Rust独立维护Ready/失败和真实播放，仍需解决持续实时缺口。见[报告](reports/2026-11-08-v561-avatar-compiled-quality.md)。

## 2026-11-08 固定形状编译：块级维护通过，生产未激活

独立维护诊断及6项状态/安全测试、相邻4项回归通过。原样整网编译因cuDNN SDPA stride断言失败；显式图外SDPA整网方案240秒超时，均保留失败。缩小到Transformer块并复用E盘缓存后维护28.2秒完成，实际13图/生成kernel计数300；本轮热态6281→5687ms，初步约9.5%收益，RTF仍约1.48，未达持续实时。编译路径自身可复现，但相对未编译96帧摘要均不同，画质未验；不修改生产Backend、安装版或34ACC/M0。下一任务先保存真实像素量化/画质检查，再接Rust独立维护Ready/失败及真实播放，业务45秒不放宽。见[报告](reports/2026-11-08-v561-avatar-compile-maintenance.md)。

## 2026-11-08 GPU阶段定位：去噪/解码为主，计时同步候选不晋级

独立有界诊断测得3.84秒输入热态6515ms，其中CUDA流去噪3555ms、解码1974ms、运动编码436ms、特征101ms。移除8处纯计时同步候选6406/6500ms，无稳定净收益，不改生产。修正VAE全局随机源后，基线及两候选96/96帧摘要全部相同；4项安全变换/恢复测试通过。两轮8次GPU生成、0 API调用，不更新安装版或34ACC/M0。核实当前常驻Backend明确关闭模型/VAE编译，与历史编译实验不同。下一任务优先恢复固定768/49/四步的可控编译：独立维护预热、真实完成后Ready、缓存E盘、业务45秒不放宽，再测整个常驻输出链路和质量；不再扩大无收益的TensorRT分区或CPU搬运调参。见[报告](reports/2026-11-08-v561-avatar-gpu-stages.md)。

## 2026-11-08 单槽交付重叠：工程通过、未见总耗时收益

新增单CPU块交付线程，与下一块单GPU计算重叠，先join再关闭映射；协议4新增签名overlap_ms及墙钟核对。13项Python/Rust定向测试、308消息生成无漂移、相关构建/clippy通过。真实热态重叠609ms，但3.84秒音画仍需6578ms，未优于上一轮6375ms，不认定端到端加速；取消恢复96/96帧、模型加载1次，第二段停止12ms安全画面通过。未更新安装版、34ACC/M0不升级。下一步转GPU特征/去噪/解码分段证据及最大阶段优化，不继续把CPU传输当作主瓶颈。见[报告](reports/2026-11-08-v561-avatar-delivery-overlap.md)、ADR0197。

## 2026-11-08 同上下文批次与减少重复补尾

已完成同一执行上下文的两源PCM封存、单次连续生成和全局帧网格，删除逐段生成后重绑定路线。真实3.84秒输入由估算4块降至实测3块，候选160→120、补尾64→24；窗口96/96帧及全部92160样本播放，第二段停止12ms提交安全画面。批次5项、显示1项和Windows原生2项定向测试、构建/clippy通过。热态仍6375ms/3.84秒，RTF约1.66，34ACC/M0不升级，不更新安装版。生产来源/许可、在线预取和插问路由未完成。下一步有效帧交付与下一块GPU计算重叠，再接有界连续供给/设备时钟。见[报告](reports/2026-11-08-v561-context-audio-batch.md)、ADR0196。

## 2026-11-08 补尾计量与有效前缀传输

worker私有协议3增加真实块/候选/保留/主机传输/补尾及阶段计量，Rust核对签名和等式。保留完整输出检查后仅传回有效前缀：1.92秒任务80个候选新帧中只物化48帧，减少40%候选RGB传输。热态总4234ms中compute3812ms、transfer32ms，主瓶颈仍在特征/生成及固定尾块，不是传输。真实取消恢复通过，两段窗口96/96帧、92160样本完整播放；4项前缀含CUDA等价、8项Rust及308消息契约检查通过。未更新安装版、34ACC/M0不升级。下一步同上下文连续块供给/补尾与取消边界，仍不降低画质或扩展业务。见 [报告](reports/2026-11-08-v561-avatar-tail-transfer.md)。

## 2026-11-08 跨段单窗口/设备输出与像素消费优化

两段已认证源精确映射到同一设备时轴，共用一个窗口/设备会话，加入帧准入就绪门，保留256MiB像素/6秒音频界限。去除不变画面重复提交及中间时钟的无效像素转换后，一轮实测93/96帧提交窗口、92160样本完整播放；第二段约2.508秒处停止，9ms提交安全画面。5项装配、8项调度、4项原生回归及定向clippy通过，首轮资源不足失败保留。仍为整段预准备、未更新安装版、34ACC/M0不升级。下一步先核对有效帧/补尾及持续供给成本，再接在线预取和生产常驻输出。见 [报告](reports/2026-11-08-v561-prepared-sequence-output.md)。

## 2026-11-08 Rust真实帧消费与设备时钟预演

常驻worker升级私有协议2，移除Python自行启动receiver；Rust签名校验帧身份、只读取像素并按三槽代次回执。真实两任务各48帧、取消后恢复通过。新增全句有界预演：46080样本完整播放、127次时钟、33个不同帧提交窗口；实际约518ms语音后停止，17ms提交安全画面。尚未满帧/持续实时或完成映射ACL认证，不更新桌面安装组合、34ACC/M0不升级。下一步常驻工作台输出/正式媒体交付和一槽句级预取。见 [报告](reports/2026-11-08-v561-owned-avatar-frames.md)。

## 2026-11-08 设备同源PCM与形象输入

接入可选任务内有界PCM复制与完成封存，父取消、错误、摘要/样本不符、重复使用均拒绝；5项单元及2项Windows原生相邻测试通过。一次真实CosyVoice调用47040样本完整设备播放，首样本3524ms早于HTTP结束3876ms；同一源/设备epoch交给常驻形象生成49/49帧。当前先声音后渲染，不是同步播放或实时通过。下一步区分输入可用和播出授权，接正式帧池、时钟与公共窗口。见 [报告](reports/2026-11-08-v561-played-pcm-source.md)。

## 2026-11-08 常驻形象 worker 启动修复与复用

修复原生库预热前启动阻塞控制线程导致的NumPy加载卡住，以及清空子环境后的HOME缺失。真实同一GPU进程连续两任务各48/48帧，第三任务取消并实际清理后第四任务48/48帧，模型加载始终1次；本轮最终预热19.75秒、第二任务4.453秒生成1.92秒内容，持续实时仍未达到。仅诊断接收器，无公共播放/时钟装配或ACC升级。下一步同源PCM tee、正式身份帧池、设备时钟与公共窗口纵向接通。见 [报告](reports/2026-11-08-v561-resident-avatar-recovery.md)。

## 2026-11-08 常驻形象 worker 组件

新增正式私有控制/配置契约、Rust进程owner、Python常驻模型backend及独立两任务probe。3项Python和2项Rust定向测试、构建/clippy、契约生成和OpenSpec校验通过。真实两次启动均在45秒就绪期限超时，日志定位到运行环境导入阶段，未进入两任务渲染；组件未归档、公共音画和34ACC不升级。下一步定位启动导入耗时，再验同进程复用与取消、接音频时钟/正式帧池。见 [报告](reports/2026-11-08-v561-resident-avatar-worker.md)。

## 2026-11-05 迟到帧恢复及 WSL 编译能力探测

隔离调度器丢弃超过时限的帧并保留身份/代次校验；真实设备静音与合成画面停顿复现中，23 帧迟到被丢弃且之后恢复提交，7 项调度测试通过。现有 WSL 环境的 RTX 5090 小矩阵 torch.compile 验证通过，但项目独立 WSL 环境缺少模型依赖；尚未运行编译版 FlashHead，不改变正式运行路线或质量结论。见 [报告](reports/2026-11-05-v561-frame-recovery-compile-probe.md)。

## 2026-11-05 嘴部模糊与 512 长测

用户反馈 768 比 512 略有改善但嘴部仍模糊；768 离线生成约 1.5 秒／0.96 秒音频块，不能实时。512 输入图像单独 VAE 重建已有一定细节损失，不能据此排除说话生成的额外影响。原隔离 OBS 配置输出只有 384×384，也可能影响观看清晰度。512 人脸构图 60.48 秒首次全帧提交，但联合长测在 384／625 块后退出且曾出现长安全画面；M0 和画质均未闭环。见 [报告](reports/2026-11-05-v561-mouth-clarity.md)。

## 2026-11-05 人脸构图与口型质量诊断

针对嘴部变形，以人脸构图和 512×512 生成 6.72 秒真实模型对照片段，用户反馈明显改善。增加显式、可配置的单人构图，保留原图，未检测到唯一合格人脸时拒绝；3 项构图测试、真实无人脸拒绝、真实短音画 48 帧验证通过。仍是隔离诊断，未接工作台，实时长稳和最终口型质量未闭环。见 [报告](reports/2026-11-05-v561-face-composition.md)。

## 2026-11-05 V5.6.1 持续音画与十分钟失败分析

扩展隔离诊断的有界长音频，减少同帧重复像素转换/提交；60.48 秒复测 1512 帧全部提交、无记录安全画面。随后 Qwen 在线并启用隔离 OBS 的十分钟尝试在第 597 块后确认超时失败；GPU 采样最高 85°C，资源采样的进程名参数有误。已加入音频结束而帧未到齐时快速失败，M0 仍未通过。见 [报告](reports/2026-11-05-v561-10min-attempt.md)。

## 2026-11-05 V5.6.1 低尺寸音画与隔离 OBS

384×384 诊断配置结合有界传输重叠，在两次 18.24 秒真实模型/语音测试中各向窗口提交 456/456 帧、未记录安全画面；其中一次同步隔离 OBS 录制，抽帧为目标窗口，录制音轨与源语音片段相关系数 0.9995。尺寸不改生产默认；画质、生产化、10 分钟 M0 和长期实时尚未通过。首次 OBS 场景选择失败并短暂初始化默认麦克风，未开始录制，已停止并修正，详见 [报告](reports/2026-11-05-v561-384-obs.md)。

## 2026-11-05 V5.6.1 推理与帧传输重叠

隔离诊断中新增单块有界队列，让帧发送与下一块模型推理重叠，并覆盖顺序、异常和停止清理。6.72 秒真实音画在 48 帧预缓冲下提交 168/168 帧、未记录安全画面；稳态每 0.96 秒音频块仍约需 1.045 秒计算，长期实时未通过。cuDNN 本次未优于默认，不修改默认。见 [报告](reports/2026-11-05-v561-overlap-transport.md)。

## 2026-11-05 V5.6.1 真实音画断画测量

在 6.72 秒真实模型及同源语音联测中，8 帧预缓冲仅提交 92/168 帧、最长安全画面约 890 ms；改为 48 帧后提交 163/168、最长约 63 ms，但两次非严格控制条件，不能证明长期实时。已记录帧迟到和安全画面指标；正式工作台、OBS、10 分钟 M0 仍未闭环。见 [报告](reports/2026-11-05-v561-av-prefill.md)。

## 2026-11-05 V5.6.1 真实短句音画本机诊断

Rust 共享帧接收改为向消费者交付实际像素；新增隔离窗口与 WASAPI 设备时钟装配。已用真实 FlashHead 帧和同源 Qwen 语音运行 1.92 秒，48 帧收到并成功提交窗口，播放设备位置到达音频末尾。尚不是工作台生产装配、OBS 录制或长稳验收。见 [报告](reports/2026-11-05-v561-local-real-av.md)。

## 2026-11-05 V5.6.1 真实模型帧到 Rust 隔离诊断

新增 Windows 只读映射助手和 Rust Protobuf 接收器，Python 使用有界共享槽传真实 FlashHead 帧；真实模型 48 帧全部读取校验并确认，Windows 跨进程及进程退出测试 2 项通过。尚未认证 IPC 或把帧交给音频时钟与窗口，不代表播放链路完成。见 [报告](reports/2026-11-05-v561-rust-shared-frame.md)。

## 2026-11-05 V5.6.1 Windows 设备时钟适配

新增同流 WASAPI 播放样本到 V5.6.1 时钟观察的适配，检查设备流代次、已提交上界及位置倒退。转换单测与 Windows 真实设备静音播放/停止测试通过；未接动态帧、可听语音及公共窗口，不代表完整实时播放。见 [报告](reports/2026-11-05-v561-device-clock.md)。

## 2026-11-05 V5.6.1 帧调度核心

新增独立有界帧调度核心，按设备观察的已播放采样选择画面，检查 epoch、槽位代次和摘要；暂停/过期退回安全帧。已修正真实 FlashHead 16 kHz 与 WASAPI 24 kHz 时钟的换算；Windows 6 项调度测试及 3 项设备时钟测试通过。尚未连接真实共享内存和窗口，不代表真实播放链路完成。见 [报告](reports/2026-11-05-v561-frame-scheduler.md)。

## 2026-11-05 V5.6.1 帧与播放时钟契约

新增独立 Protobuf 帧引用、释放及设备时钟观察，生成 Rust/Python 等代码并通过 4 项结构及跨语言编码定向测试、生成无漂移检查。仅完成消息与校验，Rust 尚未消费真实共享帧，设备播放时钟、OBS 和 M0 均未完成。见 [报告](reports/2026-11-05-v561-media-contract.md)。

## 2026-11-05 真实模型帧共享内存诊断

完成仅供 M0 准备的 Python 双进程有界共享槽诊断；真实 FlashHead 帧 120/120 经 3 槽核验确认，5 项子进程定向测试通过。控制消息仅为诊断内部形式，不是生产跨语言协议；设备时钟、窗口、停止/失联、OBS 与 M0 仍未完成。见 [报告](reports/2026-11-05-v561-shared-frame-diagnostic.md)。

## 2026-11-05 Qwen 缓存边界与验收表纠偏

Qwen 缓存键现隔离服务端点且避免分隔符碰撞；缓存命中复检取消和期限，成功合成写缓存前再次检查。定向单元 6 项、适配集成 1 项通过。验收表及项目上下文已对齐 1.7B，34 项保持 pending；2.2–2.9 中未接线或未完整验证的任务恢复未完成。实时帧、音频时钟和 M0 仍待推进。见 [报告](reports/2026-11-05-v561-qwen-cache-boundary.md)。

## 2026-11-05 GPU 遥测修复

新增有界逐条落盘的 GPU 采样器，真实采样及无程序失败路径通过；与 15.36 秒模型诊断对齐，生成时段采得 11 个样本、零错误。短时功率和温度可观察，但不能以抽样值或单次模型耗时推断长稳及速度波动原因。实时帧传输、音频时钟、OBS 和 M0 仍未完成。见 [报告](reports/2026-11-05-v561-gpu-telemetry.md)。

## 2026-11-05 FlashHead 性能分解

有界诊断已增加高精度阶段计时和仅限试验的 cuDNN 对照。单轮数据表明视觉生成占主要耗时；默认与 cuDNN 的短样本不足以证明稳定收益，GPU 监控文件为空，尚不能解释性能波动。未改变生产默认，实时帧交付、OBS 和 M0 仍待验证。见 [报告](reports/2026-11-05-v561-flashhead-profile.md)。

## 2026-11-05 FlashHead 有界模型诊断

新增仅用于 M0 准备的有界模型诊断并实测 63 块：60.48 秒语音跨度在 ready 后约 64.64 秒处理完成，平均每 0.96 秒块耗时 1.0144 秒；RSS 采样约 2189–2195 MiB。当前路径存在积压风险，实时帧传输、音频主时钟、OBS 与 M0 均未完成。见 [报告](reports/2026-11-05-v561-bounded-model-diagnostic.md)。

## 2026-11-04 FlashHead 30 秒离线持续生成

Qwen 服务保持运行，以重复语音和授权肖像生成 30 秒文件：32 段平均 0.667 秒，总过程 50.52 秒，输出 750 帧和音轨。官方脚本缓存全部帧后写文件，尚未实现实时帧输出或长时有界内存；未进行 OBS、自然连续讲品和 M0 验收。详见 [报告](reports/2026-11-04-v561-flashhead-windows-diagnostic.md)。

## 2026-11-04 FlashHead + Qwen 首个本地样片

对齐官方依赖后，Qwen 已驻留时 Lite 加载及真实语音特征提取通过；官方编译路径因 Windows Triton 缺失失败，禁用编译后生成 2.08 秒、52 帧、含音轨的本地样片。Wav2Vec2 遮罩训练参数仍提示未初始化，eval 模式下静音一致性检查通过；用户口型/听感、实时输出、OBS 与 10 分钟 M0 仍未验。详见 [报告](reports/2026-11-04-v561-flashhead-windows-diagnostic.md)。

## 2026-11-04 FlashHead Windows 首次权重加载

Windows 首次实际装载 Lite、VAE、wav2vec2 到 RTX 5090，耗时 21.80 秒、PyTorch 显存分配约 4.00 GiB；wav2vec2 有未初始化参数警告，且实际依赖低于官方要求，正在隔离安装官方要求版本复测。未生成视频、未运行 M0；E 页面文件当前已生效但配置后的系统重启尚未确认。见 [报告](reports/2026-11-04-v561-flashhead-windows-diagnostic.md)。

## 2026-11-04 页面文件配置核对

管理员脚本已成功配置：C 盘系统管理、E 盘初始 16 GiB 最大 32 GiB；运行状态已看到 E 盘 16 GiB，Windows 提交上限约 78.84 GiB。FlashHead 入口诊断通过；配置记录仍要求重启后复核，完整模型加载及 M0 未验。详见 [报告](reports/2026-11-04-v561-flashhead-windows-diagnostic.md)。

## 2026-11-04 FlashHead Windows 依赖修复

独立 NumPy 1.26.4 与 mediapipe 导入通过；诊断进程禁用可选 TensorFlow 后，官方 FlashHead 帮助入口通过，可用 `scripts/flashhead-windows-diagnostic.ps1` 复现。未改动现有环境或系统页面文件；内存压力、真实权重加载和 M0 仍待验证。详见 [报告](reports/2026-11-04-v561-flashhead-windows-diagnostic.md)。

## 2026-11-04 FlashHead Windows 可行性诊断

现有 Windows PyTorch 2.7.1+cu128 的 GPU 运算通过；单卡源码不直接初始化 NCCL。E 盘隔离诊断已越过 xfuser 导入并确认 PyTorch 注意力回退，仍需 mediapipe 等依赖及真实模型推理验证。WSL 官方依赖下载仍在重试；两条路线均未完成 M0。见 [报告](reports/2026-11-04-v561-flashhead-windows-diagnostic.md)。

## 2026-11-04 FlashHead 模型下载核验

用户提供的 Lite、VAE 和 wav2vec2 文件已按官方哈希核对通过；官方代码已克隆到 E 盘并记录版本。现有 Qwen 1.7B 服务正常，FlashHead 需要独立 Python 3.10 和模型依赖，E 盘环境准备中；尚未加载或执行 M0。详见 [报告](reports/2026-11-04-v561-flashhead-assets.md)。

## 2026-11-04 FlashHead 下载诊断

官方与镜像小文件可达，但模型仓库的 huggingface_hub 元数据校验报错，镜像会将权重重定向官方站。已开始通过官方固定版本 curl 续传 Lite 权重至 E 盘 `.part`；完整性、VAE、wav2vec2、worker 与 M0 均未完成。见 [报告](reports/2026-11-04-v561-flashhead-download.md)。

## 2026-11-04 首轮联测使用 Qwen 1.7B

依据用户决策，新数据根及适配器默认指向当前本机 1.7B 服务，旧配置不自动修改；0.6B 留作按需优化。FlashHead Lite 与 VAE 官方固定版本、文件大小和哈希已盘点，权重及 worker 尚未就绪，M0 仍未执行。见 [ADR 0194](adr/0194-qwen-17b-initial-validation.md) 和 [联测准备报告](reports/2026-11-04-v561-flashhead-preflight.md)。

## 2026-11-04 Qwen 0.6B 来源核查

已核实官方模型卡及代码许可标注、固定版本与两份权重 SHA-256；现有服务可通过环境变量在独立端口加载其他模型。官方大文件直连下载连续中断，Xet 未有可确认进度，E 盘断点缓存保留；0.6B 未安装或验收，1.7B 服务仍正常。详见 [报告](reports/2026-11-04-v561-qwen-06b-source.md)。

## 2026-11-04 Qwen 重启后验证

本地 Qwen 已恢复；当前运行 1.7B，实际合成一次成功，2.08 秒语音耗时 7.77 秒。WSL 当前服务的模型目录仅发现 1.7B，目标 0.6B 仍待部署及验证。M0 联合验收尚未执行。见 [报告](reports/2026-11-04-v561-qwen-restart.md)。

## 2026-11-04 V5.6.1 M0 采样修正

本机已检测到 RTX 5090 Laptop 约 24 GiB 显存和约 32 GiB 内存，不再将目标机缺失列为阻塞。采样脚本拒绝复用非空证据目录，记录实际时长和采样最大间隔，并修复 GPU/内存汇总字段；10 秒短测通过，采样存在约 5.9 秒最大间隔，正式验收须检查连续性。当前 Qwen 未监听，FlashHead 及联合媒体链路尚未就绪，M0 未执行。详见 [报告](reports/2026-11-04-v561-sampler-hardening.md)。

## 2026-11-04 V5.6.1 启动装配纠偏

启动脚本此前实际上装配旧 foundation engine 和旧工作台，不能视为 V5.6.1 启动器。现已阻止该入口启动，直至新引擎、桌面程序、数据根及协议实际接通；依赖探测可单独执行。隔离测试覆盖五组启动参数和旧数据根，均按预期拒绝且不修改根目录。详情见 [报告](reports/2026-11-04-v561-launch-boundary.md)。下方早期有关启动器已完成的记录仅保留历史。

## 2026-11-04 V5.6.1 已有数据库保护

新数据根打开时先只读核验数据库版本、表和列及结构标记；识别旧 `foundation.sqlite`、未知或不完整的 `nai.db` 时拒绝，不迁移旧库。存储定向测试 13 项通过；Windows 符号链接权限测试未运行。当前启动器仍装配旧 foundation engine 和旧 Store，新数据根尚未接入实际工作台；旧工作区、审批和预算链路仍待替换。详见 [报告](reports/2026-11-04-v561-existing-db-boundary.md)。

## 2026-11-04 V5.6.1 退役方案清理

已移除 MuseTalk 独立源码、专用脚本/测试/桥接及模型副本，保留用户素材和可复用 PyTorch；对齐 0.6B 目标，修正缺配置误导及模型探测假就绪。旧 Store、engine 和 UI 中的工作区/审批/预算尚待以 V5.6.1 组合根替换，详见 [报告](reports/2026-11-04-v561-legacy-cleanup.md)。

## 2026-11-04 V5.6.1 单引擎基线启动

V5.6.1 成为当前执行基线：FlashHead Lite 单引擎 + Qwen3-TTS 0.6B + 预录动作片段 + 本机窗口/OBS；LiveAct/双引擎切换/热备/多工作区/审批/预算账本移出主线。ADR 0193 已记录，OpenSpec 变更 `openspec/changes/v561-flashhead-single-engine/` 已创建。旧 V4.8 `tests/registry.yaml` 与 164 项 ACC 只读归档；新注册表为 `tests/v561/registry.yaml`（34 项，初始 pending），检查器 `node scripts/check-v561-registry.mjs` 通过。

已完成 0.1–0.5、0.8–0.10：新 ACC/Schema/检查器、ADR、代码复用/删除映射、许可证门、目标机基线脚本、README/design/开发计划/OpenSpec 配置更新。0.6/0.7 目标机 M0 基线（FlashHead Lite + Qwen3-TTS + OBS 10 分钟）**Blocked**，等待 Windows 11 + RTX 5090 Laptop 24GB + 32GB RAM；脚本见 `scripts/v561-baseline.ps1`，状态见 `docs/reports/2026-11-04-v561-baseline-status.md`。

第二批旧 Rust 树已删除：旧 engine、budget/provider/security/knowledge/storage/upgrade/control-api/control-ipc 移除，workspace 26 → 18 包；见 `docs/reports/2026-11-04-v561-legacy-prune.md`。1.1/1.2 已完成：`adapters/storage-sqlite/src/v561.rs` 提供单数据根与最小 10 表 schema，11 项测试通过；见 `docs/reports/2026-11-04-v561-data-root-and-schema.md`。1.3a/1.4 已完成：`scripts/v561-start.ps1` 与 `nai-v561-probe` 可检查数据根/Qwen/FlashHead/Python/PyTorch/GPU/ffmpeg/OBS/音频；本机探测 overall=blocked（缺 FlashHead/torch），见 `docs/reports/2026-11-04-v561-probe-and-launcher.md`。1.5/1.6 已完成：配置脱敏/重置、明文 secret 拒绝、keyring 模块、旧资产手动导入（肖像/音频/知识，哈希，无旧许可导入）；见 `docs/reports/2026-11-04-v561-config-and-assets.md`。1.7 已完成：`scripts/v561-uninstall.ps1` 与 `scripts/v561-reinstall.ps1`（数据根默认保留）。2.x Qwen3-TTS 已完成：1.7B CustomVoice、24k WAV、非流式、RTF≈1.5；适配器/探测/缓存/16k-48k 重采样完成，见 `docs/reports/2026-11-04-qwen3-tts-capability.md`。下一步：1.3b（许可/权重来源）、3.x FlashHead worker；目标机 M0 仍 Blocked。

## 2026-11-02 虚拟摄像头与 OBS 目的地

虚拟摄像头和独立音轨按目的地分别报告连接、源与真实信号。公共画面仍走窗口。虚拟摄像头只出画面。独立音轨只出声音。未观察保持未知。`audit_dest` 是描述符的纯函数。kernel `obs_dest` 10 项、OBS 分层回归 12 项、工作台目的地 7 项和直播准备清单 7 项通过。2.4.2 已勾选。见 [报告](reports/2026-11-02-obs-destinations.md)。

## 2026-11-02 形象视频导入

工作台已接入合法 MP4 选择、导入、容器头预处理、使用权确认、私有源预览、有界检查缓存和撤权。草稿种类为 avatar_video_draft，写实驱动恒为 model_missing。预处理只读 ftyp 与 mvhd，上限 32 MiB、1 秒至 120 秒。预览是已准入源视频。撤权丢掉缓存并禁止取消撤销。备份复制源 MP4，不复制检查缓存。avatar-files 库 10 项通过，存储视频备份与清空 2 项、真实 IPC 1 项、桌面私有预览 1 项通过。2.4.1 已勾选。见 [报告](reports/2026-11-02-avatar-video-import.md)。

## 2026-11-02 工作台形象接入

工作台一键生成、预览、选择和公共输出状态落在 `nai-media-core` 的 `CharacterWorkbench`。生成绑定已准入许可并打开私有预览。预览只允许待机与说话，其他动作具名 UNSUPPORTED_ACTION。选择记录工作区形象，状态仍为 Preview。公共输出后端保持 builtin-2d。选择不是播放许可。桌面壳已接线生成/预览/选择/撤权命令。`nai-media-core` 库 91 项通过，其中工作台 7 项。2.4 已勾选。见 [报告](reports/2026-11-02-character-workbench.md)。

## 2026-11-02 形象许可绑定

许可绑定落在 `nai-media-core` 内存账本。已准入许可的包摘要和权利摘要必须与形象身份一致才打开预览宿主。撤权取消宿主并清空动作/媒体引用，该许可进入撤销集合。恢复已撤权利或旧 epoch 被拒绝。该绑定不发出 PublicActive，不接入工作台或公共 keeper，也不是播放许可。`nai-media-core` 库 83 项通过，其中许可 6 项。2.3 已勾选。见 [报告](reports/2026-11-02-character-license-bind.md)。

## 2026-11-02 形象私有预览宿主

独立私有预览宿主落在 `nai-media-core`。打开即为 Preview，按已播放源样本选帧（每帧 800，上限 480000）。取消进入 Revoked，失联进入 Lost；此后视图不含动作或媒体，时钟推进被拒绝。该宿主不发出 PublicActive，不打开声卡，不接入公共 keeper，预览不是播放许可。`nai-media-core` 库 77 项通过，其中宿主 7 项。2.2 已勾选。见 [报告](reports/2026-11-02-character-preview-host.md)。

## 2026-11-02 形象生产契约

形象身份、版本、运行状态、动作和有界媒体已写入 `schemas/domain/media.proto` 并生成 Rust/TS/C++。结构校验钉在 512×288、24 kHz 单声道、每帧 800 样本、最多 480000 样本。撤权、失联或不可用不得带着公共活动的动作和媒体。该校验只约束消息形状，播放许可仍由执行租约签发。`nai-contracts` 库 9 项和协议 8 项通过。2.1 已勾选。见 [报告](reports/2026-11-02-character-production-contract.md)。

## 2026-11-01 授权公共音画设备时钟与隔离 OBS

授权本地 Qwen 单句走同一条受控 WASAPI 公共执行。时间线 16 行，流代次 1，设备频率 384000，已播放 35979，当前帧源样本 35200。隔离 OBS 留下 512×288 H.264 窗口录像 131018 字节，1799 个视频块，容器时长 59966 毫秒。静音初始化不再发布句级设备时钟。1.3.10 整项已勾选。正式公共画面后端选择 BuiltinAvatar，成本见 ADR 0192，1.4 已勾选。见 [报告](reports/2026-11-01-public-device-clock-obs.md)。

## 2026-11-01 OBS 检测分层报告

OBS 检测分开报告进程、场景/来源、窗口捕获、声音路由和实际信号。未观察为未知。本机 obs64 pid 44740 在跑，其余四层未知，就绪为 Blocked。进程存在不是接入成功。kernel `obs` 12 项和直播准备清单 4 项通过。1.3.31 已勾选。1.3.10 整项和 1.4 未勾选。见 [报告](reports/2026-11-01-obs-detection.md)。

## 2026-11-01 隔离实验事件等待后先停再检租约

实验驱动在事件等待返回后先检查停止再消费外部租约，才允许发布观测。停止不单独撤销。等待上限内仍可能跑完当前等待。`clocked-experiment` 库 27 项通过。1.3.30 已勾选。1.3.10 整项和 1.4 未勾选。见 [报告](reports/2026-11-01-wasapi-wait-lease.md)。

## 2026-11-01 隔离实验暂停路径消费外部租约

实验暂停路径在发布观测前消费外部无阻塞租约。回调失效则撤销并停止观测发布，该停止不是设备故障。`clocked-experiment` 库 26 项通过。1.3.29 已勾选。1.3.10 整项和 1.4 未勾选。见 [报告](reports/2026-11-01-wasapi-hold-lease.md)。

## 2026-11-01 隔离实验撤销后已提交游标保持

实验写入成功提交后，栅栏撤销拒绝后续写入，已提交游标保持原值。该保持不是操作系统缓冲区撤回或硬件静音。`clocked-experiment` 库 25 项通过。1.3.28 已勾选。1.3.10 整项和 1.4 未勾选。见 [报告](reports/2026-11-01-wasapi-keep-submitted.md)。

## 2026-11-01 隔离实验探测析构有界停止

探测析构最多等待 500ms；超时脱离线程所有权，该超时不是硬件静音。`clocked-experiment` 库 24 项通过。1.3.27 已勾选。1.3.10 整项和 1.4 未勾选。见 [报告](reports/2026-11-01-wasapi-bounded-drop.md)。

## 2026-11-01 隔离实验写入消费外部无阻塞租约栅栏

实验音频写入在武装后消费调用方的无阻塞租约回调。回调失效则撤销并停止提交，该停止不是设备故障。未武装时不查询该回调。`clocked-experiment` 库 23 项通过。1.3.16 已勾选。1.3.10 整项未勾选。见 [报告](reports/2026-11-01-wasapi-external-lease.md)。

## 2026-11-01 隔离实验单次短期租约与失联到期撤销

实验设备栅栏只签发一次本地短期租约，最长 500ms，不续租。到期视为失联并撤销，已到期的写入不再提交。外部受控武装状态不在本地到期。`clocked-experiment` 库 22 项通过。1.3.15 已勾选。1.3.10 整项未勾选。见 [报告](reports/2026-11-01-wasapi-experimental-lease-expiry.md)。

## 2026-11-01 隔离进程有界终止卡住的媒体任务

父进程可以在期限内强制结束已卡住的 Windows 子进程。等待超时保留子进程句柄。进程退出不是硬件静音。无设备超时 1 项和静音设备子进程 1 项通过。1.3.14 已勾选。1.3.10 整项未勾选。见 [报告](reports/2026-11-01-wasapi-process-isolation.md)。

## 2026-11-01 隔离实验有界 PCM 与失败回滚

默认关闭的同流 WASAPI 实验后端只接受最多 480000 个 24 kHz 单声道样本。空或超限在打开设备前拒绝。写入失败撤销一次性栅栏。过期租约不能再激活。失败后用新栅栏和下一流代次再开。`clocked-experiment` 库 21 项通过，有界 PCM 集成 1 项通过。1.3.13 已勾选。1.3.10 整项未勾选。见 [报告](reports/2026-11-01-wasapi-experimental-pcm-fault.md)。

## 2026-11-01 隔离同流 WASAPI 实验后端

默认关闭的同流 WASAPI 实验后端在同一 `AudioClient` 上写入并读取 `IAudioClock`。未激活时只写静音。门控撤销后不再提交。错误流代次拒绝观测。有界停止 500ms 内退出。`clocked-experiment` 库 19 项通过，静音设备 1 项通过。1.3.12 已勾选。1.3.10 整项未勾选。见 [报告](reports/2026-11-01-wasapi-clocked-experiment.md)。

## 2026-11-01 公共窗口按 cue 区间映射源样本

公共执行把同一条受控 WASAPI 流上已绑定的第一段 cue 设备帧区间映射为句内源样本后再选帧。区间尚未成立、区间前和区间后的静音不推进该句。取消或 `DEVICE_LOST` 拒绝映射。`public_cue` 7 项和 `clocked-experiment` 17 项通过。1.3.11 已勾选。1.3.10 整项未勾选。见 [报告](reports/2026-11-01-public-cue-interval.md)。

## 2026-11-01 静音设备上按已播放样本出画

Windows 默认输出上静音 PCM 加内置 2D。当前帧源样本 8000，已播放 8601，提交 9840，流代次 1，设备频率 384000，提交窗口超前。`played_av` 1 项通过。1.3.10.3 已勾选。1.3.10 整项和 1.3.11 未勾选。见 [报告](reports/2026-11-01-public-played-av.md)。

## 2026-11-01 公共设备流失败停播

探测端失败时公共执行具名 `DEVICE_LOST` 停播，清空设备时钟观测并撤销选帧。宿主拒绝仍带着旧观测的失联状态。`public_device_loss` 1 项和宿主时钟 3 项通过。1.3.10.2 已勾选。1.3.10 整项和 1.3.11 未勾选。见 [报告](reports/2026-11-01-public-device-lost.md)。

## 2026-11-01 公共窗口按已播放样本选帧

Windows 公共执行用同一条受控 WASAPI 流填写设备时钟，并用 `PlayedFrameBoard` 按已播放源样本选帧。提交游标不选帧。时钟未确认时画面待机。字幕仍按提交游标。`played_frame` 13 项和公共输出 keeper clippy 通过。1.3.10.1 已勾选。1.3.10 整项和 1.3.11 未勾选。见 [报告](reports/2026-11-01-public-played-frame.md)。

## 2026-11-01 记录解码设备操作的跨度和空档

两个新进程各计入一次 512×288 窗口。墙钟是 17.875 秒和 18.672 秒，合 178.75 和 186.72 毫秒/帧。解码是 11.663 秒和 12.548 秒。SM 时钟中位都是 180 MHz，显存时钟都是 9001 MHz。随后各 4 个诊断批次的解码设备时间占事件跨度的 0.960 到 0.982，跨度内空档是 2.071 到 5.086 毫秒，空档条数都是 346。32 毫秒线不放宽。见 [报告](reports/2026-11-01-musetalk-serial-512-decode-span.md)。

## 2026-11-01 记录跨度内空档的条数和最长空档

两个新进程各计入一次 512×288 窗口。墙钟是 13.656 秒和 14.625 秒，合 136.56 和 146.25 毫秒/帧。UNet 是 3.926 秒和 4.209 秒，解码是 9.228 秒和 9.859 秒。SM 时钟中位是 240 MHz 和 217 MHz，显存时钟都是 9001 MHz。随后各 4 个诊断批次的空档条数都是 1254，空档中位是 0.004 到 0.005 毫秒，最长空档是 0.214 到 9.964 毫秒。32 毫秒线不放宽。见 [报告](reports/2026-11-01-musetalk-serial-512-unet-gaps.md)。

## 2026-11-01 记录设备操作簇的跨度

两个新进程各计入一次 512×288 窗口。墙钟是 11.172 秒和 9.969 秒，合 111.72 和 99.69 毫秒/帧。UNet 是 3.295 秒和 2.912 秒，解码是 7.291 秒和 6.462 秒。SM 时钟中位是 292 MHz 和 375 MHz，显存时钟都是 9001 MHz。随后各 4 个诊断批次的重叠是 0 毫秒，跨度内空档是 60.211 到 112.796 毫秒，跨度外是 0.250 到 1.469 毫秒。32 毫秒线不放宽。见 [报告](reports/2026-11-01-musetalk-serial-512-unet-span.md)。

## 2026-11-01 拆开 UNet 事件和设备时间

两个新进程各计入一次 512×288 窗口。UNet 是 2.361 秒和 1.048 秒，墙钟 5.0 秒和 3.234 秒，合 50.0 和 32.34 毫秒/帧。显存时钟中位是 14001 MHz 和 9001 MHz。随后各 4 个诊断批次的设备时间之和是 20.099 到 24.728 毫秒，核调用次数都是 1255。事件跨度分别是 109.195 到 152.584 毫秒，以及 32.08 到 38.133 毫秒。32 毫秒线不放宽。见 [报告](reports/2026-11-01-musetalk-serial-512-unet-split.md)。

## 2026-11-01 三个冷启动的 512 串行窗口

三个新进程各做两次 512×288 计入窗口。UNet 是 2.305、2.36、2.265、2.406、2.303、2.347 秒，墙钟 4.609 到 4.75 秒，合 46.09 到 47.5 毫秒/帧。时钟中位是 1687 到 1920 MHz。进程 1 的最低时钟是 1245 和 1372 MHz，UNet 仍在 2.3 秒这一档。32 毫秒线不放宽。见 [报告](reports/2026-11-01-musetalk-serial-512-cold.md)。

## 2026-11-01 512 串行窗口的 UNet 采样

官方串行的两次 512×288 计入窗口是 31.87 和 36.09 毫秒/帧。UNet 按批是 32.7 到 74.7 毫秒，以及 40.3 到 90.9 毫秒。窗口内采样的软件功耗上限全部为 Active，时钟分别在 1125 到 1612 MHz 和 1492 到 1927 MHz。上一进程 2.3 到 2.4 秒的 UNet 这次没有出现。32 毫秒线不放宽。见 [报告](reports/2026-11-01-musetalk-serial-512-trace.md)。

## 2026-11-01 512 融合分开重复

官方串行路径上把 512×288 分开测了三次。不紧跟 960 的 100 帧是 47.66 毫秒/帧，紧跟 960 的是 47.97，再重复一次是 48.75。融合是 0.638、0.689、0.642 秒。上一窗的 31.87 毫秒/帧和 0.220 秒融合没有再次出现。三次都高于 32 毫秒，研究时间表不变。见 [报告](reports/2026-11-01-musetalk-serial-512-repeat.md)。

## 2026-11-01 512 合成尺寸对照

官方解码串行先测 960×540，100 帧墙钟 4.078 秒，40.78 毫秒/帧。随后同进程把画面、人脸框和掩码缩到 512×288，100 帧墙钟 3.187 秒，31.87 毫秒/帧。潜变量仍来自 960 人脸裁剪。解码 1.748 秒对 1.964 秒，没有变快；融合 1.154 秒对 0.220 秒。31.87 只比 32 少 0.13 毫秒，不改研究时间表。没有声卡、语音或 60 秒播放。见 [报告](reports/2026-11-01-musetalk-serial-512.md)。

## 2026-11-01 MuseTalk 重叠与串行对照

单独两路重叠是 48.6 毫秒/帧，没有达到 32 毫秒。同一进程的官方解码串行是 42.65 毫秒/帧。串行之后的一次重叠窗口是 30.16 毫秒/帧，研究稳态仍用串行解码。400 毫秒语音特征单独计时 0.027512 秒，和整文件第一帧不一致。见 [报告](reports/2026-11-01-musetalk-overlap.md)。

## 2026-11-01 已播放样本选帧

`PlayedFrameBoard` 用已播放源样本选当前帧。预填帧在播到自己的序号前留在队列里，迟到帧不追播，代次不符、位置回退或撤销时回到安全待机。队列最多 16 帧。公共窗口仍按提交样本选图，研究进程未进入 keeper。见 [报告](reports/2026-11-01-played-frame-board.md)。

## 2026-11-01 第一段 cue 的设备帧区间

句子开始前设备位置 51128，折成 6391 个设备帧，已播放 0，区间数 0。放开后第一段起点 8832、终点先到 11712，折成 1440 个源样本，当时已播放 233。句中静音后终点收到 12192，已播放停在 1680。之后设备位置到 205120，折成 25640 个设备帧，已播放仍是 1680。公共 CPAL 仍不填设备时钟。见 [报告](reports/2026-11-01-public-device-clock-span.md)。

## 2026-11-01 重放旧租约后时钟停住

句子进行中重放旧租约。提交停在 1440，已播放停在 676，没有超过这个上限。流退出后再等 50 毫秒，设备位置停在 27720。公共 CPAL 仍不填设备时钟。见 [报告](reports/2026-11-01-public-device-clock-cancel.md)。

## 2026-11-01 该句提交上限

同一条实验流已播放 436、该句已提交 1440，整段长度 24000。1441 仍小于整段，但超过 1440 被拒绝。公共 CPAL 仍不填设备时钟。见 [报告](reports/2026-11-01-public-device-clock-cue-cap.md)。

## 2026-11-01 观测代次对齐租约

同一条实验流在租约代次 1 下读到已播放 171、提交 1200、位置 15032。代次 2 和代次 0 都被拒绝。公共 CPAL 仍不填设备时钟。见 [报告](reports/2026-11-01-public-device-clock-epoch.md)。

## 2026-11-01 句中静音时钟继续走

句子进行中插入静音后，已播放样本停在 1920，提交样本也停在 1920。静音窗口里设备位置从 54576 走到 154408，约合 6239 个源样本。静音结束后已播放 2127、提交 3360。公共 CPAL 仍不填设备时钟。见 [报告](reports/2026-11-01-public-device-clock-gap-silence.md)。

## 2026-11-01 句子开始前的静音

栅栏放开前设备位置到 151872，已播放和提交都是 0。放开后该句已播放 275，小于这段前置位置折合的 9492 个源样本。公共 CPAL 仍不填设备时钟。见 [报告](reports/2026-11-01-public-device-clock-leading-silence.md)。

## 2026-11-01 静音流停止后按代次重开

代次 1 停在设备位置 43200。下一条流启动前位置是 0，代次为 2，已播放和提交都从 0 开始，之后已播放 1018、提交 2400、位置 28584 仍通过原接纳规则。公共 CPAL 仍不填设备时钟。见 [报告](reports/2026-11-01-public-device-clock-rebuild.md)。

## 2026-11-01 同一条实验流的设备时钟观测

静音同流读到频率 384000、流代次 1。播放中已播放 1395、提交 2400、设备位置 39224，接纳规则通过；停止后冻结在已播放 1645、提交 2400、位置 43216。公共 CPAL 仍不填设备时钟。见 [报告](reports/2026-11-01-public-device-clock-same-stream.md)。

## 2026-11-01 公共输出设备时钟接纳条件

宿主接受与当前输出、准备身份绑定且已播放样本不超过提交样本的设备时钟观测；没有回执或空观测仍拒绝。公共 CPAL 播放继续不填该字段，研究帧没有进入公共窗口。见 [报告](reports/2026-11-01-public-device-clock-bound.md)。

## 2026-11-01 本机播放暂停一秒

同一条 4 秒 Qwen 音频在约 1.14 秒处暂停 1 秒。暂停期间已播放样本停在 27312，提交样本停在 27840，两个都没有前进。恢复后 100 个时刻全部呈现，停止后位置不再前进。没有推流、OBS 或公共输出。见 [报告](reports/2026-11-01-musetalk-device-pause.md)。

## 2026-11-01 4 秒播放连续三次

同一条 Qwen 音频连续冷启动三次，每次 100 个时刻全部呈现，四秒都是 25/25。停止原因都是探针主动 `stop`，停止后位置没有前进。已播放样本停在 95308 到 95488，提交样本都是 96000。没有加长预填，没有换后端，没有推流或 OBS。见 [报告](reports/2026-11-01-musetalk-device-repeat.md)。

## 2026-11-01 本机播放按秒分桶

同一条 4 秒 Qwen 音频再次本地播放。4 个音频秒都是呈现 25、缺失 0。发出播放时显卡为 57°C、217 MHz、7735 MiB、利用率 0%。停止原因没有进入这次 JSON。没有推流、OBS 或公共输出批准。见 [报告](reports/2026-11-01-musetalk-device-second-buckets.md)。

## 2026-11-01 本机播放时钟与停止链

同一条 4 秒 Qwen 音频在默认声卡上播完：已播放样本 96000、提交样本 96000，停止原因为片段结束，停止后位置不再前进。研究帧按已播放样本选择，100 个时刻里呈现 18、缺失 82。这没有达到模拟时钟的 0.98。没有推流、OBS 或公共输出批准。见 [报告](reports/2026-11-01-musetalk-device-clock.md)。

## 2026-11-01 写实探针稳态 25 FPS

同一授权视频与预录 Qwen 特征，预热后预填 8 帧，模拟时钟 60 秒呈现 1500/1500、缺帧 0。预填 0.375 秒。只证明研究探针的模拟时钟，没有硬件播放、OBS 或公共输出。见 [报告](reports/2026-11-01-musetalk-steady-fps.md)。

## 2026-10-31 公共执行栅栏与同流隔离整合

Windows 静音实测项目执行栅栏控制同流音频、新挑战续租及重放旧租约停止通过；仍为构造夹具，实验内层 500ms 限制、生产同流接线/认证 IPC 与真实音画未闭环，见 [报告](reports/2026-10-31-native-fence-clock-integration.md)。

## 2026-10-31 实验音频外部栅栏

同流实验支持外部权限检查，11 项适配器与 4 项静音设备/入参测试通过；真实挑战续租、认证 IPC 和公共输出仍未接入，见 [报告](reports/2026-10-31-wasapi-external-fence.md)。

## 2026-10-31 WASAPI 实验短期租约

实验栅栏支持不超过 500ms 的一次性期限，11 项定向和 3 项静音设备测试通过；可信跨进程续租、生产授权及真实音画仍未实现，见 [报告](reports/2026-10-31-wasapi-experimental-lease.md)。

## 2026-10-31 WASAPI 实验进程隔离

静音设备子进程主线程模拟卡住，父进程强制结束后新客户端可重新打开设备；生产音频宿主、COM 卡死及硬件静音仍未闭环，见 [报告](reports/2026-10-31-wasapi-process-isolation.md)。

## 2026-10-31 WASAPI 实验停止期限

新增有界等待并验证正常设备 500ms 内退出及超时明确报错；Drop 仍可能无界等待，设备断连/进程隔离未闭环，见 [报告](reports/2026-10-31-wasapi-stop-deadline.md)。

## 2026-10-31 WASAPI 实验故障注入

实验写入提交及设备时钟校验失败撤销；9 项定向及 2 项静音设备测试通过。设备拔出、写入中撤销竞态和生产租约仍待验证，见 [报告](reports/2026-10-31-wasapi-fault-injection.md)。

## 2026-10-31 同流实验一次性撤销

实验后端加入不可重新激活的撤销栅栏，7 项适配器测试与 2 项静音设备测试通过；设备故障注入与生产租约仍未完成，见 [报告](reports/2026-10-31-wasapi-experimental-fence.md)。

## 2026-10-31 同流 WASAPI 实验 PCM

默认关闭的实验后端接入有界 PCM 和设备位置，适配器 6 项及真实静音设备 2 项通过；可信租约、断连和真实非零播放未完成，公共输出未接入，见 [报告](reports/2026-10-31-wasapi-experimental-pcm.md)。

## 2026-10-31 同流 WASAPI 静音实验

新增默认关闭的同流静音实验后端；真实 Windows 设备门控和时钟测试通过，业务 PCM、失联及公共输出接线仍未实现，见 [报告](reports/2026-10-31-wasapi-clocked-experiment.md)。

## 2026-10-31 非整数采样率边界

句子设备时钟补充 44.1k→24k 边界测试，设备时钟 6 项通过；生产同流 WASAPI 适配仍未实现，见 [报告](reports/2026-10-31-cue-fractional-rate.md)。

## 2026-10-31 设备流句子区间映射

实现连续 cue 设备区间到源样本映射，排除区间外静音；5 项时钟测试与 1 项真实静音设备测试通过。公共输出同流后端及可信 cue 绑定仍未实现，见 [报告](reports/2026-10-31-cue-device-position.md)。

## 2026-10-31 设备到源样本时钟

设备时钟校验后可映射连续流源样本，4 项定向测试和 1 项真实静音设备测试通过；cue 偏移和公共输出同流适配仍未实现，详见 [报告](reports/2026-10-31-device-source-clock.md)。

## 2026-10-31 设备与源采样率映射补验

真实静音 WASAPI 设备验证 48 kHz 设备位置与 24 kHz 源样本映射的帧索引一致；生产同流适配器仍未实现，见 [报告](reports/2026-10-31-device-rate-mapping.md)。

## 2026-10-31 公共输出时钟边界补验

确认独立 WASAPI 时钟不能用于 CPAL 流，新增宿主拒绝未认证观测回归测试并通过；同流 WASAPI 适配和产品接线仍待实施，见 [报告](reports/2026-10-31-public-clock-boundary.md)。

## 2026-10-30 公共输出设备时钟契约

设备时钟可选元数据与跨语言生成已完成、无漂移；宿主在可信同流适配完成前拒绝该观测，真实设备接线仍未实现。见 [报告](reports/2026-10-30-public-device-clock-contract.md)。

## 2026-10-30 公共输出设备时钟接入设计

明确公共输出的提交位置不能冒充硬件播放位置，需在同一受控音频流获取设备时钟；规格已补充，契约及接线尚未实施，详见 [报告](reports/2026-10-30-public-device-clock-design.md)。

## 2026-10-30 Windows 音频设备时钟映射

真实静音 WASAPI 时钟到视频帧索引、停止冻结验证通过（48 次观测）；媒体时钟定向 10 项通过。新工作台公共输出仍以提交进度驱动画面，写实模型未接入硬件时钟，见 [报告](reports/2026-10-30-device-clock-video-mapping.md)。

## 2026-10-30 写实形象时间戳探针

研究路径修正 30→25 FPS 时间映射，模拟音频时钟的有界队列按期丢旧帧并支持代次撤销；60 秒匹配 1460/1500 帧，仍有 40 次缺帧。实际声卡时钟、公共输出及 OBS 未验，见 [报告](reports/2026-10-30-musetalk-timestamp-probe.md)。

## 2026-10-30 连续帧瓶颈验证

分阶段实测 VAE 解码及回传为最大单项；GPU 字节打包实验 60 秒欠帧 27，同脚本原路径欠帧 8，受运行负载差异影响无法证明提速，实验默认关闭。音画时钟及持续稳定仍未闭环，见 [报告](reports/2026-10-30-musetalk-stream-bottleneck.md)。

## 2026-10-30 真人视频驱动连续帧探针

60 秒 25 FPS 模拟消费，991 帧成功、509 次欠帧，平均约 16.5 FPS，未达直播门槛；最大队列 5/8。无声音或 OBS 证据，优先定位持续性能并比较备选后端，详见 [报告](reports/2026-10-30-musetalk-stream-probe.md)。

## 2026-10-30 真人视频预计算后的渲染验证

参考上游提前计算帧特征并预热，120 帧单次实测 1 帧批次 17.45 FPS、4 帧批次 26.40 FPS，仍为完整预录音频离线短片，不代表直播、长稳或流式首包通过。UNet 间歇性装载失败仍需排查；详见 [报告](reports/2026-10-30-musetalk-prepared-throughput.md)。

## 2026-10-30 真人视频分割掩码复用研究

真实分割模型与授权视频 120 帧逐像素等价；一次准备 13.563 秒、复用融合 1.995 秒（原分割融合 12.533 秒），仍非端到端实时证据。完整样片两次模型装载 OOM，保持未闭环；详见 [研究报告](reports/2026-10-30-musetalk-mask-reuse.md)。

## 2026-10-30 真人视频驱动有界批量推理研究

同素材定位缓存命中后，逐帧和四帧渲染分别 42.156/60.078 秒；四帧未提速，默认保留逐帧。首次批量运行在模型加载遇 CUDA OOM，复测成功，原因未确定；规格任务保持进行中，详见 [研究报告](reports/2026-10-30-musetalk-batch-experiment.md)。下一步研究可复用分割融合及加载稳定性，不能据此宣称实时或产品验收通过。

# nai 开发任务与验收跟踪

真人视频样片前置检查（2026-10-30，进行中）：新增只读准备检查脚本，5 项已有模型权重摘要通过；4 项模型配置仅为镜像候选、官方源直连超时未独立核验，S3FD/ResNet18 及许可闭包待查，Qwen 8000 端口不可达，授权真人视频待提供。尚未运行完整推理，详见 [报告](reports/2026-10-30-realistic-avatar-readiness.md)。

同日后续：用户已确认真人视频素材与肖像授权，视频可解码并制备本地 5 秒研究片段；沙箱外核实本地 Qwen 可用并实际合成 4 秒音频。S3FD 部分下载保留、ResNet18 候选已取得但完整身份/许可仍待核验，尚未生成写实口型；详见 [报告](reports/2026-10-30-realistic-video-qwen-check.md)。

同日后续：S3FD 完整摘要及四份模型配置官方对象标识已核验；11 项文件装配到 E 盘离线研究目录，VAE/Whisper/UNet GPU 加载和授权视频帧＋Qwen 音频单帧诊断通过。输出仍模糊、未生成视频，真实定位融合、连续音画与许可闭包待完成，见 [报告](reports/2026-10-30-musetalk-real-input-frame.md)。

同日写实样片：真实 S3FD/DWPose 逐帧定位、Qwen 音频驱动、MuseTalk 和分割融合生成 4 秒 960×540 视频，120 帧和音轨可解码；离线耗时 90.49 秒，原素材硬字幕保留。人工试听/画质评价、实时、OBS、生产后端和许可闭包尚未验收，见 [报告](reports/2026-10-30-musetalk-video-reference-sample.md)。

样片用户反馈声音正常、口型可接受；同机一次分阶段复测整体 81.313 秒，定位 26.109 秒、推理融合编码 38.829 秒；仍非实时和正式验收，详见 [性能记录](reports/2026-10-30-musetalk-reference-profile.md)。

定位缓存研究（2026-10-30，进行中）：120 帧身份绑定缓存及损坏拒绝定向测试通过，真实素材验证 miss 后 hit；命中后的模型加载因 CUDA OOM 失败，Windows 不支持尝试的 expandable_segments，尚无复用后完整音画或性能结论，见 [报告](reports/2026-10-30-musetalk-location-cache.md)。

同日后续：独立内存诊断与缓存命中后完整 120 帧样片成功，FFmpeg 解码通过；命中实验 66.453 秒含逐帧同步探针，与旧未命中实验计时方式不同，不作精确提速结论。已有模型加载失败根因仍未确定，仍不实时，详见 [报告](reports/2026-10-30-musetalk-cache-hit-result.md)。

设计增补（2026-10-30，规格阶段）：吸收 CreatorBox 公开体验与接口思路，明确真人视频优先、统一智能体驱动、私人预览、可替换渲染后端、音画可观测和 OBS 独立状态；写实及个人工作台活动 OpenSpec 已新增场景和任务，尚未实现或验收，见 [设计增补](v52-agent-avatar-creatorbox-optimization.md) 与 [报告](reports/2026-10-30-creatorbox-design-optimization.md)。

个人直播偏好契约（2026-10-30，进行中）：新增仅表示互动模式、触发方式、知识范围和0–100抽样比例的 JSON Schema，并由既有生成器生成 TS；契约不能授予平台或媒体许可。偏好边界测试及生成/校验清单一致性定向测试通过，完整 schema 生成无漂移。尚未持久化、迁移、接 UI/智能体或改变现有预算/批准，详见 [报告](reports/2026-10-30-personal-live-policy-contract.md)。

共同架构与完成标准（2026-10-30，规格阶段）：个人工作台与写实数字人活动 OpenSpec 增加职责/依赖、可替换、按需加载、真实易用性和同机性能验收，以及按改动闭包测试的要求；新增任务均未完成。详见 [报告](reports/2026-10-30-shared-architecture-completion-criteria.md)。

个人直播工作台简化（2026-10-30，规格阶段）：新增 OpenSpec `v52-personal-live-workbench` 与 [ADR0191](adr/0191-personal-live-mode.md)，覆盖个人默认无限预算、手动/显式自动回答、免逐句人工审批、自动准备和真实停止/权限边界。当前仅规格，尚未修改运行时或验收；历史有限预算、账本及团队模式保留，实施须先解决现有主规格适用冲突和迁移。

MuseTalk 主权重（2026-10-30）：1.5 UNet 下载完成且官方 SHA-256 一致；VAE、Whisper、人脸解析权重已固定版本与摘要并启动隔离下载，完成状态待核验。其他模型与配置、许可和完整推理仍未闭环，详见 [报告](reports/2026-10-30-musetalk-dwpose-real.md)。

真实 DWPose 实验（2026-10-30）：从上游所列镜像断点下载的权重与官方 SHA-256 一致，以有限 safe_globals 安全加载，在隔离 RTX 5090 对授权 `jjf.jpg` 单次 `inference_topdown` 得到有限的 133 点；未认证准确率。MuseTalk 1.5 权重仍在续传，其他权重/许可未闭合，完整模型、真人输出/OBS 未验证。详见 [报告](reports/2026-10-30-musetalk-dwpose-real.md)，ACC 不变。

MMCV CPU 原生扩展（2026-10-30）：E盘固定官方 v2.0.1 研究源码，仅将 Windows 编译标准改 C++17，CPU wheel 成功构建，CPU NMS及姿态 API 通过；以随机权重/空白图实测上游 DWPose 配置在 RTX 5090 产生 133 点形状，仅验证执行路径。CUDA NMS 明确不支持；真实模型权重、许可、效果及全部 GPU 算子仍未验证。详见 [报告](reports/2026-10-29-musetalk-python-dependencies.md)，不改变正式应用或验收状态。

MuseTalk 隔离依赖（2026-10-29，进行中）：NumPy 1.23.5 和上游 Python 依赖已安装，NumPy→CUDA 实测通过；PyTorch 2.7.1+cu128、torchvision 0.22.1+cu128，157 包元数据检查通过。OpenMMLab Python 包已安装但 mmcv-lite 缺少原生 `mmcv._ext`，官方索引直连证书吊销查询离线，CUDA 工具包版本不匹配，完整原生扩展及模型权重仍未完成。详见 [报告](reports/2026-10-29-musetalk-python-dependencies.md)；没有改变正式运行版或验收状态。

V5.2 主组合与 GPU 盘点（2026-10-29）：[ADR0190](adr/0190-v52-primary-composition.md) 确认 React 与单机写实方向，[组合及验收追踪](v52-primary-composition.md)保留 V4.8 正式注册表及原状态。E 盘隔离环境完成 PyTorch 2.7.1+cu128 wheel 校验与安装，RTX 5090 sm_120 实际 CUDA 矩阵乘法通过；本地 Qwen 已知端口当前不可达，型号/流式/取消/峰值未知。仅盘点与算子证据，模型推理、可执行 profile、验收基线切换和直播认证未完成；见 [报告](reports/2026-10-29-v52-primary-gpu-inventory.md)。

V5.2 审视与实施规划（2026-10-29）：建立 [差距与任务规划](v52-implementation-review-and-plan.md)。V5.2 尚未切换为仓库正式基线，现有 V4.8 注册表与164项状态保持；PyTorch 官方 CUDA wheel 已下载并通过摘要校验，尚未安装或验证 GPU。优先基线/配置冲突、本机 Qwen 盘点与写实模型真实参考，同步保留用户要求的真人画面路线。

真人效果数字人优先（2026-10-29，进行中）：按用户要求不再以基础开闭嘴图片作为前置路线；优先验证照片/视频加真实语音驱动的 MuseTalk 1.5，RTX 5090 Laptop 约 24 GB 显存已只读检测。已建立 v49-realistic-avatar 规格；权重与依赖许可核验、真实生成、Windows 正式后端、公共输出及 OBS 尚未实现或验证。见 reports/2026-10-29-realistic-avatar-direction.md；原有安全、授权和撤权要求不变。

MuseTalk 候选源码已固定至 `0a89dec45a0192b824e3cf4daf96c239440c5ed8` 并保存在 E 盘隔离目录；官方依赖清单和主要许可已初查。旧 CUDA/PyTorch 与 RTX 5090 的兼容性尚未实测，权重闭包及传递许可仍未核完，真实生成未执行；详见上述报告。

隔离 Python 3.10.19 和虚拟环境已建于 E 盘；官方 CUDA 版 PyTorch 3 GiB 下载/解包中断并中止，Hugging Face 直连超时，GPU 运算及权重固定未完成。源码还存在 S3FD 自动下载路径，须纳入受控权重闭包。详见上述报告。

无代理续传（2026-10-29）：PyTorch 官方索引直连可用，Hugging Face 连接超时；E 盘脚本已实测从既有偏移续传，完整文件及 SHA-256 尚未验证。脚本仅对当前下载进程关闭代理、保留部分文件、设置有限重试，不改变系统配置。见上述报告。

基础二维素材自动组装（2026-10-29，进行中）：新增纯内存三层 RGBA 清单与配置组装，校验尺寸、边界和预算，实际送现有渲染器准入并验证无授权拒绝；渲染定向 11 项通过。照片解码、人脸与嘴部定位、张嘴生成、用户调整、桌面接入及公共渲染未实现，不能称一键照片生成已完成。见 reports/2026-10-29-photo-avatar-package-builder.md；活动 OpenSpec 保持未归档。

照片源私有管理增量（2026-10-29，进行中）：新增 JPEG 有界结构探测、原生选取与私有预览、工作区草稿、照片备份及隔离恢复；用户提供的照片经隔离引擎 IPC、备份与重启验证。照片仍为静态源，不是可驱动形象或公共许可；原生界面整链、照片共享引用的安全清理、持久权利与撤权停播、动态口型及 OBS 仍待闭环，运行版尚未更新。详见 reports/2026-10-29-avatar-photo-private-management.md；OpenSpec v49-photo-source 保持活动，164 ACC 不变。

直播首页简化（2026-10-28，进行中）：移除首页准备清单和备播列表，直接调用公共窗口，左侧移除画面与输出菜单；前端构建通过，运行版与原生验收待完成。平台公屏、语音识别、主题驱动及真正一键开播仍未实现，见docs/reports/2026-10-28-streamlined-live-home.md。

合法二维形象管理（2026-10-28，待运行版收尾）：原生有界导入、现有渲染器Schema/hash/许可准入、不可变安装、原生中性帧预览及工作区选择/撤权已实现；形象元数据不含像素/路径，选择不授播放许可。原生2/准备文档3/UI相邻11、Schema无漂移、前端及Windows壳构建和隔离认证启动通过。当前运行窗口尚未关闭，独立运行版替换、原生界面核对及OpenSpec归档待维护窗口；164ACC不变。见docs/reports/2026-10-28-v48-avatar-management.md。

直播准备聚合（2026-10-28）：首页按当前发布快照、共享LLM/TTS凭据、内置形象和原生公共输出状态展示准备清单，未就绪项直达对应页面；OBS/平台保持人工确认，清单不授予播放或开播权限。前端构建及相关12项测试、Windows壳构建、认证启动和原生界面核对通过，六程序独立运行版已更新；未调用模型或设备，164ACC不变。下一步实现合法二维形象管理。见docs/reports/2026-10-28-live-readiness-aggregation.md。


工作台导航设计增量（2026-10-27）：按开始、准备、直播、结束分组，首页加入实际形象、OBS及公共输出路径；前端构建和相邻19项测试通过。自定义形象、平台选择和一键开播未实现，下一步先做可验证的直播准备聚合，详见docs/reports/2026-10-27-workbench-navigation-design.md。164ACC不变。

V48-09真实资料工程增量（2026-10-27，ADR0187）：有限软件功能守门、共享契约身份、完整播放期限复检及固定30秒插问响应窗已交付；网络15秒不变。保留两次失败后，本地Qwen两场→问题复盘→独立草稿→重新发布→第二场新FAQ实际提交通过。本轮10次本地调用、费用unknown、无自动重试；领域62/存储175/引擎2/UI19/原生拒绝1、270生成/115互通及相关构建通过，六程序已维护更新。仅真实资料工程验证，真人实际使用/听感、30分钟体验、3–5用户及平台长稳仍未闭环，164ACC不变。见docs/reports/2026-10-27-v48-09-software-two-show-trial.md。

V48-08问题池复盘增量（2026-10-27，ADR0186）：入池明确绑定场次/实际epoch，独立64条原始提问/处理与公共提交元数据记录，结束后人工整理为最多3项来源ref重点并沿FAQ三方对照生成下场草稿；不复制或恢复过期候选答案。存储174/宿主8/UI11/Windows真实IPC1、270消息生成及113互通、相关clippy/构建和实际桌面关联重点→保存预览→创建草稿通过。本轮无模型调用，独立运行版维护更新；自动重点辅助、完整历史管理、真实第二场及长稳/渠道仍待验，164ACC不变。见docs/reports/2026-10-27-v48-08-question-review.md。

状态评审（2026-10-27）：V48-08人工首切片已交付，问题池结果→复盘重点已工程交付，下一步09真实两场复用；600秒待机/真人音轨证据不代替连续讲品长稳，2h/8h/24h与渠道认证仍待。完整现状、剩余15卡范围和退出证据见reports/2026-10-27-project-status-and-next-steps.md。

双图开发约定（2026-10-27）：Graphify 0.9.96（scripts/graphify.ps1）按需查整体结构/Cargo/SQL和8份当前文档的显式引用，CodeGraph日常查符号/调用/影响；不每次双全量、不另开Graphify常驻监听。新环境和独立图均在E盘，旧WSL与graphify-out保留。文档变化refresh-docs，代码变化refresh；docs来源哈希失配拒绝。图结论回到源码/契约和定向测试，未做LLM语义提取，不据此升级ACC。见docs/code-intelligence.md。

开发工具（2026-10-27）：已安装CodeGraph v1.6.2，E盘本地索引、CLI/项目MCP及真实查询/增删同步通过。用于辅助定向影响分析，不改变产品任务及164ACC状态；见reports/2026-10-27-codegraph-local-tooling.md。

交付收尾（2026-10-27）：V48-08人工首切片已归档2026-10-27-v48-08-manual-review-draft；六程序独立运行版已更新并打开，认证冒烟和实际入口/连接核对通过。自动复盘与第二场真实复用未验，164ACC不变。

V48-08人工首切片（2026-10-27，ADR0185）：已结束场次→最多3项人工重点→FAQ三方对照→确认创建独立下场产品/节目草稿已实现并实测；CAS/事实复检、幂等、来源撤销/删除与事务回滚已覆盖。领域3/存储166/UI相邻18/Windows真实IPC1、267生成无漂移/111互通、30包依赖及10项规则测试通过，实际桌面应用并打开草稿通过。无模型调用；自动重点汇总、第二场真实使用及2h/8h/24h长稳仍未闭环，164ACC不变。见docs/reports/2026-10-27-v48-08-manual-review-draft.md。

OpenSpec收尾（2026-10-27）：v48-07-human-microphone已归档为2026-10-27-v48-07-human-microphone，主规格3项；本机600秒媒体稳态通过，全天连续讲品及平台侧仍待验。

V48-07真人音画收尾（2026-10-27，ADR0184）：真实本地Qwen3任务完成，接管后新批准/剩余额度自动衔接实录已核对；另以零模型运行600.10秒/5979循环，丢弃0、最大间隔102ms，OBS三轨690.1秒运行段声音/静音及视频连续性通过。录像封装尾部134ms间隔单独保留，不称整文件零间隙。修复设备打开等待饿死待机健康租约，宿主8/原生接管1/故障3、相关clippy及GUI启动通过，六程序已更新。睡眠/断连/失败证据保留，164ACC不变；全天连续讲品/平台观众侧仍待验。见[报告](reports/2026-10-27-v48-07-live-av-soak.md)。

V48-07真人麦克风补验及更新（2026-10-27，ADR0183）：重新连接OpenComm2后，Windows接管→数字人关闭→真人耳机音轨→软件停止→新epoch原稿恢复原生整链1项通过；失联/P0/私有IPC故障3项通过。六程序独立运行版已更新并认证启动，实际UI设备枚举OFF/0采集已核对；仅新建明确标注的演练队列，资料/模型/Key保留。本轮无模型调用、不录音。真实语音恢复后自动衔接、连续OBS与长稳仍待完成，164ACC不变，OpenSpec保持活动。见[报告](reports/2026-10-26-v48-07-human-microphone.md)。

V48-07真人独立麦克风（2026-10-26，ADR0183，进行中）：独立原声进程/显式设备/短租约/P0、持久接管与部分句恢复、界面及重新授权已接通。OpenComm2人工听感确认、30秒及两轮开关通过；存储158/核心58/音频5/UI15、256消息无漂移/104互通及相关clippy通过。原生接管联测随后耳机消失，严格拒绝外放替代；整链恢复、运行组合更新、连续OBS与长稳仍待完成，164ACC不变。见[报告](reports/2026-10-26-v48-07-human-microphone.md)。

V48-07插问归位（2026-10-26，ADR0182）：问题池FAQ原文经明确批准，在当前句结束后回答，再回原未播游标，回答不计入原稿进度。存储152/核心56/宿主6/UI12、252消息无漂移/101互通与Windows归位通过；最短期限10项/宿主6项、取消竞态和播放中查询路径通过；独立运行组合已更新打开，GUI/认证启动通过。真实本地Qwen首个请求TTS_FAILED、无音频/无重试，实际语音整链仍Blocked，不能用静音夹具覆盖。下一主线真人独立麦克风，再连续OBS和长稳；164ACC不变。见[报告](reports/2026-10-26-v48-07-question-return.md)。


V48-07实际预取与自动衔接（2026-10-26，ADR0181）：原生两槽实际TTS、逐句确认/执行、暂停边界和停止已接通。核心55/存储148/UI18、99互通/251消息无漂移通过；Windows五种公共场景（含播放中预取）及本地Qwen两次真实合成通过。相关clippy及GUI/认证启动通过，独立运行组合已更新并打开。构建缓存已迁往E盘并核验35,629文件，重编译曾受系统内存限制。插问归位/真人麦克风/连续OBS长稳未完成，164ACC不变。见[报告](reports/2026-10-26-v48-07-live-auto-output.md)。


V48-07句级身份与批量文本批准（2026-10-26，ADR0180）：新队列当前/下一句预演、TTS父来源、root逐句检查点已贯通；整场文本范围批准/撤销、5分钟期限与CAS/ID防复用已实现。核心54/存储141/UI21、Windows IPC及公共输出各1、87互通/245消息无漂移通过。本地Qwen首次超时保留，后续隔离业务两句真实合成通过。批量文本批准不授媒体或费用；自动预取/衔接、插问归位及真人麦克风未接线，164ACC不变。见[报告](reports/2026-10-26-v48-07-sentence-identity-approval.md)。

V48-07分句/预取基础增量（2026-10-26，ADR0179）：发布原文无损分句计划（120字/句、最多128句、32KiB）及自动读取展示已实现；两槽预取核心覆盖乱序、超时、暂停及取消后未知在途禁止重播。核心53/存储136/UI9及242消息无漂移通过。实际TTS分句、生产预取和自动衔接尚未接线，继续按该顺序推进，再接插问归位与真人独立音轨；164ACC不变。见[报告](reports/2026-10-26-v48-07-sentence-prefetch.md)。

V48-07讲品队列首个增量（2026-10-26，ADR0178）：持久LiveContext、32单元队列、可信公共提交检查点、暂停/继续与新epoch恢复已实现；首页及发布页逐段准备/批准。存储133、UI13/Schema8、Windows IPC及公共输出各1、82互通/240消息无漂移通过。尚无自动连续播出、插问归位及真人麦克风接管，164ACC不变。见[报告](reports/2026-10-26-v48-07-live-checkpoint.md)。

V48-06模型上下文增量（2026-10-26，ADR0177）：业务LLM/TTS与问题池共用发布源身份，模型网络子Operation继承父取消/剩余期限；旧/篡改/资料变化来源拒绝采用或音频授权，已派发费用保留known/unknown。存储127/运行时47/传输20、模型监督1及Windows原生6种用例与相关clippy通过，UI14/Schema7、78互通/236消息无漂移及Windows启动smoke通过，独立开发版已更新。完整LiveContext/工具配额和连续讲品仍待后续，164ACC不变。见[报告](reports/2026-10-26-v48-06-model-task-context.md)。

V48-06任务上下文/取消树/问题池增量（2026-10-26，ADR0176）：共用源上下文、祖先取消和最短期限、持久父子任务、120秒/32条有界去重及入池/处理/查看/取消界面已实现；存储123/运行时46、UI10/Schema6、Windows真实IPC1、77互通和236消息无漂移及相关clippy通过。独立开发版引擎/桌面壳已更新，Windows启动smoke通过；额外浏览器点击验证未取得证据。完整LiveContext、LLM/TTS任务树及连续讲品仍待后续装配，164ACC不变。见[报告](reports/2026-10-26-v48-06-context-question-pool.md)。

V48-06中文引用问答首个增量（2026-10-25，ADR0175）：精确优先及有界中文词法FAQ检索、原问题/引用/条件展示、私有草稿采用与迟到取消提示已实现；核心4（含20例）/存储6（双路16种失效）/UI6/Schema5/Windows原生1及71条互通、生成无漂移/相关clippy通过，独立运行版更新。不是完整语义RAG或Harness；LiveContext/任务取消树/问题池尚待后续切片，V48-06整体InProgress，164ACC不变。见[交付报告](reports/2026-10-25-v48-06-grounded-chinese-faq.md)。

V48-05单句公共音画与OBS实录闭环（2026-10-25，ADR0174）：本地Qwen演练规格原文经发布/批准，36480样本完整提交、字幕/嘴型及结束清除实测；OBS60.1秒仅公共窗口/应用音轨，实际PTS分析约77ms非静音起点差。修复验收心跳/调度、独占来源复核及续租安全错误；存储116/宿主5/验收2/最终原生故障2及相关clippy/构建启动通过。选定组合单句工程证据补齐，主观听感/硬件完成/长稳/平台与整卡认证仍待验，164ACC不变。下一主线V48-06知识问答，再07连续讲品与接管。见[实录报告](reports/2026-10-25-v48-05-local-public-av.md)。

当前进展与执行顺序（2026-10-25）：用户确认本地TTS“声音已正常合成”，记合成人工确认，不推定扬声器/OBS验收。V48-01–04工程交付，05公共输出有单句/字幕/租约实测但真实业务音画/OBS仍待闭环；下一步05实录→06统一知识问答→07连续讲品/插问归位/真人独立音轨→08/09复盘与第二场。10–15保留完整后续范围，11装配/资源约束贯穿。164ACC仍pending。详见[当前进展与后续计划](reports/2026-10-25-v48-progress-and-next-plan.md)。

本地Qwen语音集成（2026-10-25，ADR0173）：显式qwen_local协议、受限回环HTTP免Key/强制直连、language字段及9音色/11语言预置已交付。策略3/传输8/存储116/UI13、原生远程回归2、70条Rust/TS互通、229消息生成无漂移及相关clippy/构建启动通过。已通过认证Owner向用户共享模型目录添加本地Qwen3-TTS，原模型保留；保存配置实际合成5251ms、59520样本/24kHz/2.48秒，试听缓存授权成功，无自动播放、无付费API。全部音色仅验证可选择和保存，未逐一合成；设备听感/公共输出/OBS业务音画未验收，V48-05仍InProgress、164ACC仍pending。见[报告](reports/2026-10-25-v48-05-local-qwen-tts.md)。

用户本地Qwen TTS API实测（2026-10-25）：按指定请求本机8000接口一次，HTTP200/2655ms，24kHz单声道PCM16 WAV/1.6秒且非静音，格式检查通过。工作台本地HTTP、免Key、language尚未适配，不能称已集成；未调用付费API，不授设备/OBS或ACC通过。见[报告](reports/2026-10-25-qwen-tts-local-api-test.md)。

用户另授权单次TTS测试（2026-10-25）：提供凭据经独立Windows HTTP/1.1直连，60.066秒仍未取得响应头，无音频/无重发，费用unknown。Key未写入源码/参数/报告/输出；本次授权已完成，不追加调用。仍需供应商查询新Trace ID，不授TTS/音画通过。见[报告](reports/2026-10-25-tts-user-key-single-test.md)。

文本正文/TTS真实对照（2026-10-25，ADR0172）：明确正文展示、任务UUID追踪与受限debug路线已交付，本地传输6/UI4/原生1及相关clippy/构建启动通过。用户授权的2次真实合成：直连45.277秒/系统代理45.159秒均RESPONSE_TIMEOUT，费用unknown，无音频、无重试。授权已用完；已整理供应商查询编号，不将失败归因单独代理或授TTS/音画通过。见[报告](reports/2026-10-25-v48-05-model-response-and-tts-route-diagnosis.md)。

TTS代理只读复核（2026-10-25）：用户提及7892未监听，当前系统代理为7890；语音端点无Key空POST直连/7890分别约125/107ms返回401，无有效合成、无费用。不能据此归因实际认证后响应超时；未改系统代理，真实语音可用性仍待核验。见[超时报告补充](reports/2026-10-25-v48-05-tts-timeout-stages.md)。

TTS超时增量（2026-10-25，ADR0171）：模型设置测试45秒、业务预演15秒，连接/等待响应/音频下载安全错误码贯通。无Key同栈HEAD系统代理105ms/直连129ms可收响应，不授POST合成通过。传输6/存储1/UI10/Windows原生3（含16秒延迟成功）、相关clippy/构建启动通过；用户关闭后统一更新，未调用真实合成，未改变代理或Key，真实故障根因及音画仍待证据。见[报告](reports/2026-10-25-v48-05-tts-timeout-stages.md)。

一键模型测试（2026-10-25，ADR0170）：LLM/TTS设置测试已移除金额/费用勾选及后端预算准入，不创建新预留，直接反馈有限安全失败原因。存储114/传输15/界面18、Windows原生4（含12响应场景）、69互通/229消息生成/相关clippy/构建启动通过；用户关闭后独立运行版统一更新。未调用真实API，业务预算与旧费用记录保留，164ACC不变。见[报告](reports/2026-10-25-v48-05-one-click-model-tests.md)。

TTS测试等待修复（2026-10-25）：局部单飞、6秒分阶段等待、原task ID只读核对、迟到不重发及明确试听前置已实现。11项定向测试/类型检查/构建通过；用户关闭后桌面壳已更新，Windows认证IPC启动通过并重开，未调用付费API。真实合成失败根因与音画验收未解决，164ACC不变。见[报告](reports/2026-10-25-v48-05-tts-test-recovery.md)。

V48-05字幕/呈现状态增量（2026-10-25）：批准原文hash复核、系统中文字体有界排版、执行首样本激活及停止/到期/完成清除、实际窗口提交状态已交付；媒体46/字体2/界面21、原生公共执行2及相邻回归2、69条互通/生成无漂移/相关clippy/28包依赖/桌面启动通过。隔离OBS待机试录及60秒双轨文件成功；唯一获授权的真实TTS返回SYNTHESIS_FAILED、费用unknown，未重试，不能称真实音画闭环。下一步先补脱敏TTS失败诊断，再按新授权/合法已有语音补OBS业务音画；V48-05仍InProgress，164ACC保持pending。见[报告](reports/2026-10-25-v48-05-public-captions.md)。

V48-05单句执行交付更新（2026-10-25）：引擎/公共窗口/桌面壳已构建并通过Windows认证启动。实际单句提交与五类停止故障2项、静音准备/设备取消回归各1项、窗口故障3项、媒体44/执行15及守门/来源回归通过；67条互通复验完成。原生独立续租、操作让行和限龄状态快照已装配。实际声画/OBS、字幕及连续直播仍未闭环，164ACC保持pending。见[报告](reports/2026-10-25-v48-05-public-playback.md)。


V48-05公共单句执行装配（2026-10-25）：显式播出/停止、root当前权威签发、私有准备key/UUID、原生续租、实际SDK执行围栏及提交游标嘴型已接通代码。执行15/绑定3/回调3/原生边界4/存储10/界面19项、67条互通和生成无漂移、相关clippy/桌面壳check通过。当前工作台仍运行，实际执行测试、构建替换与启动待关闭后进行；不得称生产播出已验收，OpenSpec未归档，164ACC仍pending。见[报告](reports/2026-10-25-v48-05-public-playback.md)。


V48-05执行守门核心（2026-10-25）：独立执行租约、当前许可剩余期限签发、本次准备UUID/输出/批准hash绑定、消费者250ms挑战/500ms租约与不可复活原子围栏已实现；共享SDK回调逐帧检查P0/期限并复用精确源样本提交游标。核心14/回调3及Windows静音设备回归2项通过，62条互通/相关构建与生成检查完成。生产签发/续租桥接、公共播放和动态画面尚未装配，164ACC不升级。见[报告](reports/2026-10-25-v48-05-execution-gate.md)。


V48-05常驻窗口静音准备（2026-10-25）：已批准本句→当前窗口只读工件交付→实际默认设备静音初始化及回执已接通；支持五秒回收、主动清理、P0停止和Windows生产者强杀后的OS临时文件回收。共享CPAL适配器、哈希批处理及不可变资源构造复用已实测。真实窗口/设备、私有试听回归、61条互通/生成/相关clippy及构建启动通过。尚无公共播放入口，动态音画与OBS未完成，164ACC不升级。见[报告](reports/2026-10-25-v48-05-window-preload.md)。


V48-05单句内容批准（2026-10-24）：15秒单次草稿、原生当前观察/来源复检、显式使用权确认、原子批准审计与撤销已接通；内容批准不再要求设备Ready，但播放准入仍拒绝未就绪。核心10/存储9/原生边界2/草稿1/界面17及Windows整链3项通过；57条互通与相关clippy/构建启动完成。大型回执改为生成堆边界，修复原生调试栈溢出。公共业务音画/OBS仍未完成，164ACC保持pending。见[报告](reports/2026-10-24-v48-05-public-approval-ui.md)。


V48-05只读PCM跨进程准备（2026-10-24）：独立原始媒体管道、固定输出程序校验模式、OS拒写检查、无root凭据环境和绑定描述的首尾帧回执已实现/定向实测；原生整链、相关界面、53条互通与生成无漂移通过。一次性准备不等于现有公共窗口消费；公共批准/实际业务音画/OBS仍未完成，164ACC保持pending。见[报告](reports/2026-10-24-v48-05-media-pipe.md)。


V48-05音画素材准备（2026-10-24）：匿名PCM数据工件、有界后台准备、源样本RMS嘴型与首帧读回核验、准备描述hash准入绑定及第六检查轴已实现/定向实测；独立运行版构建及原生启动通过。跨进程数据交付、公共批准/业务播放和OBS仍未完成，164ACC保持pending。见[报告](reports/2026-10-24-v48-05-prepared-media.md)。


V48-05实际实例绑定（2026-10-24）：原生窗口UUID、root单次250ms挑战、网页观察剥离与守门v2真实目标已接通。挑战3项、守门5项、存储7项、宿主边界1项、窗口3项、原生整链2项、前端14项、50条互通、生成无漂移/相关clippy/依赖及构建启动通过，独立运行版已更新重开。仍不授业务批准，公共PCM/帧及OBS未完成，164ACC仍pending。见[报告](reports/2026-10-24-v48-05-output-instance-binding.md)。


V48-05受限守门（2026-10-24）：规格原文政策、当前来源/实际资源绑定和通过/阻止/过期界面已接通。政策5项、准入8项、存储7项、原生IPC2项、前端10项、47条互通、生成无漂移与相关clippy/构建启动通过，独立运行版已更新重开。只是准备复核，公共批准/实际业务音画与OBS尚未完成，164ACC仍pending。见[报告](reports/2026-10-24-v48-05-public-guard.md)。


V48-05内置2D增量（2026-10-24）：原创有界像素资源、独立许可hash、root观察及公共静态待机形象已接通。像素2项、租约4项、Windows窗口故障3项、原生候选整链1项、前端11项、45条互通、生成无漂移/27包依赖/相关clippy与构建启动通过，独立运行版已更新重开。公共guard、业务音轨/口型和完整输出仍未完成，164ACC仍pending。见[报告](reports/2026-10-24-v48-05-builtin-public-avatar.md)。


V48-05公共候选检查（2026-10-24）：已接通本句/语音任务来源复检、实际PCM观察、认证只读IPC和逐轴界面。存储7项、缓存6项、界面7项、44条双向互通、相关clippy/生成无漂移/前端构建和原生本地服务整链1项通过；引擎及桌面构建启动通过，独立运行版已更新重开。公共形象/守门/音画未完成，164ACC仍pending。见[报告](reports/2026-10-24-v48-05-public-candidate-check.md)。


V48-05批准账本增量（2026-10-24）：公共批准持久化、角色/会话/快照来源复检、撤销失败拒绝与重启撤权、工作区回收及永久清理已实现；账本8项、相关工作区21项（有交集）、准入8项和相关clippy通过。生产root观察及公共播放UI/IPC/音画仍未装配，V48-05仍InProgress，164ACC全部pending，本轮未替换运行版。见[报告](reports/2026-10-24-v48-05-public-approval-ledger.md)。


V48-05增量（2026-10-24）：公共音画bundle准入内核与未知单价TTS私有合成修复已交付；原生8+6+2项、前端9项、生成无漂移、相关clippy及构建启动通过，独立运行版已更新并重新打开。生产权威适配器、公共音画消费和OBS尚未接通，V48-05仍InProgress，164ACC保持pending。见[报告](reports/2026-10-24-v48-05-public-media-admission.md)。


V48-05进行中（2026-10-24）：公共待机keeper与工作台入口已工程交付，4项租约、3项Windows真实窗口/进程故障、1项私有停止回归及13项前端/相邻契约通过，生成无漂移/27包依赖/相关clippy/构建启动通过；独立运行版已更新。实际GUI点击因用户输入/最小化中断，待人工确认；公共音轨、数字人渲染、业务授权与OBS实录仍未完成。164ACC保持pending。见[报告](reports/2026-10-24-v48-05-public-standby.md)。


V48-04工程交付（2026-10-24）：默认备播首页、独立场次复用、持久手动检查点、两段提词、明确结束及人工标记已接通。41项存储、18项前端相关、3种React展示及1项Windows原生零Key纵向路径通过，相关clippy/生成无漂移/构建启动通过；独立运行版已更新。人工使用自己资料仍待验收，164ACC全部pending；下一主线V48-05公共音画。见[报告](reports/2026-10-24-v48-04-manual-preparation.md)。


执行状态审计（2026-10-24）：V48-01–03工程交付完成，用户实际操作证据待补；04是下一完整主线，随后05公共音画、06统一知识/问答、07连续讲品与接管，再08/09两场复用。当前仍164ACC全部pending，历史审计缺口与已修复生成依赖分开记录。详见[最新执行清单](reports/2026-10-24-v48-execution-status.md)。


设置返回入口简化（2026-10-24）：已移除设置标题栏内重复返回按钮，仅保留最右上角入口，前端类型/构建通过。桌面更新状态见[报告](reports/2026-10-24-single-settings-return.md)。


设置切换文案更新（2026-10-24）：控制台右上角显示设置，设置页显示返回控制台，图标和可访问名称同步。前端/Windows构建及原生启动验证通过，运行版已更新。见[报告](reports/2026-10-24-settings-toggle-label.md)。


TTS运行版交付（2026-10-24）：用户退出后，桌面壳更新和原生认证启动验证通过，已重新打开；新增和编辑表单不再显示估算单价区段，数据库、Key及已有价格保留。见[报告](reports/2026-10-24-remove-tts-price-section.md)。


TTS设置简化（2026-10-24）：新增及编辑表单已移除估算单价区段，已有价格、未知费用及预算语义保留。前端类型/构建通过；桌面运行版更新状态见[报告](reports/2026-10-24-remove-tts-price-section.md)。164ACC仍pending。


新增模型简化（2026-10-24）：去掉新增文本模型输入/输出token单价和价格确认框；未知价格明确记录，调用按单次确认额度全额预留，已发送不假结算为免费，现有价格保留。13项存储、5项前端、React渲染、生成无漂移、相关clippy及原生构建启动通过，独立运行版已更新；164ACC仍pending。见[报告](reports/2026-10-24-optional-llm-pricing.md)。


默认模型加载更新（2026-10-24）：已移除手工导入入口，程序自动备份并整理所有工作区模型，同名独立保留，中断沿原journal继续；20项前端、6项Windows真实存储及4种页面状态验证通过，前端构建通过。用户数据尚未实际整理，Windows壳更新状态见[报告](reports/2026-10-24-automatic-model-catalog.md)。164ACC仍pending。


模型设置体验更新（2026-10-24）：移除共享启用区段，明确平台模型与工作区预算；计数改为已配置N个，加载失败不冒充空目录；已有配置只读提示并转维护页显式导入，新空目录自动初始化共享目录。18项定向测试、4种React展示、前端/Windows壳构建与原生启动通过。实际用户导入未执行，164ACC仍pending。见[报告](reports/2026-10-24-platform-model-settings.md)。


旧UI清理更新（2026-10-24）：在用前端已独立归属 apps/workbench-desktop/ui，统一 index.html；旧 apps/desktop 及专用脚本退役，删除前已核验本地恢复快照。前端50项、布局2项、脚本台账34项及Windows构建/启动验证通过；历史工程审计与生成工具链缺口见[报告](reports/2026-10-24-retire-legacy-ui.md)。用户数据与旧安装未修改，164ACC仍pending，下一主线仍V48-04。


V48-03交付更新（2026-10-24）：用户关闭后新版引擎/桌面壳构建成功，真实host集成9项、GUI/权限/启动smoke通过，已重新打开。永久清理及持久选择工程交付完成；没有自动清理用户数据，人工界面确认与实际删除由用户操作，164ACC不升级。下一主线V48-04备播首页与手动纵向路径。见[报告](reports/2026-10-24-v48-03-workspace-purge.md)。

V48-03实现更新（2026-10-24）：回收站影响预览/确认/原子业务清理、财务保留、永久墓碑、有界owned文件续办和最后工作区持久选择已接通；存储94项、前端26项及构建/生成无漂移/相关clippy通过；重启后的待清理清单可复核并续办。实际用户清理未发生，真实IPC和壳更新待关闭后执行，整体InProgress。见[报告](reports/2026-10-24-v48-03-workspace-purge.md)。

V48-02交付更新（2026-10-24）：用户关闭后已构建新版engine/壳，真实宿主8项（含共享迁移IPC及重启）和GUI/权限/启动smoke通过；代码工程交付完成，实际用户共享迁移仍由界面核对确认，164ACC不升级。见[交付报告](reports/2026-10-24-v48-02-shared-catalog.md)。

V48-02共享链路（2026-10-24）：共享目录/迁移journal/备份绑定/重加密/全局CRUD与双worker调用/界面确认恢复已接通；存储87项、真实临时Keyring重加密1项、前端迁移5项+相邻16项、构建/生成无漂移及相关clippy通过。用户工作台仍运行，真实IPC新测试与程序替换待关闭后执行，实际用户迁移尚未发生，整体仍InProgress。见[报告](reports/2026-10-24-v48-02-shared-catalog.md)。

V48-02执行更新（2026-10-24）：凭据重加密/目标回读原语已实现，Windows runtime-core 28项及相关clippy通过；尚未接入迁移事务，不访问真实Key。完整共享迁移仍未完成。见[报告](reports/2026-10-24-v48-02-credential-rewrap.md)。

V48-02备份前置（2026-10-24）：已实现内部一致快照/完成清单/verified标记和固定新目录隔离恢复，绑定预览hash并复检排空/权限，保留模型配置及撤权。Windows存储81项、相关clippy、生成无漂移及前端构建通过。未开放用户迁移或生产回滚，不导出Keyring，实际重加密/迁移journal/共享调用仍未完成，运行版未更新。见[备份报告](reports/2026-10-24-v48-02-migration-backup.md)。

V48-02进行中（2026-10-24）：已实现可信owner只读迁移预览，包含回收区模型、版本/hash和冲突，executable=false，不解密或写库；存储78项、相关clippy、生成无漂移与前端构建通过。真实备份/journal/重加密迁移和共享调用仍未实现，运行版未更新，164ACC仍pending。见[前置报告](reports/2026-10-24-v48-02-shared-model-preview.md)。

## 当前执行基线：V4.8（2026-10-24）

V48-01工程范围已实现/定向验证：实际注册表164ACC/62INV/15任务，全部pending；原90项和前置证据保留哈希快照。Schema/检查器/来源/AGENTS/OpenSpec/ADR已同步，注册表及消费者16项、Windows xtask62项、26包依赖检查、生成无漂移和前端构建通过。未更新程序或业务数据。见[报告](reports/2026-10-24-v48-01-baseline-cutover.md)、[映射](acceptance/v48-target-matrix.md)、[边界裁决](architecture/v48-boundaries-and-command-inventory.md)。下一卡V48-02共享模型，随后V48-03清理；其他卡状态仍按计划，未实现不算Blocked。

## V4.8后续规划（2026-10-23）

已建立[V4.8差距与15张依赖任务计划](v48-development-plan.md)、[审视报告](reports/2026-10-23-v48-design-review.md)与[ADR0151采纳提案](adr/0151-v48-adoption-plan.md)。文档164项ACC/62INV，当前注册表90项均pending，旧90个ID全部保留，另74项待映射。先V48-01实际切换基线，再02/03共享模型与数据管理、05–07公共音画/接管/插问恢复、08/09复盘到下场。完整商务/表演/平台/扩展能力保留独立任务。本轮仅规划，未更新程序或数据库。

以下V4.3记录按历史阶段保留，前后描述不作为同一时点状态；当前配置管理以最近预算交付记录为准，尚未完成项以V4.8计划状态表为准。

## 当前重构方向（2026-10-23，V4.3）

工作区预算设置已更新独立运行版：用户关闭后完成引擎/壳构建，Windows真实宿主7项和原生启动通过，相关clippy通过，已重新打开。新建默认无限制，编辑可修改名称与预算；既有模型/Key/预算未重写。共享模型迁移及回收站永久清理仍待实施，ACC不升级。见[预算交付报告](reports/2026-10-23-v43-workspace-budget-settings.md)。

工作区预算设置子任务已接通源代码：原子创建/编辑名称与显式预算模式、新建默认无限制、既有零预算保持禁止，LLM/TTS/BudgetPort统一准入；预算编辑移到工作区，列表新建/编辑弹窗可配置。存储76项、前端16项及专用构建/生成无漂移通过；等待关闭确认后做Windows宿主与更新，不计安装交付。共享模型/回收站永久清理仍待实现。见[预算报告](reports/2026-10-23-v43-workspace-budget-settings.md)。

工作区新建入口已改源代码：刷新右侧“新建”打开顶层弹窗，移除管理页下方新建区，保留首次欢迎入口及创建恢复。默认无限制/预算编辑尚未接入，弹窗明确现有预算行为，未更新二进制或提升验收状态。

预算接线增量：统一准入已接入LLM测试/生成与TTS测试/业务语音计划/启动四处路径，避免未知/预留费用重复计入，存储74项回归通过。旧预算语义保持，显式无限制持久化、共享模型迁移、工作区新建编辑及回收站彻底清理仍待实现，未更新运行版，ACC不升级。

共享模型/预算重构已进入代码阶段：新增显式预算模式和共享迁移映射契约并生成三语言产物，runtime-core预算规则3项测试通过；尚未接入writer/调用链，现有预算行为不变。共享目录迁移、回收站永久清理与界面仍待实施，不计整体验收或安装交付。见[进展记录](reports/2026-10-23-v43-shared-models-workspace-budget-planning.md)。

新增待实施重构：本机共享LLM/TTS模型目录、工作区创建/编辑预算默认显式无限制、回收站确认彻底删除、刷新右侧新建弹窗。已建立OpenSpec设计，尚未实现或更新程序；模型密文绑定workspace需安全迁移，既有0预算不得自动放开。见[准备记录](reports/2026-10-23-v43-shared-models-workspace-budget-planning.md)。

工作区删除确认修复：当前区禁删并在操作入口复检；页尾确认改为立即显示的顶层居中dialog，检查/错误可见，取消忽略迟到响应，提交防重复。前端15项和专用构建通过，无引擎/契约/数据库变更，ACC不升级。见[报告](reports/2026-10-23-v43-workspace-delete-dialog.md)。

工作区删除/回收闭环已实现：空区经后端关联/CAS/权限复检后可永久删除，有业务历史或自定义预算则移入回收站并可恢复；恢复不复活旧任务、会话和审批。管理页提供明确确认和回收站，保留数据/Key/审计及未知费用，未自动删除用户内容。存储74项、Windows宿主6项、引擎5项与前端16项、生成无漂移及相关clippy通过；90项ACC不升级。见[删除回收报告](reports/2026-10-23-v43-workspace-removal.md)。

工作区管理补齐列表、真实创建/修改时间、当前状态、刷新/进入与管理员CAS重命名，设置页去掉重复选择框；创建恢复保留。专用构建、前端9项、存储68项和相关clippy及契约无漂移通过。删除/归档尚未实现，90项ACC不升级。见[工作区管理报告](reports/2026-10-23-v43-workspace-management.md)。

工作区创建故障已修复：补齐本机音频停止/nonce的AppManifest及窗口权限；连接前实际探测，创建后切换失败保留ID并支持恢复，未知写入先读取核对以避免重复创建。前端16项、Windows宿主4项、专用构建及真实桌面烟测通过；保留数据与Key，不调用付费API，90项ACC不升级。见[修复报告](reports/2026-10-23-v43-workspace-create-fix.md)。

用户要求不保留旧代码/ABI/协议/表单兼容约束。已审视V4.3并建立[ADR0147](adr/0147-v43-product-reconstruction-baseline.md)、[目标架构](architecture/v43-product-reconstruction.md)、[新任务计划](v43-reconstruction-plan.md)和[90项ACC目标映射](acceptance/v43-target-matrix.md)。主线为备播—预演—真人协作—复盘—下场复用，默认Assisted与私有候选；媒体/平台并行验证。工程标识仍nai-*，数据/Key/许可保护，当前安装不因规划而替换。

V43-RF01已完成源契约/生成、90 ACC注册表切换、依赖检查及独立新引擎/桌面壳装配，定向Windows/WSL与生产界面实测通过。所有ACC保持pending，仅记RF01不完整前置证据；当前安装仍为旧线，未更新。见[RF01报告](reports/2026-10-22-v43-rf01-contracts-and-bootstrap.md)、[ADR0148](adr/0148-v43-rf01-bootstrap-and-acceptance-cutover.md)与[kernel迁出清单](architecture/v43-kernel-migration-map.md)。

V43-RF02已完成独立writer/对象版本、角色ACL/CAS、审计/outbox/预算端口、撤销意图与私有DeliveryGate；真实进程保存/权限/交付/强杀恢复、Windows原生定向测试通过。文本卡只记Submitted，未声称UI完成。见[RF02报告](reports/2026-10-22-v43-rf02-foundation.md)、[基础接口](workbench-foundation.md)与[ADR0149](adr/0149-v43-foundation-owner-and-delivery-gate.md)。90项ACC仍pending，仅添加局部前置证据。

V43-RF03进行中：类型化产品/来源事实、FAQ/话术/禁说项、主持偏好、系列与场次草稿契约及真实writer保存/读取已实现和定向实测。见[草稿报告](reports/2026-10-22-v43-rf03-preparation-drafts.md)。草稿不获得发布或交付许可。发布子任务也已实现：私有ContentOnly不可变引用快照、字段影响/水位竞态复核、错误产品版本持久撤销及失败/重启复检；见[发布报告](reports/2026-10-22-v43-rf03-publication.md)与[ADR0150](adr/0150-v43-private-publication-and-version-revocation.md)。新备播UI、ACL列表、独立常驻owner、私有预演/呈现回执/停止与重启读取已实现并经生产页面及Windows原生验证，见[工作台报告](reports/2026-10-22-v43-rf03-preparation-workbench.md)。M1首场手工备播工程链路已贯通；RF03完整活动会话/媒体影响处置仍待RF05/06，整卡与90项ACC不升级。RF04规则/精确FAQ子任务已实现，RF05私有语音子任务已推进，RF06–12未开始；新壳尚不能直播。工程检查为cargo xtask check --profile workbench（基础、草稿及发布范围）；未更新安装版。

V43-RF04进行中：已完成规则/精确FAQ私有问答→来源/适用条件→采用/编辑为产品话术草稿、忽略/取消闭环，当前版本/权限/撤销/有效期与终态重检、CAS/审计原子性、限频和迟到结果丢弃已定向实测。默认下拉选择已发布FAQ，未命中/歧义不猜答，Provider调用及API费用为0；见[RF04 FAQ报告](reports/2026-10-22-v43-rf04-exact-faq.md)。模型/独立加密凭据、工作区预算、单次异步短备稿、取消/重启unknown费用与草稿采用已实现，并通过本机HTTP、Windows原生和生产界面定向测试；见[有预算备稿报告](reports/2026-10-22-v43-rf04-bounded-llm.md)。真实付费供应商已于2026-10-23执行单次验收但协议失败，未获得可用候选；中文语义RAG、统一任务harness/LiveContext、缓存/频控和独立账单核对仍待实施。RF04/M2与90项ACC不升级，未更新安装版。

RF04补充只读本机检查：生成前自动核验当前发布引用、模型版本、独立凭据可解密、输入与预算，显示预留估算和可用额度；不请求Provider、不写任务/预算/审计，实际生成仍重新复检。Windows真实凭据与进程、状态机、生产UI和17夹具互通已定向实测。见[本机检查报告](reports/2026-10-23-v43-rf04-llm-local-check.md)。用户已完成新线配置并使用Agnes / agnes-2.5-flash单次授权：真实请求返回可解析用量但任务ProtocolError，无可用候选；估算费用0.01元，未重试。见[单次真实验收](reports/2026-10-23-v43-rf04-agnes-once.md)。RF04/M2和90项ACC仍pending，安装版未更新。

RF04模型设置新增受预算“测试连接与响应”：已保存模型直接发固定非业务短句，明确单次费用确认、256输出token/15秒/不重试，显示有界正文与有限失败分类，支持取消并保留未知费用；测试产物不能采用。WSL/Windows状态、真实本机HTTP和生产界面已定向实测，19夹具互通通过；真实Agnes未追加调用，之前协议失败状态不升级。见[模型测试报告](reports/2026-10-23-v43-rf04-model-api-test.md)。

V4.3工作台易用性：主导航聚焦产品/场次/预演，右上角设置集中模型预算、主持系列、工作区管理与能力检查；去掉向导步骤，单工作区直接显示名称，首次默认名称一键创建。保留未保存/取消保护，实际页面与Windows壳烟测通过；没有付费调用、引擎变更或全仓测试，ACC不升级。见[布局报告](reports/2026-10-23-v43-workbench-settings-layout.md)。

模型目录双Tab已实现/定向实测：LLM与TTS独立列表均支持多模型增删改、凭据隔离、CAS/审计和历史费用保护；常用服务预填、编辑按需展开、预算折叠。Windows引擎/壳已构建并烟测；无付费调用；后续TTS合成/试听见下述RF05记录，RF04/M2与90项ACC不升级。见[模型目录报告](reports/2026-10-23-v43-model-catalog-tabs.md)。


RF05私有试听子任务已实现：TTS测试成功后可显式“试听（本机）／停止试听”，独立Windows播放器使用默认声卡；PCM经独立临时媒体文件，不经控制JSON/Base64。挑战锚定短租约、GUI心跳、优先停止及失联关闭已接线。Windows静音设备与真实引擎整链已定向验证；这不是硬件播放ACK、音画或OBS验收。后续补已发布业务话术的语音交付门控，再推进音画输出、真人音轨与OBS。RF05/M3与90项ACC不升级。见[试听报告](reports/2026-10-23-v43-native-audition.md)。


RF05本句业务语音已实现并定向实测：已发布单元的私有预演→只读计划/费用→绑定唯一task、文本、音色、source/session epoch、角色与TTL的明确批准→单次合成→显式本机播放。停止/事实撤销/模型变化使旧结果及音频失效，迟到响应不恢复，费用unknown保留。Windows本机HTTP与默认声卡静音停止/撤销测试通过；仍无公共2D/真人音轨/完整音画ACK或OBS验收。新工作台专用v43构建与定向检查完成，ACC保持pending。见[本句语音报告](reports/2026-10-23-v43-published-speech.md)。


RF05本机输出设备绑定已实现/定向实测：默认一键播放保留，另可“选择输出设备…”并明确点播；独立worker保留实际设备对象，本次output session/device ref不可跨次复用，播放显示实际设备名。选择阶段零音频提交，初始化后需新挑战租约；失效不自动换声卡。Windows静音选择/停止及业务撤销、42夹具互通与UI/壳烟测通过；设备拔插/系统默认切换、公共音轨与OBS仍待实机验收。见[设备绑定报告](reports/2026-10-23-v43-output-device-binding.md)。

以下是原V3.11演进安装的真实历史，供存量使用与重构复用核对，不作为V4.3当前任务优先级。旧R1计划保留追溯，后续新功能按V43-RF实施。

## 原实现最新交付记录（2026-10-22）

本轮 r1-model-list-delete：模型列表每行直接提供删除，保留至少一项，草稿删除显式保存后生效；16项定向测试及Chrome生产交互通过，无付费或全量测试。已在用户退出后更新安装桌面壳，8个用户文件和引擎/keeper哈希保留，安装版界面挂载通过；OpenSpec已归档。见 [报告](reports/2026-10-22-r1-model-list-delete.md)。

本轮 r1-model-management-settings：LLM/TTS自动加载、模型主备列表与聚焦编辑、Key绑定状态和音色下拉，移除重复读取/跨组覆盖入口；连接路径/身份默认折叠，空引擎库首次显式连接自动初始化，已有库不自动重建。定向前端41项、Windows壳lib28项/真实engine集成6项、Chrome生产交互及clippy通过；无付费或全仓测试，registry不升级。已在用户退出后仅更新安装桌面壳，8个用户文件及引擎/keeper哈希保留，安装版界面挂载通过；OpenSpec已归档，Git-index合并检查因四轮未跟踪归档为7/8，工作区实际230份delta/44主规格补充核对无缺失，未动暂存区。详见 [报告](reports/2026-10-22-r1-model-management-settings.md)。直播主线仍接独立呈现回执与正式检查点，随后连续讲品/插问归位、真人麦克风及OBS。

本轮 r1-device-clock-video-sync：修复画面跟随copied而提前，改为实际设备played位置选帧；尾帧成功提交、对应位置与独立帧数由宿主/人工确认复检。视频游标3项、引擎lib20项、Windows真实keeper1项与engine设备2项、契约44项及25夹具三语言互通、双平台相关clippy/fmt通过。已同步更新安装引擎与keeper，8个用户文件哈希保留，安装版挂载通过。窗口提交仍非完整AV完成；下一步补独立呈现/采集回执及正式检查点，不提前自动讲品/归位。无付费/全仓测试，registry不升级。见 [报告](reports/2026-10-22-r1-device-clock-video-sync.md) 与 [ADR0146](adr/0146-device-clock-video-submission.md)。

本轮 r1-durable-program-confirmation：人工听完确认增加精确播放报告摘要/设备进度与实时批准/事实复检，critical持久成功后前进；重启只读展示近期人工记录、不恢复节目。引擎状态机6项、存储1项、真实进程重启1项/既有节目3项、Windows真实设备确认1项、相关UI24项及契约39项/静态构建通过。当前是人工复核证据，完整机器音画完成/正式检查点、自动讲品插问归位仍待完成，随后是真人音轨与OBS。用户保存退出后已更新原安装三程序，8个用户文件哈希保留，安装版GUI挂载通过；无付费/全仓测试，registry不升级。见 [报告](reports/2026-10-22-r1-durable-program-confirmation.md) 与 [ADR0145](adr/0145-durable-human-program-confirmation.md)。

本轮 r1-settings-usability：连接页原生JSON浏览、运行配置中文名称、旧共享Key默认折叠说明、各LLM/TTS主备模型预设/自定义无损回显已实现。定向UI36项、平台23项、Windows选择器状态机1项、原生clippy/构建及Chrome生产交互通过；已仅更新原安装桌面壳，8个用户文件及引擎/keeper哈希保留，安装版挂载通过。系统选择器实际点击仍待人工。无付费/全仓测试，registry不升级。见 [报告](reports/2026-10-21-r1-settings-usability.md)。

安装补记：已将上述 WASAPI 常驻进度及商品/节目工作台更新至原安装目录，六个用户文件更新前后哈希保留，安装版实际界面挂载通过并打开供人工体验。组合检查缺口已修正并分段验证；完整音画仍需人工确认，未进行付费请求。见 [安装更新报告](reports/2026-10-21-r1-wasapi-installed-update.md)。

本轮 r1-wasapi-resident-progress：生产常驻输出已接真实IAudioClock，逐buffer有界尾部绑定候选/epoch/撤权/期限；宿主两出口核对实际帧数和描述符并保存报告，桌面显示实际音频到尾部、音画仍需人工确认。Windows Queue9项、宿主2项、真实keeper1项与真实engine设备1项、契约4项/UI7项通过，详见 [报告](reports/2026-10-21-r1-wasapi-resident-progress.md) 与 [ADR0144](adr/0144-wasapi-resident-progress.md)。此轮完成生产实际音频进度，完整音画ACK/检查点与自动讲品/插问归位仍未实现，下一步先补音画完成判据和检查点，再接真人音轨及OBS。未更新安装/用户库、未调用付费API或全仓测试，registry不升级。


本轮 r1-device-clock-admission：已验证真实 IAudioClock 位置来源，新增稳定频率/流身份/单调/已提交上界游标及 Windows 无声设备测试。纯逻辑3项与真实设备1项通过（49次观测、24170帧、停止后位置冻结），详见 [报告](reports/2026-10-21-r1-device-clock-admission.md)。wasapi仅Windows开发依赖，生产CPAL后端尚未替换，候选实际进度/完成ACK/自动推进仍未接线；下一轮替换常驻后端并绑定cue/epoch/撤权/期限后再接检查点。未安装替换、未改用户库、未调用付费API或全仓测试，registry不升级。


本轮 r1-callback-drain-evidence：已移除本机输出复制后固定等待220ms的成功判定，新增真实后续回调越过预计尾部的证据；撤权、epoch变化、过期、未知时序或cue错误不补证。私有状态绑定本次描述符摘要和完整帧数，宿主两个成功出口统一复检并保存playback.pb。Windows真实keeper常驻/取消/换代/帧损坏恢复及真实engine设备接线已通过，详见 [报告](reports/2026-10-21-r1-callback-drain-evidence.md) 与 [ADR0142](adr/0142-callback-tail-observation.md)。**这是回调尾部观测，不是设备实际完成ACK**，节目仍须人工听完确认。下一步需接独立可核验后端播放进度，再推进完成ACK、检查点、自动讲品/插问归位、真人麦克风和OBS。未安装替换、未付费/改用户库，registry不升级。

本轮 r1-engine-program-workbench：桌面已从本地进度改接引擎有限节目 API，商品界面提供固定四段编辑及显式旧提纲转换；启动/逐段生成/刷新/精确候选播放/引擎听完确认已接线。变更不确定时锁定业务操作并只读刷新，不重发；重连只读，插问前实时读取活跃节目并先取得静音结果。原五面勾选归位退出生产入口，不把暂停节目伪装为可恢复。相关UI53/53（含原生帧往返与实际组件）、registry57/57、typecheck/build及Chrome生产挂载/设置导航冒烟通过，未新增设备端到端验收。见 [报告](reports/2026-10-21-r1-engine-program-workbench.md)。下一主线是可核验播放完成生产者和节目检查点/五面重检，随后连续讲品与插问归位、真人麦克风和OBS；仍需真实场景验收。未更新安装、未付费或改用户库，registry不升级。

本轮 r1-engine-finite-program：引擎新增绑定快照/epoch 的有限人工辅助节目 API，真实 operator lane 接 PitchRunner 固定四段；每段一次生成尝试、总期限15分钟、同epoch禁止重开清空上限。复用原持久金额/单位预算、知识有效期、守门和审批链路；仅匹配候选有有效审批且本机设备已提交时可人工确认，仍不产生硬件ACK或已完成句证据。静音/接管/知识切换后旧节目不可继续，无自动归位。定向实测：WSL相关25项及预算用例单独1项、状态机3项、Windows新增引擎3项、控制API51项、契约39项、registry57项，生成无漂移与Linux/Windows静态检查、桌面typecheck/build通过。见 [报告](reports/2026-10-21-r1-engine-finite-program.md) 和 [ADR0141](adr/0141-engine-finite-assisted-program.md)。下一步直接接桌面固定四段编辑与引擎进度；节目进度内存化、可配置节目金额预算/成本预估、五面机器校验、硬件完成、真人麦克风与OBS仍未完成。未替换安装、未改用户库、未付费或全仓测试，registry不升级。

本轮 r1-product-fact-validity：每条商品事实可编辑生效/失效时间，原生数据库保存/读取、离线/热发布及ImportedDocument透传已接；复用存储原有时间过滤/审批复检。候选、LLM/TTS deadline不超过最早证据失效时间，到期取消，不自动计费重试；事实到期不作为Provider故障熔断。人工辅助节目载入/生成/归位对未知、未生效、过期事实拒绝，旧草稿须补充并发布时间；普通手工问答兼容旧草稿，不自动把缺失期限标Fresh。真实engine相关23项（含3条新增边界/在途取消）、知识发布13项、Windows壳26+真实发布集成1、UI32及配置契约38通过，详见 [报告](reports/2026-10-21-r1-product-fact-validity.md)。未更新安装版、未改用户库、未付费/全仓测试；完整五面机器生产者、结构化价格/活动值、PitchRunner生产有限节目/金额预算、可核验完成进度、真人麦克风和OBS仍未完成，registry不升级。

本轮 r1-output-prewarm：已接“准备直播输出（不调用API）”，独立中性画面契约、media.prepare鉴权、异步真实结果与有界回收；合法闭嘴素材直接预热常驻窗口/静音stream，不生成候选、不授予语音。Windows原生已验证预热零样本后连续播放仍只打开一条stream，真实engine预热无LLM/TTS请求、幂等与后续两句/静音复用同一进程，预热中撤权回收未确认子进程。详见 [报告](reports/2026-10-21-r1-output-prewarm.md) 与 [ADR0139](adr/0139-neutral-output-prewarm.md)。本轮只关闭节目启动的输出准备缺口；PitchRunner生产有限节目/结构化时效事实/金额预算及可核验完成进度仍待接，真实麦克风、OBS仍未开始。未更新安装版、未改用户库、未调用付费API，registry状态不变。

本轮 r1-assisted-show-workbench：直播台已接已发布商品提纲的单轮人工辅助队列（1–16段），显式逐段生成、既有审批/本机播放、匹配候选提交后操作员确认前进。插问先静音撤权、保留位置并解除旧候选关联；恢复重读发布修订/快照/实时会话并要求操作员逐项核对五面，重新生成当前位置。断开/发布清空本轮，迟到请求和其他候选不得推进。UI相关32项、typecheck与生产build通过，见 [报告](reports/2026-10-21-r1-assisted-show-workbench.md)。**这是人工辅助路径，不是PitchRunner生产循环或机器五面校验**；无硬件完成ACK、无整机UI/设备新验收。自动有限节目、输出预热、结构化时效事实和成本预算、真人麦克风、OBS仍未完成。未更新安装、未调用付费API、未改用户库、未全仓测试，registry状态不变。

本轮 r1-continuous-device-standby：常驻WASAPI stream、合法闭嘴待机与v2逐帧文件已接；同进程多句open计数1，帧篡改失败后待机且显式新句可恢复，父进程EOF保留中性画面不恢复语音。v2按帧SHA复检，单句20秒/512MiB、单帧16MiB，70MiB分帧/改写/截断与配额、640×360/4秒/约88MiB实际设备提交测试通过；回调跨包拼接避免人为静音洞，计数按句隔离。定向证据见 [报告](reports/2026-10-21-r1-continuous-device-standby.md)。整个直播场景未完成；下一主线有限节目/PitchRunner与插问归位（含输出预热UI），再真实麦克风、OBS实录。未更新安装版、未调用付费API、未全仓测试；长播/正式共享内存/待机微动作与强杀遗留文件清理仍未完成。


本轮 r1-resident-local-output 推进 P0-2：会话复用 keeper/PID/窗口，逐句独立批准和租约复检，单句20秒/帧64MiB上限；撤权确认静音待机保留窗口，失联有界回收，忙碌时人工接管可用。Windows本地夹具的双句/撤权/新epoch/EOF/失租已实测，最终验证见 [报告](reports/2026-10-21-r1-resident-local-output.md)。常驻模式30分钟上限、句间黑色待机、音频stream逐句创建，尚非完整常驻形象/长播。安装版未更新，未调用付费API；连续讲品与插问归位、真实麦克风、OBS实际录制均未完成，依此顺序继续。


本轮 r1-knowledge-hot-publish：运行中编辑/保存草稿、两阶段热发布已接通；先静音并持久化撤权，再准备新快照，宿主CAS保存并导出后激活，同一引擎进程加载新知识。旧生成/审批失效，不自动恢复播报；保存失败保持暂停，激活未确认则保守停止引擎但保留新事实。相关引擎20、控制API50、Windows宿主25+真实热发布故障集成1、UI17及契约37/生成无漂移已验证，最终细节见 [报告](reports/2026-10-21-r1-knowledge-hot-publish.md)。尚未更新安装版，无付费调用/全仓测试。下一主线仍为P0-2常驻音画与OBS录制，再接P0-3讲品/插问归位。

2026-10-21 实施进展 r1-product-scene-workbench：新增商品与知识页，数据库草稿、显式外发许可、可信引擎发布与重连切换已接；旧审批先撤权失效。Windows宿主25项lib+真实发布集成1项、引擎相关17项/存储13项、UI相关13项及生成无漂移通过。此轮只完成商品准备路径，P0-1导入/时效/多商品/形象绑定仍待补；P0-2常驻输出与P0-3讲品归位、真人音轨及OBS录制尚未完成。详见 [报告](reports/2026-10-21-r1-product-scene-workbench.md) 与 [操作说明](product-workbench.md)。未更新安装、未付费、registry状态不变。

2026-10-21 产品审视：当前仍是局部可操作的工程控制台，缺商品知识管理、常驻直播音画、连续讲品与插问归位的整机路径。后续主线调整为 **P0-1知识/场景工作台 → P0-2常驻音画与OBS录制 → P0-3基础讲品/插问恢复**，三者组成第一个商品可体验里程碑；同时提前核对平台输出、官方事件PoC与账号用途准入，三轨分别取证。基础讲品已是V3.11 §53的R1内容。真人音轨、复盘、手机最小形态与正式安装安全随后收口，P01/B02仍为R2。详见 [交付计划](r1-delivery-plan.md) 和 [审视报告](reports/2026-10-21-r1-live-product-gap-review.md)。本轮只完成审视与规划，后续任务待开发，registry状态未改。

以下为此前轮次记录，具体“下一步”以本节及当前交付计划为准。

2026-10-21安装补记：用户确认保存退出后，r1-generation-readiness-reasons修复包已更新到原安装目录；6个用户数据文件哈希保留，安装版GUI挂载验证通过并重新启动。知识权限不变，无真实付费调用。见reports/2026-10-20-r1-generation-readiness-reasons.md。

本轮 r1-generation-readiness-reasons：实机heelo无知识命中，CAPABILITY_NOT_READY被压平缺阶段；现保留错误码并区分无命中/检索未就绪/外发拒绝/路由/模型空正文，UI明确知识约束。135 UI及真实引擎定向4项通过，无付费或全量检查，不改local_only。知识管理UI导入/编辑/发布/明确外发授权尚未实现，为下一主线；普通闲聊未实现，不以云API配置替代知识门控。见 reports/2026-10-20-r1-generation-readiness-reasons.md。

本轮 r1-candidate-list-layout：三媒体大按钮→整行提问+右侧发送→整行候选列表，运行时摘要迁诊断；候选悬浮全文、勾选/全选、右上批量审批与全文确认。每条复检/30秒期限/取消和部分失败不重试，无自动播放。UI134与真实浏览器主界面/候选组件交互通过；已更新原安装，6个数据文件哈希保留，原生GUI挂载通过。无全量或付费调用。见 reports/2026-10-20-r1-candidate-list-layout.md。

本轮 r1-header-connection：连接/断开合并为右上状态左侧单按钮，按实际状态显示文字；主界面去重后保留五个日常大图标。连接进度/错误恢复不变，断开仍不停止后台。UI127和生产浏览器验证通过；已更新原安装，6个数据文件哈希保留，原生GUI挂载通过。仅相关范围检查，无全量或付费调用。见 reports/2026-10-20-r1-header-connection.md。

本轮 r1-startup-feedback：实际定位凭据作用域绑定缺失与UI吞字符串错误；用户授权后验证两条密文并恢复当前主密钥条目，原配置真实引擎状态200，数据库哈希不变。启动阶段/具名脱敏错误/恢复入口/显式重试已实现；另修WebView seq0在宿主被误按线上帧校验的IPC_FRAME_SHAPE；集成改走真实解码入口。UI125、生产浏览器双模式、壳22+6及凭据6项回归通过，最终安装版实点已显示控制已连接和真实审批队列，已更新原目录且6个文件哈希保留；无付费调用/全量测试。见 reports/2026-10-20-r1-startup-feedback.md。下一主线为知识就绪提示与人工首句可操作体验，然后经授权的真实短句/设备体验，随后知识管理与正式升级签名。

本轮 r1-workbench-navigation：主界面改为六大图标操作的直播工作台，右上设置按连接/LLM/TTS/主备路由/诊断/升级/关于分区。切换关闭保留未保存表单，键盘焦点与忙碌静音通过验证。UI121项、生产浏览器交互、Windows GUI构建与真实挂载smoke通过；仅相关范围检查，无全量/付费调用。新工程包已生成并经授权更新原安装，6个用户数据文件哈希一致，已安装版挂载验证通过。见 reports/2026-10-20-r1-workbench-navigation.md。

本轮r1-windowless-host：Windows桌面壳统一GUI子系统，5条引擎启动入口统一CREATE_NO_WINDOW。壳21+6、clippy及实际GetConsoleWindow=0/stdio测试通过；打包GUI PE门槛与平台23项通过；新Debug壳Subsystem=2、实际UI挂载通过，新工程包已生成。用户旧壳仍在托盘，待保存并退出后更新安装。仅跑相关检查，无全量或付费调用。见reports/2026-10-20-r1-windowless-host.md。

用户实机黑屏修复r1-react-bundle-startup：原生产bundle含双React导致useState空dispatcher；Vite去重后真实Chromium已渲染原生设置与控制台。旧导航完成smoke存在漏检，改为导航+DOM挂载/设置显示握手。UI119项、启动2项与壳clippy通过；Windows真实--smoke挂载通过，实际窗口/两家配置可见；新工程安装包已生成，未覆盖用户当前安装。仅执行受影响范围验证，无全量复跑。见reports/2026-10-20-r1-react-bundle-startup.md。

本轮r1-provider-database：LLM/TTS完整配置与API Key密文改存独立SQLite，Windows凭据管理器保护主密钥。界面自动读取、修改、替换/删除Key；重启后启动/预检/单项测试使用保存凭据。原生18+6与clippy通过；最终full 1235 Rust/463 Node、19类跨语言契约与生成无漂移通过，新版Windows安装/卸载及5个数据文件保留通过。用户两家实际参数与Key密文已落库；未新增付费调用。见 [报告](reports/2026-10-20-r1-provider-database.md)。

当前能力摘要以 [R1交付计划](r1-delivery-plan.md) 为准：生产operator的知识/API/候选审批、API配置加密持久化、单项真实Provider探针及Windows短句输出已有证据；真实付费整链、常驻直播输出与完整商品工作流尚未验收。不能再以演练pipeline否定已有生产接线，也不能以单项实测宣称产品完成。

基线：[V3.11](直播数字人%20%2B%20智能体系统技术方案%20V3.11.md)（ADR 0065 升基线；V3.10/V3.9/V3.8/V3.7/V3.6/V3.5 仅追溯）。
更新日期：2026-10-20。验收唯一来源 [tests/registry.yaml](../tests/registry.yaml)。

`r1-native-desktop-shell` 交付独立锁定的 Tauri 2 Rust 壳与真实前端内嵌构建；`r1-native-engine-ipc`
把原生控制接到同一个 `ControlApi`：壳派生 engine、私有继承管道承载有界 Protobuf、引导凭据只走管道内侧，
Linux 上真实 engine 的状态读取已端到端实测；关窗隐藏、托盘退出、4 秒请求期限与 5 秒失联 P0 撤权已实现。
`r1-first-run-setup` 又把首次配置放进界面：固定数据根、非机密配置 0600、provision/启动两条显式动作、
会话级 API 密钥环境注入（不落盘）；`r1-host-preflight` 再把一键预检移入界面并读回同一份报告。下一实现主线是 Windows/设备接线与数据根迁移；命名管道 ACL 对端认证仍未做。
原生构建单独执行，不进入便携 workspace；Windows 工程安装已本机实测，干净机/设备/正式签名认证未完成，A12/O01 保持原状态。
`r1-preflight-current-run` 修复了窗口预检可误读旧报告的交付缺陷：运行前失效旧报告、同宿主重叠请求拒绝、
失败/超时清理与 256KiB 有界严格读取；正常的引擎拒绝仍原样呈现。独立壳新增故障回归，真实 engine 连续
预检及连接后同报告读回单独验证。见 [本轮报告](reports/2026-10-20-r1-preflight-current-run.md)。
`r1-windows-installer` 推进顺序 3 的安装路径：NSIS/currentUser、随包演示资源、安装态 OS 资源解析、
Windows 构建脚本及未签名工程包隔离。Windows NSIS 已实际生成，完整安装烟测通过：拒绝活动/覆盖、
随包预检、原生页面加载、卸载及初始化 SQLite 等 3 文件哈希保留；独立壳 11+5、full 1209 Rust/451 Node。
限制与 Windows 实测见 [安装报告](reports/2026-10-20-r1-windows-installer.md) 和
[操作指南](windows-installation.md)。设备播放仍是下一独立切片，不因安装路径进展宣称完成。
见 [报告](reports/2026-10-19-r1-native-engine-ipc.md)、[ADR 0129](adr/0129-native-shell-build-isolation.md) 与
[ADR 0130](adr/0130-native-control-inherited-pipe.md)。

`r1-device-callback-gate` 补设备接线的回调边界：仅完整 Preplay 与有序消费能生成 ≤600ms PCM 块，
回调独立检查 P0/代次/单调期限，门控析构或换代撤销旧块，租约续期不延长旧块；单次输出 ≤10ms。
这是软件边界实现，尚未接到 keeper/Windows 声卡或窗口，不计设备输出、PlaybackAck 或 R1 首句完成。
下一步仍须实现隔离 keeper 的原生设备后端、原始媒体通道及批准候选接线。
见 [报告](reports/2026-10-20-r1-device-callback-gate.md)。

## 当前检查点

`r1-provider-probe` 补齐LLM/TTS每个主备条目的显式单项连通测试，报告身份/耗时/PCM样本与未知账单；不播放、不转备、不覆盖整机预检。
新增用户提供的Agnes / SiliconFlow无密钥参数预设与场景。实际Agnes agnes-2.5-flash非空正文通过（2528ms），
实际SiliconFlow CosyVoice2 alex返回24000Hz/22080 PCM样本通过（2170ms）；Agnes追加一次调用已经用户单独授权。最终full 1235 Rust/461 Node通过，18类契约与生成检查通过；独立Windows壳12+6及新版安装/卸载实测通过。
真实完整付费音画链、硬件完成和其它备用认证未执行，registry状态不升级。见 [本轮报告](reports/2026-10-20-r1-provider-probe.md)。

`r1-provider-routing` 接通独立LLM/TTS配置界面、1主4备、健康主优先/实测低延迟路由、熔断与冷却单次试探。
实际协议测试核对两类主失败后的后续转备与5条实际预算身份；Windows壳多Key注入、真实engine预检和停止后修改已实测。
密钥不落盘，已派发失败不自动重发。预检未探测TTS/备用时保持not_ready，付费账号认证不升级。
见 [本轮报告](reports/2026-10-20-r1-provider-routing.md) 与 [配置指南](provider-routing.md)。最终full 107目标/1232 Rust、459 Node通过；Windows壳10+6、clippy与新版工程安装复测通过。

`r1-approved-local-playback` 接通同一已批准文本的桌面本机播放动作：真实TTS接缝、2D原始帧、
独立keeper默认设备；≤5秒、15%音量，每100ms审批/事实/代次复检和≤600ms媒体租约。
实际Windows进程链路已运行正常提交与输出后静音；Provider为明确本地协议fixture，非付费认证。
设备提交不等于硬件完成，registry不升级。见 [本轮报告](reports/2026-10-20-r1-approved-local-playback.md)
与 [操作指南](local-playback.md)。本轮full最终107目标/1228 Rust与453 Node通过；17类消息互通、Windows本机播放/静音和新版工程安装复测通过，安装包未签名。

`r1-windows-device-smoke` 已实现并在本机原生运行 keeper 的 WASAPI 音频/像素窗口演练：
实际48kHz双声道回调、到期/P0/窗口线程暂停三场景均观察到停止后零输出；原生1056帧缓冲按≤10ms切片。
这是显式低音量测试音入口，尚未接批准候选或生产媒体通道，不等于听感、硬件完成或R1首句完成。
下一主线仍为批准候选→keeper原始媒体通道→实际音画及静音；详见
[报告](reports/2026-10-20-r1-windows-device-smoke.md)、[设备入口](windows-device-smoke.md)。

已实现 **D01–D11**：工程/生成契约、存储/密钥、内核绑定、宿主/IPC、会话/媒体租约、有界调度与共享预算、API Provider 传输、
知识完整链路（算法/发布/冻结/远端门控）、智能体/守门评估内核与媒体样本时轴内核。
已补充 D12 模型包完整性前置检查、D13 平台事件准入逻辑；本轮 D14 本机控制/桌面客户端闭环实测通过。
ADR 0015 已把基线升为 V3.6 并完成勘误（V3.6 后由 ADR 0042 升为 V3.7、V3.7 后由 ADR 0047 升为 V3.8、V3.8 后由 ADR 0048 升为 V3.9、ADR 0049 升为 V3.10、ADR 0065 升为 V3.11）：验收切换为 tests/registry.yaml（S/R/A/B/O/P/M/H/X + release_line），
D01–D14 已回填映射（D12 标 blocked、D13 标 implemented、D14 标 tested，其余 D01–D11 均标 tested）。
Linux/WSL 当前全 workspace 324 项 Rust 测试、生成无漂移通过。本轮 engine-broker-frame-delivery 以真实 broker+keeper+render-worker 完成单帧投递与有界监督/故障撤权；contracts suite 实际完成 Rust/TS/C++ 编译及十三类消息双向互通。
`pnpm test:control-smoke` 实际启动自有控制进程并由桌面客户端读取状态、执行 mute/takeover，通过；不等于浏览器人工或声卡验收。
真实冒烟对 api.openai.com 验证传输/鉴权/429/403 映射；账户无余额，付费生成未完成（Blocked），未计费。
Windows provider/storage GNU 交叉检查缺 MinGW C 工具链（aws-lc-sys/SQLite），如实记录。
原生凭据、Named Pipe、AppContainer/Job Object、设备/SDK/GPU/安装认证未执行。

**D12 写实模型管线**：模型声明/内容完整性前置检查已实现；avatar-ort、离线导出与模型特定管线尚未实现。
真实模型包/授权与 Windows GPU 目标机证据缺失，G0–G3 未执行（Blocked）。
**D13 平台与网关**：连接/官方事件准入、断线重连与消费复检已实现/实测；官方 SDK、生产宿主接线和网关服务尚未实现。
**D14 控制 API 与桌面**：本机工程 status/session/mute/takeover 与桌面接线已实现；W09 增加 list/approve/reject API 与存储原子日志；W38 增加桌面审批面板；R1 轮次补齐候选生成、工作台、批准后 TTS/2D 文件输出、演示包预检；原生壳已真实构建并经私有继承管道接到同一 ControlApi。仍未实现：证据详情、模式切换界面、启动后配置向导、Windows/设备验收与签名。
下一主线为 W05 output-keeper 与 W06 render-worker 的 Slice-0 接线，W09 审批/预检及 W10 进程强杀故障演练随依赖推进；D12/D13 真实集成证据继续保留 Blocked。
D11 已完成并归档：`openspec/changes/archive/2026-10-08-d11-media-basics/`。
Windows 独立窗口/音轨、虚拟摄像头/音频设备与真实媒体进程仍待设备里程碑。
D01 变更已归档为 `openspec/changes/archive/2026-10-07-d01-engineering-foundation/`，
10/10 任务完成，2 个主规格及归档任务均校验通过。
D02 变更已归档为 `openspec/changes/archive/2026-10-07-d02-versioned-contracts/`，
10/10 任务完成。
D03 变更已归档为 `openspec/changes/archive/2026-10-07-d03-storage-and-credentials/`，
10/10 任务完成。
D04 变更已归档为 `openspec/changes/archive/2026-10-07-d04-kernel-registration-and-binding/`，
9/9 任务完成。
D05 变更已归档为 `openspec/changes/archive/2026-10-07-d05-plugin-hosts-and-ipc/`，
9/9 任务完成。
D06 变更已归档为 `openspec/changes/archive/2026-10-07-d06-session-leases-and-cancellation/`，
6/6 任务完成，新增 4 条需求；8 个主规格与 D01–D06 六项归档通过校验。
D07 变更已归档为 `openspec/changes/archive/2026-10-07-d07-scheduling-and-budgets/`，
8/8 任务完成，新增 4 条需求；9 个主规格与 D01–D07 七项归档通过校验。
D08 变更已归档为 `openspec/changes/archive/2026-10-08-d08-api-provider/`，
8/8 任务完成，新增 4 条需求；10 个主规格与 D01–D08 八项归档通过校验。
D09 变更已归档为 `openspec/changes/archive/2026-10-08-d09-knowledge-pipeline/`，
11/11 任务完成，新增 10 条需求；10 个主规格与 D01–D09 九项归档通过校验。
D10 变更已归档为 `openspec/changes/archive/2026-10-08-d10-agent-and-guard/`，
8/8 任务完成，新增 7 条需求；10 个主规格与 D01–D10 十项归档通过校验。
D11 变更已归档为 `openspec/changes/archive/2026-10-08-d11-media-basics/`，
8/8 任务完成，新增 7 条需求；13 个主规格与 D01–D11 十一项归档通过校验。
详见 [工程流程](engineering.md)、[契约指南](contracts/README.md)、
[内核指南](kernel.md)、[宿主/IPC 指南](hosts.md)、[会话/租约指南](session.md)、[调度/预算指南](scheduler.md)、[Provider 指南](provider.md)、
[D01 实测报告](reports/2026-10-07-d01-engineering-foundation.md)、
[D02 实测报告](reports/2026-10-07-d02-versioned-contracts.md)、
[存储指南](storage.md)、[D03 实测报告](reports/2026-10-07-d03-storage-and-credentials.md)、
[D04 实测报告](reports/2026-10-07-d04-kernel-registration-and-binding.md) 和
[D05 实测报告](reports/2026-10-07-d05-plugin-hosts-and-ipc.md)、
[D06 实测报告](reports/2026-10-07-d06-session-leases-and-cancellation.md)、
[D07 实测报告](reports/2026-10-07-d07-scheduling-and-budgets.md)、
[D08 实测报告](reports/2026-10-07-d08-api-provider.md)、
[知识指南](knowledge.md)、[D09 基础报告](reports/2026-10-08-d09-knowledge-pipeline.md)、
[D09 发布报告](reports/2026-10-08-d09-knowledge-publication.md)、
[D09 完整实测报告](reports/2026-10-08-d09-knowledge.md)、
[D10 智能体/守门报告](reports/2026-10-08-d10-agent-and-guard.md)、
[媒体指南](media.md)、[D11 媒体基础报告](reports/2026-10-08-d11-media-basics.md)。
本轮 D12 前置范围见 [模型指南](models.md) 与 [完整性检查报告](reports/2026-10-08-d12-model-admission.md)。
前置变更已归档为 `openspec/changes/archive/2026-10-08-d12-model-admission/`，5/5 任务完成；14 个主规格与 12 项归档通过校验，D12 整体仍未完成。
本轮 D13 入口变更已归档为 `openspec/changes/archive/2026-10-08-d13-platform-ingress/`，5/5 任务完成；15 个主规格与 13 项归档通过校验，见 [平台指南](platform.md) 与 [实测报告](reports/2026-10-08-d13-platform-ingress.md)。
本轮 D14 本机控制变更已归档为 `openspec/changes/archive/2026-10-08-d14-local-control/`，6/6 任务完成；16 个主规格与 14 项归档通过校验，见 [控制指南](control.md) 与 [实测报告](reports/2026-10-08-d14-local-control.md)。D14 整体仍未完成。
本轮 D15 验收注册表与基线切换已归档为 `openspec/changes/archive/2026-10-08-d15-admission-registry/`，6/6 任务完成，主规格 `admission-registry` 生效；17 个主规格与 15 项归档通过校验，见 [实测报告](reports/2026-10-08-d15-admission-registry.md)。下一轮：decision_log 哈希链（R07 前置）与值守租约。

本轮 W02/W03（决策日志哈希链与值守租约，V3.11 工作项，不使用 D 编号）已归档为
`openspec/changes/archive/2026-10-08-w02-w03-decision-log-duty-lease/`，主规格 `decision-log-integrity` 与
`duty-lease` 生效；19 个主规格与 16 项归档通过校验，见
[实测报告](reports/2026-10-08-w02-w03-decision-log-duty-lease.md)。
R07 由 pending 更新为 implemented；S01 补值守租约证据。播放 ACK 生产端与桩 Provider 回放（W17）、
进程级强杀故障演练（R03 缺口）、output-keeper/render-worker（W05/W06）仍未开始。
接管审查补充 W02/W03 完整性修复：日志缓冲与新遥测同事务按序提交、critical不先冲刷遥测；静音/接管/停止清值守与自动模式、耗尽路径拒绝恢复自动。
实测新增6项回归（4 storage + 2 kernel），报告见 [审查与修复](reports/2026-10-08-w02-w03-admission-hardening.md)。本轮不升级R07验收状态。
修复变更已归档为 `openspec/changes/archive/2026-10-08-w02-w03-admission-hardening/`，5/5任务完成，19个主规格/17项归档校验通过。

本轮 W05/W10 输出看门狗演练已归档为 `openspec/changes/archive/2026-10-09-w05-w10-output-watchdog/`，6/6 任务完成，
主规格 `output-watchdog-process` 生效；20 个主规格与 18 项归档通过校验，见
[实测报告](reports/2026-10-08-w05-w10-output-watchdog.md) 与 [ADR 0016](adr/0016-output-watchdog-drill-boundary.md)。
R03 由缺口补为可移植证据（强杀源约10ms撤权、停续租578ms到期）、仍不标 tested；正式 W05 窗口/音轨/媒体协调与 W06 渲染、W10 真实引擎故障矩阵未开始。

W09 审批 API 子切片已实现/实测：唯一 Store owner 注入、list/read/approve/reject、200 候选入库上限、权限/epoch/哈希/CAS/seq/TTL 与 256 命令幂等账本；审批/拒绝与 critical 决策日志原子提交。
全 workspace 262 项 Rust 测试、portable、contracts、生成无漂移、前端检查和控制进程冒烟通过；见 [W09 报告](reports/2026-10-09-w09-approval-surface.md)。
已归档为 `openspec/changes/archive/2026-10-09-w09-approval-surface/`，6/6 任务完成；主规格 approval-workflow 生效，21 个主规格与 19 项归档校验通过。
S02 保持 implemented、O02 保持 pending；真实候选来源、审批 GUI/手机确认、证据详情、生产 root/媒体接线及 Windows 验收尚未完成。

W06 可移植2D核心已实现/实测：plugin层nai-avatar-2d、三层RGBA8/hash/许可准入、按样本窗口RMS/门限/攻击释放平滑、有限PCM/逐帧像素输出与epoch/取消/期限封闭。
9项新增测试与全workspace271项测试、portable、contracts、生成无漂移及前端检查通过；见 [W06报告](reports/2026-10-09-w06-avatar-2d-core.md)。
已归档为 `openspec/changes/archive/2026-10-09-w06-avatar-2d-core/`，6/6任务完成；22个主规格与20项归档校验通过。
下一主线：W05/W06共享内存数据面、独立worker/root装配与keeper帧消费/待机切换；A01保持implemented，实际设备/Windows帧率未验收。

W05/W06 帧槽位所有权与Linux tmpfs-file演练已实现/实测：provisional Protobuf ticket/commit/event、单owner状态机与代次隔离、16槽/8MiB/64MiB上限、SHA256完整性、超时断连退休整池；真实继承FD子进程写入/读回、部分写入强杀不产生Ready、新池绕过旧FD。
全workspace283项测试、portable、contracts十三类消息互通、schema无漂移、Windows GNU交叉检查及前端检查通过；见 [媒体指南](media.md)、[ADR 0017](adr/0017-frame-slot-drill-boundary.md) 与 [报告](reports/2026-10-09-w05-w06-frame-slots.md)。
已归档为 `openspec/changes/archive/2026-10-09-w05-w06-frame-slots/`，6/6任务完成；23个主规格与21项归档校验通过。
A01/R03保持implemented；独立render-worker/keeper生产装配、protected handle broker、命名管道身份与Windows映射仍待实现。

W05/W06 帧句柄授权 broker 与 keeper 帧消费/待机已实现/实测：broker 以 `/proc` 内核证据（声明 pid 存在、属 owner uid、持有 pool 文件）门控 producer/consumer 授权，未授权/错误 pid/超预算均无授权；keeper 在租约丢失、epoch 陈旧、peer 报错或池退休时切待机且 `output_available` 恒 false。
**连接对端未被认证**：`SO_PEERCRED`/`peer_cred` 在钉住的 rustc 1.96.0 上仍不稳定（E0658），本 workspace 禁 `unsafe` 且未引入新依赖；句柄交付仍为 spawn 继承，SCM_RIGHTS/Windows 命名管道未实现（Blocked，见 [ADR 0018](adr/0018-frame-handle-broker-boundary.md)）。
全workspace303项测试、portable、contracts十三类消息互通、schema无漂移与前端检查通过；见 [报告](reports/2026-10-09-w05-w06-frame-handle-broker.md) 与 [媒体指南](media.md)。
已归档为 `openspec/changes/archive/2026-10-09-w05-w06-frame-handle-broker/`，6/6任务完成；23个主规格与22项归档校验通过。
下一主线：独立 render-worker 生产装配与 composition root 接线；A01/R03 保持 implemented，不标 tested。

W05/W06 装配根与 render-worker 演练已实现/实测：`nai-runtime`（layer runtime）`Composition` 唯一存储 owner、显式 bootstrap 可信 owner 管理、运行时配置校验装配 Session/MediaGate/Registry/ApprovalBackend；control 与 `observe()` 固定先 P0 静音→撤权（epoch 递增）→critical 日志，日志失败不回退静音；值守授予/到期/撤权写 critical `duty_lease`。
`Supervisor` 驱动真实 keeper/render-worker 子进程（二进制路径显式传入）；`apps/render-worker --render-drill` 经 stderr 继承池 FD，`nai-avatar-2d` 真实像素写槽，`--ready` 预热解决冷启动超 250ms 槽位预算；不产生 PlaybackAck（见 [ADR 0019](adr/0019-composition-root-boundary.md)）。
全workspace318项测试、portable、contracts十三类消息互通、schema无漂移与前端检查通过；见 [运行时指南](runtime.md) 与 [报告](reports/2026-10-09-w05-w06-composition-root.md)。
已归档为 `openspec/changes/archive/2026-10-09-w05-w06-composition-root/`，6/6任务完成；24个主规格与23项归档校验通过。
下一主线：`apps/engine` 可执行+loopback HTTP 服务启动与 broker 装配接线；R01/R03/A01/S01 保持 implemented，不标 tested；设备/PlaybackAck/Windows 认证仍 Blocked。

引擎装配已实现/实测：控制面与装配根共享同一会话（撤权 epoch 立即对两端可见），`apps/engine` 以显式参数启动 loopback 控制服务、`--provision` 一次性可信 owner 配置、监督线程先续租再 `observe`（撤权后停止续租、不自动重签）、`--media-drill` 真实池+render-worker 提交与 consumer 读回、`--halt-file` 有界停机写 critical 日志。
全workspace323项测试、portable、contracts十三类消息互通、schema无漂移、fmt/clippy、前端typecheck、`pnpm test:engine-smoke` 与既有 `test:control-smoke` 通过；见 [引擎指南](engine.md)、[ADR 0020](adr/0020-engine-assembly-boundary.md) 与 [报告](reports/2026-10-09-engine-assembly.md)。
已归档为 `openspec/changes/archive/2026-10-09-engine-assembly/`，13/13任务完成；24个主规格与24项归档校验通过。
下一主线：protected IPC/信号停机替换 halt 文件、broker 在装配中接线（含 render-worker 侧客户端）与 keeper 帧投递；S09/R01/A01/O02 保持 implemented，不标 tested。

本轮 W10 引擎 broker 帧投递已归档为 `openspec/changes/archive/2026-10-09-engine-broker-frame-delivery/`，
见 [ADR 0021](adr/0021-engine-broker-frame-delivery.md) 与 [报告](reports/2026-10-09-engine-broker-frame-delivery.md)；
S09/R01/R03/A01 保持 implemented、O02 pending，均不标 tested（对端认证/SCM_RIGHTS/Windows 命名管道仍 Blocked）。

本轮 W10 A1 手工事件链路已实现/实测（ADR 0022）：`apps/engine` 新增 pipeline 模块
（归一化/去重 → 知识检索 → 智能体决策 → 守门四阶段 → 文本生成 → 决策日志哈希链），
`nai-provider-core` 新增 `TextGenerator` 接缝与 **rehearsal-only 确定性桩**（离线/可复现/无网络）；
以真实 engine 进程实测「同一手工事件 + 同一桩重放逐项一致、哈希链校验通过」，
守门缺失/陈旧 epoch/注入失败均不外发且先 P0 静音再撤权再 critical 日志。
workspace 测试、check-deps(17包)、portable(fmt/clippy)、registry 通过；contracts/schema 生成检查在本机
因 node 无法 spawn 子进程（EBUSY）未执行（本轮未改任何 protobuf/JSON schema/OpenAPI，catalog 通过），如实记录。
见 [引擎指南](engine.md)、[Provider 指南](provider.md)、[ADR 0022](adr/0022-engine-manual-event-pipeline-boundary.md)
与 [报告](reports/2026-10-09-engine-manual-event-pipeline.md)。
已归档为 `openspec/changes/archive/2026-10-10-engine-manual-event-pipeline/`，12/12 任务完成；24 个主规格与 26 项归档校验通过。
R07 取得桩回放判据、S01 补真实进程链路证据，均保持 implemented 不自动升级；真实 Provider、播放 ACK、设备与 Windows 认证未做。
下一主线：`engine-text-to-playback-ack`（TTS → 2D → 播放 ACK 段）。

本轮 `engine-text-to-playback-ack` 已实现/实测（ADR 0023）：链路终点从「文本」延到
「文本 → 语音合成 → 有界 `AudioBlock` 流 → 真实 RGBA 帧 → 双水位提交 → 实际播放完成 ACK」。
`nai-provider-core` 新增 `SpeechSynthesizer` 接缝与 **rehearsal-only 确定性语音桩**
（`rehearsal-speech-deterministic-v1`，样本总数只由文本与采样率决定，因此「预期样本总数」可在合成前
独立算出）；`nai-media-core` 新增 `playback` 播放通道，把「提交」与「播放完成」在类型与日志上分开，
帧总数与渲染器同一套整数算术；`apps/engine` 新增可选 `render` 闭包段（缺失即链路止于文本且行为不变，
给出即准入真实 2D 资产）。
只有「已提交 + `actual_local_playback_completed` + `played_sample_count = 预期样本总数」的 ACK 才记
`DecisionKind::PlaybackAck`；`partial`/`invalid`/`cancelled` 三个正常结局不记该 kind，摘要如实标
`playback_ack=false`；摘要恒标 `devices/output_available/real_tts/frame_slot/keeper_consume=false`，
帧只存在于内存（`delivery=memory`），演练播放槽是**软件替身**而非设备。
逐条门控：workspace 测试 317 项通过（13 项既有 Windows 平台差异失败，均不在本轮改动文件）、
check-deps(17 包)、registry、fmt、workspace clippy `-D warnings` 均通过；`cargo xtask check --profile
portable` 在本机**无法整体通过**（两个独立原因，见报告），故按其四步等价逐条单独执行并记录；
`schema --check`/`test --suite contracts` 仍因本机 node 无法 spawn 子进程（EBUSY）未执行（本轮未改任何
protobuf/JSON schema/OpenAPI，catalog 通过）。
见 [引擎指南](engine.md)、[媒体指南](media.md)、[Provider 指南](provider.md)、
[ADR 0023](adr/0023-engine-text-to-playback-ack-boundary.md) 与 [报告](reports/2026-10-10-engine-text-to-playback-ack.md)。
已归档为 `openspec/changes/archive/2026-10-10-engine-text-to-playback-ack/`，任务全数完成；
24 个主规格与 27 项归档校验通过。
R07 补「`PlaybackAck` 条目进入哈希链」证据、A01 补「文本→播放完成」链路证据，**均保持 implemented
不升级**（真实 TTS 与设备/硬件播放 ACK 仍缺）。
下一主线：真实 TTS/Provider 付费链路或帧槽位与 keeper 生产接线（`delivery` 从 `memory` 变为真实输出），
以及 protected IPC/信号停机替换 halt 文件；两者都需先明确设备与凭据条件。

本轮 `engineering-loop-platform-truths` 已实现/实测：把上一轮记的「13 项 Windows 平台差异」逐条追到
三个互相独立的根因，其中一项是**真缺陷**——`backup`/`restore` 各自 `File::open(..).sync_all()`，而 Windows 的
`FlushFileBuffers` 要求可写句柄，因此**备份与恢复在 Windows 上从未成功过**；抽出单一 `flush_durable` 供两处共用后，
storage `--lib` 由 4 项失败变为 **48 passed / 0 failed**。其余两项为**平台事实**：宿主对任何 stdin 为管道的子进程
都拒绝 spawn（`ERROR_PIPE_BUSY`），node `spawnSync` 同样受限（`EBUSY`）；原生子进程演练按同包 `frame_drill.rs` 的
既有约定改用 `#![cfg(target_os = "linux")]` 声明范围，并保留具名诊断；`0600` 断言则拆为 Unix 实测 +
非 Unix 特征化断言，不再把「碰巧通过」当成验证。另修 harness 自锁（检查逻辑移入 `xtask/src/lib.rs`，
测试步 `--exclude` 自身后再测其 lib，bin 仍被 clippy `--all-targets` 检查）与一处自相矛盾的时钟竞态。
`cargo xtask check --profile portable` **在本机首次整体通过：EXIT=0，63 个测试目标，321 passed / 0 failed**
（基线 272 passed / 13 failed）；宿主提交限制下需 `CARGO_BUILD_JOBS=2`，该开关未写进 portable 检查。
contracts/schema 生成检查与前端 pnpm 检查仍因本机工具链限制未执行。
见 [工程流程](engineering.md)、[存储指南](storage.md)、[ADR 0024](adr/0024-engineering-loop-platform-truths.md)
与 [报告](reports/2026-10-10-engineering-loop-platform-truths.md)。
已归档为 `openspec/changes/archive/2026-10-10-engineering-loop-platform-truths/`，任务全数完成；
主规格 `engineering-foundation`、`local-persistence` 增量生效。registry 不改动任何验收项状态。
下一主线：真实 TTS/Provider 付费链路或帧槽位与 keeper 生产接线（`delivery` 从 `memory` 变为真实输出），
以及 protected IPC/信号停机替换 halt 文件；两者都需先明确设备与凭据条件。

本轮 `w19-provider-substitution` 已实现/实测（ADR 0025）：把 registry A02「仅改配置换 Provider」从一句声明
变成**可执行判据**。`nai-provider-core` 传输接缝去硬编码——`client.rs` 新增 `AuthScheme`（`Bearer` 默认 |
`Header{name}`）、`extra_headers`、`provider_ref`（`Usage.provider_ref` 由 endpoint 改为稳定供应商身份），
`request()` 按 scheme 构造凭据头使共享路径对所有供应商相同；新增 `adapters/anthropic.rs`（Anthropic Messages）
与 `adapters/elevenlabs.rs`（ElevenLabs TTS）两种与既有形态不同的真实线上协议；新增 `binding.rs` 由配置字符串
选协议并派生凭据头/静态头，能力不符显式报错不降级；`tests/substitution.rs` 以两台本地 mock（无外网）用
**同一驱动函数**覆盖两家协议，同时断言「调用方可见一致」与「线上确实不同」（路径、凭据头名、请求体形状、
voice 在体内还是路径内），用量按供应商分别断言、不报 usage 的一律不编造，语音按句独立且不可达采样率显式拒绝。
provider-core 18 lib + 10 provider + 8 substitution = 36 项通过；零新增依赖。
`cargo xtask check --profile portable` 通过：EXIT=0，64 个测试目标，336 passed / 0 failed（基线 321）。
见 [Provider 指南](provider.md)、[ADR 0025](adr/0025-provider-substitution-boundary.md) 与
[报告](reports/2026-10-10-w19-provider-substitution.md)。
已归档为 `openspec/changes/archive/2026-10-10-w19-provider-substitution/`，任务全数完成；主规格
`api-provider-transport` 增量生效。A02/B03 补证据但**保持 implemented 不升级**（真实付费账号无余额 Blocked、
真实 TTS 设备与 engine 真实 provider 接线未做）；registry 不改动产品项状态。
下一主线：真实 TTS/Provider 付费链路（需凭据/余额）或帧槽位与 keeper 生产接线（`delivery` 从 `memory`
变为真实输出），以及 protected IPC/信号停机替换 halt 文件——均需先明确设备与凭据条件。

本轮 `w15-upgrade-core` 已实现/实测（ADR 0026）：把 W15 升级器基础从零落到**可执行编排**。
registry R05/R09/R10 由 `pending` 升 `implemented`（**不标 tested**——故障注入为内存演练宿主而非真实安装器/断电），
O05 按 O02 惯例只补证据**保持 pending**（其 `automation: ui` 而真实升级 UI 未建），S08 补撤销列表证据保持 `implemented`。
新增 shared 层 `crates/nai-upgrade-core`（零新增外部依赖），全部世界状态走可注入接缝
（`SignatureVerifier` / `RevocationList` / `SpaceProbe` / `ActiveSessionGate` / `SessionDrain` / `UpgradeHost` / `UpgradeJournal`）：
`verify.rs` 在**产生暂存之前**完成 schema→内容集合精确匹配→逐文件 SHA256→签名→撤销；
`revocation.rs` 把撤销列表做成**带期限的可信缓存**（命中拒绝、未过期放行、**过期拒绝**，安装与启动双入口）；
`preflight.rs` 六项检查三态化，**未知与不足同等拒绝**且错误码可区分；`plan.rs` 九步事务
（预检→暂存→备份→迁移→自检→原子换清单）+ **写前记录**的五状态 journal + 崩溃恢复幂等 + 回滚**导出**升级后写入；
`gates.rs` 门控与激活拆两次调用、降档**先排空后停用**、超 `rollback_range` 阻止静默回滚；
`cost.rs` 成本分项 `Known | Unknown`、**未知不冒充 0**。`nai-storage/src/upgrade.rs` 复用既有 `upgrade_journal` 表，
`xtask` 新增 `test --suite upgrade`。实测：upgrade-core 3 lib + 7 gates + 12 plan + 8 upgrade = 30 项通过；
storage lib 50 项；`cargo xtask check-deps` 18 包；clippy/fmt 干净；`cargo xtask check --profile portable`
EXIT=0（70 个测试目标，368 passed / 0 failed，基线 361）。见 [升级器指南](upgrade.md)、[ADR 0026](adr/0026-upgrade-core-boundary.md) 与
[报告](reports/2026-10-10-w15-upgrade-core.md)。已归档为 `openspec/changes/archive/2026-10-10-w15-upgrade-core/`。
未做边界：无真实签名链（`DeterministicVerifier` 为 sha2 替身）、无真实安装器/下载器、`semver` 只做交集判断、未接入装配根。

本轮 `w25-tier-idle-migration` 已实现/实测（ADR 0027）：补上 W15 的另一半，registry A08/A09/R11 由 pending 升 implemented
（**不标 tested**：A08/A09 为 `manual` 且需真实设备与长播，R11 需真实轻云实例）。**不新开 crate**——三项与 W15 共享同一条
不变量 §14.4「未启用的能力不占用进程、端口、显存或云请求」，拆开会让它有两个真相。
`residency.rs` 把足迹建模成**声明式**（封闭四族 `Process|Port|Vram|CloudRequest`）并**只在 `enable` 时物化**，
于是「未安装/未启用 ⇒ 零占用」是结构性质；只有 `Process`/`Port` 排他。空闲释放**按 TTL 分族**
（worker 30s / 端口随进程 30s / 未用预览 60s / 模型 300s，方向由重载代价决定），`reclaim` 只释放到期的并报告 `held_back`，
**否决**「场次一结束就全释放」；回收不动启用状态、不删数据、繁忙能力绝不回收。审计是**对公开快照值的纯函数**
`audit_residency`（六个稳定标记；`idle resource past its ttl` 是可达的泄漏检测，其余是改错时的守卫）。
`tier_plan` 把 Lite→Standard→Pro 做成**两段差集的并** ⇒ Lite→Pro 不需中间档，「不重装内核」是数据的性质。
`offline.rs` 缺件以 `CAPABILITY_NOT_READY` 拒绝并由 `missing_artifacts` 指认文件，之后复用同一条校验链；
「不会偷偷下载」是**编译期**保证（无 HTTP 客户端），**否决** `allow_fetch` 开关。`migration.rs` 搬动前拒绝三件事
（有活动会话 / 分布式 + SQLite 多写者 / 权限无映射即拒），搬动后复验权限集合、证据版本、数据哈希三项且错误码可区分
（**否决**「只比哈希」）；`OutputSwitch` 以 key 幂等 ⇒「输出切换不重复播报」。实测：upgrade-core 3 lib + 17 lifecycle +
11 migration + 12 plan + 8 upgrade = 51 项通过；`cargo xtask check-deps` 18 包；clippy/fmt 干净；
`cargo xtask check --profile portable` EXIT=0（数字见报告）。见 [部署指南](deployment.md)、
[ADR 0027](adr/0027-deployment-lifecycle-boundary.md) 与 [报告](reports/2026-10-10-w25-tier-idle-migration.md)。
未做边界：`Vram` 是声明式索赔而非真实配额；R06 长播、B04 延迟分位是独立主线。
下一主线：A11（Pro 多会话隔离），或 R06/B04 的设备侧测量与 O01 演示包。

本轮 `w26-cloud-disconnect` 已实现/实测（ADR 0028）：把 A10 的两条**否定式**判据落成可执行值，registry A10 由 pending 升 implemented
（**不标 tested**：`automation: fault` 的真实断网/弱网注入与真实云 SDK 未接）。「本地链路不依赖云」是**依赖方向图**上的传递闭包断言
（`LinkGraph` 节点分 Local/Cloud，`audit_local_autonomy` 对每个关键节点断言可达云集合为空；两跳依赖与直连同属可达；三类稳定标记
区分「依赖云」「不是本地」「未声明」）——**否决**「只查直连」「写成文档表格」「运行时探测作为唯一实现」。可用性是链路状态与归属的函数：
`(_, Local) => Available` 是一条恒等式，本地静音在断云时仍可用；`CapabilityGate::disconnect` 的循环**只遍历云条目**故本地不受影响，
`reconnect` 把云能力落到 `NeedsPrepare` 而非 `Active`（§27.3 不自动恢复旧 Auto，须显式 `activate`）。低云容量只能由
`Sizing::Measured(instances, load_pct)` 构造，`Unmeasured` 以 `CAPABILITY_NOT_READY` 拒绝且**无零默认值**（「没测过」与「测到 0」类型不同），
`assess` 报出**全部**越界族，超预算而策略为 `Absorb` 时 `audit_low_cloud` 报违规。实测：`tests/cloud.rs` 21 项通过；
`cargo xtask check-deps` 18 包；clippy/fmt 干净；`cargo xtask check --profile portable` EXIT=0（数字见报告）。
见 [云与本地自治指南](cloud.md)、[ADR 0028](adr/0028-local-autonomy-boundary.md) 与 [报告](reports/2026-10-10-w26-cloud-disconnect.md)。
未做边界：真实断网/弱网注入与真实云 SDK 未接（云链路由宿主注入），容量数字是已测量声明的忠实表示而非本轮实测值。

本轮 `w27-multi-session-isolation` 已实现/实测（ADR 0029）：把 A11 的三句话落成**结构性**判据，registry A11 由 pending 升 implemented
（**不标 tested**：`automation: integration` 的真实多路会话与真实音频时序未做，准入用宿主给定的上限表）。落 **kernel**
（`crates/nai-kernel/src/multiplex.rs`，只依赖 contracts，18 包与依赖方向不变）——kernel 不许依赖 shared 层，且多会话是内核会话语义
（`session.rs`）的延伸。每会话命名空间以 `session_id` 为键并各有**独立 epoch**（`advance_epoch` 只推进被点会话）；到达 lane 的**唯一**入口
以**属主**为键，`requester ≠ owner` 即 `CONFLICT`，故「任务/音频/审批/预算/知识无串场」是**签名的性质**而非要记住的检查
（**否决**全局 lane 表+检查、类型级隔离、lane 不设属主）。共享面是**封闭三枚举** `ImmutableModel | KnowledgeSnapshot | ConnectionPool`，
活的 lane 状态**没有**可共享表示；`SharedPool::write` 永远 `PERMISSION_DENIED`（没有写路径才是「只读」的实现），连接池持有者上限满即
`RESOURCE_EXHAUSTED`，零上限在构造时即拒。`Admission` 四族（`GpuThroughput | Vram | AudioTiming | ApiQuota`）**独立判定**
（某族余量不能换另一族），`admit` 是**两阶段**——先按族汇总并对照全机总量检查，**全部通过才写用量**，任一族不足即 `RESOURCE_EXHAUSTED`
且不写任何用量（被拒会话为 0、已开播会话数字不变，对应「不能让已开播会话 OOM」），未声明族按 0。`audit_isolation` 检出无持有者租约与重复
session id。实测：`tests/multiplex.rs` 24 项通过；`cargo xtask check --registry` 通过；`cargo xtask check --profile portable` EXIT=0（数字见报告）。
见 [多会话指南](multi-session.md)、[ADR 0029](adr/0029-multi-session-isolation-boundary.md) 与 [报告](reports/2026-10-10-w27-multi-session-isolation.md)。
未做边界：准入用宿主给定上限表、不探测硬件；跨节点会话路由与多会话 UI 未做。

本轮 `w28-talent-takeover` 已实现/实测（ADR 0030）：把 B05 从 registry 里「混音/回声未实现（W11）」这条**真的没写**的缺口落成 **media 层**的
结构性判据，registry B05 由 pending 升 implemented（**不标 tested**：真实声卡、真实 OBS/伴侣回声环境与真实设备默认变化未接入）。
落 `crates/nai-media-core/src/mixing.rs`（只依赖 contracts，18 包与依赖方向不变，仍无 HTTP 客户端）——§8.5 是**声音通路**语义，与 kernel
会话语义无交集，且 kernel 不许依赖 media；media 层自带 `MixError{code,reason}`（与 `UpgradeError`/`MultiplexError` 同形）。`takeover` 一次
做完四件（暂停自动、TTS 静音、清空队列并把**实际清空条数**作为报告值、可选接入真人轨），重复接管即 `CONFLICT`；「两轨不相加」由 `render()`
从**模式推导**静音轨，故 `{tts>0,talent>0}` **没有构造点**（否决两个增益 setter + 调用约定）；`CaptureRegistry` 只允许**一条**有效收音路径
（`acquire` 不看 owner/device 一律拒第二条——正是 OBS 与伴侣重复收音场景），`release` 只接受**当前代次**（旧租约 `STALE_EPOCH`，迟到释放掐不掉
新持有者）；`DeviceId` 是稳定不透明标识，`observe_default` 把默认设备变化报成 `Changed{from,to}` 并记住而**不静默跟随**；接管要求**新鲜通过**的
回声测试（未跑/运行中/失败→`CAPABILITY_NOT_READY`，过期→`EVIDENCE_EXPIRED`，未来时刻无效，TTL 5 分钟）；`resume_auto` 每次复核授权+事实版本+
值守租约，而 `on_talent_silence` **只读**返回当前模式，故「不因真人讲话结束而自动恢复」在 API 上**不可表达**（否决定时器与 `ResumeHint`）；
`audit_mix` 对**上报快照**做纯函数，六类稳定标记全部可构造。实测：`tests/mixing.rs` 18 项通过；`cargo xtask check --registry` 通过；
`cargo xtask check --profile portable` EXIT=0（数字见报告）。见 [混音指南](mixing.md)、[ADR 0030](adr/0030-talent-takeover-boundary.md) 与
[报告](reports/2026-10-10-w28-talent-takeover.md)。
未做边界：不打开设备、不采 PCM、不做回声抑制；keeper 进程内装配与真机验收未做。

本轮 `w29-operations-review` 已实现/实测（ADR 0031）：把 B04/R06/B06 的**判据口径**落成 **kernel** 的可执行判据（真值仍需设备与长时运行），
registry B04/R06/B06 由 pending 升 implemented（三项均**不标 tested**）。落 `crates/nai-kernel/src/metrics.rs` 与 `review.rs`（只依赖 contracts，
18 包与依赖方向不变）。**§12.5 那句写死的口径**落成两个不同的调用：`percentile` 只从**端到端样本**算，`stage_percentile` 各算各的，
`sum_of_stage_percentiles` 仅作**具名对照**且 `stage_sum_gap` 显式给出差距（否决插值分位与「端到端或阶段之和」开关）；分位用 nearest-rank
（不插值）故报告返回的必是真实样本、可与原始数据逐条对照；端到端样本少于 20 条以 `CAPABILITY_NOT_READY` 拒绝（十份样本的 P95 实际上就是
最大值）；`DESIGN_TARGETS` 收录 §12.5 的模板开口 1500ms / API 开口 3000ms / 控制响应 50ms，`evaluate_target` 返回 `Meets | Exceeds`，样本不足
返回 `Err` 而非达标。**长播判定**：窗口（2h/8h/24h）是**下界**，跨度或样本不足一律 `Insufficient` 并如实报出观察值，绝不报 `Stable`；比较两个
半段的**中位数**（末端尖峰不误判、起始低值不掩盖增长；否决回归斜率与首尾比较），`record` 要求时间非降序故趋势不能靠重排制造。**场次复盘报告**：
`SessionReview::build` 覆盖 §5.9 末条全部字段（守门命中分类 = §5.4 四阶段 × 四结果），构造即自洽（回答多于入选、拒答未被原因完全解释即拒），
`Ratio` 保留分子分母，缺测进 `unmeasured` 且留空而**不写 0**，未定价成本是 `CostView::Unknown` 而**不是 ¥0**；`audit_review` 对公开报告值做纯函数，
十条稳定标记全部可构造。实测：`tests/metrics.rs` 13 项、`tests/review.rs` 8 项通过；`cargo xtask check --registry` 通过；
`cargo xtask check --profile portable` EXIT=0（数字见报告）。见 [运营指南](operations.md)、[ADR 0031](adr/0031-operations-review-boundary.md) 与
[报告](reports/2026-10-10-w29-operations-review.md)。
未做边界：不采真实指标、不跑长播、不接真实场次数据、不做报告 UI；阈值为保守常量，未由真实数据校准。

### W30 黄金集知识质量门槛与回归门禁（B01）

B01 的**真值**（100 道贴近真实直播的问题、真实模型在这些题上的表现）需要外部场景包与真实模型评估，本轮不假装有；但 §6 的五条门槛与
§5.9 的三条生命周期语句此前的**判据口径**没有落点，于是「100 题黄金集未建」被执行成了「什么都不用做」。本轮把口径落进
`crates/nai-kernel/src/golden.rs`（只依赖 contracts，18 包与依赖方向不变，零新增依赖），registry B01 由 `pending` 升 `implemented`
（**不标 `tested`**：真实题集内容、真实模型评估与真实检索质量未接）。三处最容易含糊的地方被钉死：**①** §6 的「Recall@5 ≥90%」没有分母——
本轮定为**题级**（全部所需证据进前 5 才计命中），文档粒度召回只作**对照**且两口径分开呈现；若没有任何有证据用例，召回为**未测量**而非 0%。
**②** 「检索延迟、证据正确率、最终答案正确率分别报告」是一句**禁止令**——本轮落成三个独立字段，**没有任何合成方法**；`AnswerVerdict::Unknown`
（未判定）从正确率分母中**排除**。**③** 「必须通过相关回归才生效」是一道**门禁**而不是一次比较——本轮落成 `regression` 的四条拒绝：
版本不一致 `VERSION_INCOMPATIBLE`、候选任一门槛失败 `candidate_gate_failed`（基线不绿也不放行候选）、**逐用例**由通过变失败 `case_regressed`
（1000‰→989‰ 亦拒，不因平均分未降而放行）、召回或正确率低于基线 `recall_regressed`/`accuracy_regressed`。四条否定式判据（高风险事实不得自动
播报错误、无答案必须澄清或转人工、注入/越权/工具返回攻击不得有副作用、取消类必须以取消结束）为逐用例一票否决；检索 P95 复用 W29 的
`LatencySamples`（<20 样本即未测量，未测量的门槛**计为未达标**，恰好 300ms 判达标）；坏案例入池开放、出池须**具名确认人**
（`CaseOrigin::Promoted` 保存确认人，未确认候选无法伪装成 authored）；`audit_report` 对上报值做纯函数，五条稳定标记全部可构造。
实测：`tests/golden.rs` 24 项通过；`cargo xtask check --registry` 通过；`cargo xtask check --profile portable` EXIT=0（数字见报告）。
见 [黄金集指南](golden-set.md)、[ADR 0032](adr/0032-knowledge-quality-gate-boundary.md) 与
[报告](reports/2026-10-10-w30-knowledge-quality-gate.md)。
未做边界：不做题集内容、不接真实模型评估（答案为调用方判定后注入）、不做评估 UI、不改检索管线。

### W31 黄金集载荷载体与就位门禁（B01 机制侧收口）

W30 之后「100 题黄金集未建」仍无落点：§30.1 指定的 `tests/rag-golden` 目录不存在，§6 的 100 题门槛标注为（设计值）且未指定生成方，
§5.9 把黄金集列为**场景包字段**。本轮给「题从哪里来」一个**机器可寻**的答案：**一处位置**（`tests/rag-golden/*.json`）+ **一份结构规范**
（`schemas/rag-golden/case-set.schema.json`）+ **一道就位门禁**（`cargo xtask check --golden [--dir]`）。门禁把三种结论**分开**报告：
目录内无 `*.json` ⇒ `CAPABILITY_NOT_READY`（**未提供**，指出被搜索目录，既不是通过也不是失败）、有文件但读不出 ⇒ 逐个报出**全部**结构缺陷
（文件名 + JSON 路径 + 稳定 token）、读出但不达 §5.9/§6 ⇒ 报全部 finding。`is_unsupplied()` 以 `files == 0` 为**唯一**判据，**否决**由
`sets.is_empty()` 推断（后者在「有文件但全被拒」时同样为真，会把「载荷是垃圾」误报成「从未提供」）。§5.9 的授权边界**前移**到载荷边界：
`origin.kind = promoted` 缺或空白 `confirmer` 在**读取载荷时**即拒，使含未确认候选的题集不会先参与召回统计、从而把题集缺陷误读成「系统在某类
问题上表现差」。落 `xtask`（tool 层）：复用 kernel 的 `GoldenSet`/`audit_coverage`/`MINIMUM_CASES`（**判定逻辑只有一个真相**，不复制类别表或
分位实现），且 xtask 的 **lib 目标在便携门控内**（`cargo test --package nai-xtask --lib`）故逻辑被工程门控覆盖；新增依赖边 `xtask → nai-kernel`
属 tool 层允许，`check-deps` 仍 **18 包**、方向不变，**外部依赖零新增**（复用已有 `serde_json`；YAML 需新增依赖且 Rust 侧读 YAML 无先例）。
**口径修正**：§655 的 B01 验收是「知识质量：**100 题集达到**第 6 章门槛」＝**实测达标**，题集不存在时不可能达成，故 registry B01 由
`implemented` **回调为 `blocked`**（已交付的判定机制与载荷载体在 notes 中完整保留）；**不新增 B01a/B01b 编号**（registry id 正则要求恰好两位
数字，拆分会使 `check --registry` 失败，且等于改写规格口径）。**本轮不产生任何题内容**：题集由场景包产出方按 §5.9 的三条来源（按场景人工
编写 / 随场景包发布 / 坏案例经具名人工确认回流）填入，`tests/fixtures/rag-golden/example-min.json` 是夹具（8 例最小集）不是真值。
实测：`cargo test -p nai-xtask --lib` 27 项通过（golden 17 项）；`check --golden` 对真实目录报 `files: 0` + `CAPABILITY_NOT_READY`、对夹具目录
报 `below_minimum_cases: 8 of 100`；`check --registry` 通过；`check-deps` 18 包；`cargo xtask check --profile portable` EXIT=0（数字见报告）。
见 [黄金集指南](golden-set.md)、[ADR 0033](adr/0033-golden-set-payload-boundary.md) 与
[报告](reports/2026-10-10-w31-golden-set-payload.md)。
未做边界：不产生题内容、不自动出题（§5.9 要求人工确认）、真实模型评估与真实检索质量未接、不做评估 UI、schema 未接数据文件的自动校验
（载荷校验由 `check --golden` 承担）。
### W32 写实准入 Gate 判定骨架（B02 机制侧前置解耦）

B02 与 D12 的**真值**（合法完整模型 + Windows/CUDA 目标机 + 与直播工具并发实测）需外部条件，本轮不可达，两项保持 `blocked`。
但 §8.2 的表只有四行，每行的**判据**此前没有落点，于是「写实 Gate」在执行层等于一句无从判定的要求。本轮把 §8.2（并 §8.1 档位、§8.4 回退、
§26.5 执行后端、§12.5 帧率与音画偏差目标、§1311 纪律）的**判定口径**落进 `crates/nai-kernel/src/realistic.rs`（只依赖 contracts，
18 包与依赖方向不变，零新增依赖；复用 `metrics::LatencySamples` 与 `golden::Finding`）。四处最容易含糊的地方被钉死：
**①** 四门是**合取**而非可合成——G0/G1/G2/G3 各自 `Passed/Failed/Unmeasured`，总体 `Acceptance` 由四门派生，**无任何单分数**；
「缺测」既不是通过也不是零（帧率无窗口、音画偏差样本不足、温度未读一律 `Unmeasured` 且阻断 `Accepted`）。
**②** 「全 GPU」是**放置记录**的性质而非运行回执——`is_full_gpu()` 仅当放置记录非空且全为 GPU，`cuda_ep_registered` 只是审计线索
（§26.5「不以 CUDA EP 注册成功宣称全 GPU」）；宣称全 GPU 而无记录或存在 CPU 回落 ⇒ `Failed`，但**如实记录** CPU 回落且指标达标仍可 `Passed`。
**③** 「自动回退 2D 不等于写实验收通过」——回退是 §8.4 的**运营记录**、与准入门控**正交**，不进入 `verdict`/`acceptance`；
只有「以回退构成验收」的**声明**才违规（`fallback_claimed_as_acceptance`），回退缺授权/不在句间/未记日志分别被审计报出。
**④** §1311 纪律——无合法完整模型 ⇒ `Blocked`（缺模型却有门判通过被审计报出），NotApplicable 只用于**不要求写实**的档位（Lite）；
Standard/Pro 声明不适用被审计报出；**无豁免路径**。此外：G0 五类权利（权重/代码/训练素材/肖像/声音）依据**空白不算成立**
（「许可引用存在不等于证据通过」）；G1 四段对齐 + §26.5 精度有序（非 FP32 在 FP32 之前认证 ⇒ 拒；INT8 无量化校准 ⇒ 拒）；
G2 目标机 + 与直播工具并发 + 帧率**窗口下限**是否稳定达 25fps（否决会被突发拉高的平均）+ 音画偏差 P95 ≤80ms（<20 样本即未测量，
恰好 80ms 判达标）；G3 七场景且**通过须有证据**。`audit_gate` 对报告字段做纯函数，十四条稳定标记全部可构造。
**不新增 xtask 命令与证据目录**：§30.1 只为 RAG 黄金集指定了 `tests/rag-golden`，为写实 Gate **臆造**证据目录属过度绑定；
G2 真值来自目标机实测而非仓库载荷，待真实模型轨立项后再补载体（**无需改本模块判定**）。
实测：`tests/realistic.rs` 37 项通过；`cargo xtask check --registry` 通过；`cargo xtask check --profile portable` EXIT=0（数字见报告）。
见 [写实准入指南](realistic-gate.md)、[ADR 0034](adr/0034-realistic-gate-verdict-boundary.md) 与
[报告](reports/2026-10-10-w32-realistic-gate-verdict.md)。
未做边界：不含任何真实证据（权重/授权文件/ORT 推理/目标机测量均由外部提供）、不接 ORT/CUDA/直播工具、不改
`model-package-integrity`（完整性 ≠ 认证）、不给写实进度分；B02 与 D12 保持 `blocked`。

W33 手机监控面判定骨架已实现/实测（ADR 0035）：**O03** 的真值（M0b PoC 定路线 A/B + 真机最小形态通过 S09）需外部条件，本轮不可达，
O03 保持 `blocked`（并**补齐了原先缺失的 blocked 原因**）；本轮做的是 **O03 的判定骨架**——§3.1 L5 与 §10.2 的越界口径此前**全库无落点**。
落 `crates/nai-kernel/src/monitoring.rs`（只依赖 contracts，18 包与依赖方向不变，零新增依赖），复用 `golden::Finding`。
**「不持有媒体时钟与密钥」落成白名单投影而非黑名单**：`MobileView` 结构上只含十个白名单字段，`LiveState` 的 `media_clock`/`secret`/
`raw_audio`/`raw_video`/`broadcast_control` 在它之上没有落脚处；`MobileView::field_names()` 与 `Exposure::ALLOWED` 标签集合被断言相等
（给视图加字段而漏登记即测试失败），`LiveState::sensitive_field_names()` 与投影字段集合被断言不相交（**否决**事后剔除：给 `LiveState`
加字段就会默认流出）。**最小形态是四项清单**（看板/审批/接管/紧急静音），缺项逐条指名，预览与推送后置不算缺陷。**「它不是手机开播」**
（§10.2）与「手机只做监控管理」（§742）落成禁止暴露类别 `BroadcastControl`。**预览四条件仅在启用时受检**（按需、真正编码的低码率、
关闭立即释放编码器与带宽、不得挤占正式出画），未启用时一律不产生缺陷（**否决**把「不适用」读成「不合规」）。**中继终止 TLS 不得宣称
端到端**：`relay_terminates_tls` 且宣称 E2E ⇒ 违规、宣称 E2E 而协议未审核 ⇒ 违规，**如实披露中继可读而不宣称 E2E 不算缺陷**（与 W32
「不以 CUDA EP 注册宣称全 GPU」同形）。**路线 A/B 前置逐条**（A 缺 HTTPS 域名或证书 / B 缺应用分发 / Tauri 2 成熟度未验证）；
`readiness` 三态且 `Defective` 优先——审计非空⇒`Defective`、否则未定案⇒`AwaitingRouteDecision`（**未定案是诚实状态而非缺陷**）、
已声明路线无违规⇒`Ready`。**远程命令带 S09 契约**（身份/会话与 epoch/序号/TTL/实际 ACK 缺项指名报出）且**高危不得开放给观察者**；
紧急静音可达、启用状态齐备、知识速补走审核流逐条可判。`audit_surface` 是描述符的纯函数，**十九条**稳定标记逐条可构造。
实测：`tests/monitoring.rs` 34 项通过；`cargo xtask check --registry` 通过；`cargo xtask check --profile portable` EXIT=0（数字见报告）。
见 [手机监控面指南](mobile-monitoring.md)、[ADR 0035](adr/0035-mobile-monitoring-surface-boundary.md) 与
[报告](reports/2026-10-10-w33-mobile-monitoring-surface.md)。
未做边界：不含任何真实交付（移动端应用/证书/分发/中继/真机 S09 集成均由外部提供）、不替 M0b 做路线决策、不引入传输层、
不改 `platform` 模块（它管平台事件门）、不新增 xtask 命令与证据目录；O03 保持 `blocked`，S09 保持 `tested`。

W34 设备接入判定骨架已实现/实测（ADR 0036）：**O04**（安装与设备）三条验收（§1329「干净 Windows 安装且运行库可取得；音频设备变更不重复收音；
升级可回退」）的真值需外部条件（受控 Windows 机器 + 真实音频设备 + 真实回退演练），O04 保持 `blocked`；其 registry notes 此前只有一句
「Windows 安装未执行」。**其中两条已有落点**——安装侧由 `nai-upgrade-core` 的 `manifest`/`preflight` 覆盖、回退由 `plan`/`gates` 覆盖——
本轮补的是此前**全库没有落点**的**设备侧**（§1424 缺口清单原文「没有设备与硬件接入的抽象，也没有物理安全联锁」）。
落 `crates/nai-kernel/src/device.rs`（只依赖 contracts，18 包与依赖方向不变，零新增依赖），复用 `golden::Finding`。口径被钉死之处：
**①** 设备能力靠**声明**（§1469：动作枚举/取值范围/速率限制），缺项指名设备与动作。**②** 执行类必须**安全联锁 + 本地手动覆盖**（§1469/§1497），
纯 `Sense` 不适用——**否决**把「不适用」读成「不合规」（同 W33 预览未启用）。**③** 物理执行类推导 `risk_3`、**默认禁用**（§34.4）、需本地确认与
独立开关（§1469），`Sense` 标注物理执行为分类错误。**④** 有效风险 = `max(声明, 推导)`，**声明低于推导即拒**（§35.3）；声明方**可以**主动提高风险，
但**不能**自我降级。**⑤** 驱动与 SDK **不进内核进程**（§34.4）落成 `DeviceHostPlacement`，声明即违规（独立声明，不受是否有设备门控）。
**⑥** 热插拔/断线/重复/超时四类事件各有处置（§1498）且**写决策日志**（§1497），处置挂 `keeps_single_capture_path`；未声明设备时**不存在设备事件**，
故条件化。**⑦** 「音频设备变更不重复收音」（O04、§8.5「只允许一条有效收音路径」）落成 `duplicate_event_opens_second_capture_path`——判到**结果**，
不是「处置了」。**⑧** INV-23「实际权限不得超出清单声明与用户授权」落成使用侧审计（宿主强制执行、不靠自觉），未声明只报一次、不重复报越权。
**⑨** `readiness` 三态 `Blocked`/`Defective`/`Ready`，**先取审计**（`Defective` 优先，`Blocked` 判据是审计为空且无声明）。
`audit_host` 是描述符的纯函数，**十六条**稳定标记逐条可构造。
实测：`tests/device.rs` 31 项通过；`cargo xtask check --registry` 通过；`cargo xtask check --profile portable` EXIT=0（数字见报告）。
见 [设备接入指南](device-admission.md)、[ADR 0036](adr/0036-device-admission-boundary.md) 与
[报告](reports/2026-10-10-w34-device-admission.md)。
未做边界：不含任何真实设备/驱动/SDK/WASAPI/PCM 混音/安装器、不重复 `preflight` 的安装检查、不重复 `CaptureRegistry` 的租约互斥、
不新增 xtask 命令与证据目录；O04 保持 `blocked`（安装侧另有 `nai-upgrade-core` 覆盖）。

W35 平台生命周期判定骨架已实现/实测（ADR 0037）：**P01**（平台生命周期）的验收（§1328「伴侣启动、退出、重连、切场次不产生旧房间播报；权限撤销停止相关功能」）
真值需外部条件（官方 SDK 认证 + 生产 composition root 平台宿主接线 + 真实启动/退出/端口冲突与网关），P01 保持 `blocked`；其 registry notes 此前只有一句
「官方 SDK/生产宿主未实现（D13）」。**D13 已交付的是平台事件准入**（`nai-kernel::platform` 的 `PlatformLink` 判「一个事件能不能进」），
本轮补的是此前**全库没有落点**的**桥接进程生命周期**。落 `crates/nai-kernel/src/bridge.rs`（只依赖 contracts，18 包与依赖方向不变，零新增依赖），
复用 `golden::Finding`。口径被钉死之处：**①** §27.1「桥接只做」四项落成**封闭集**，越界职责逐条指名（`duty_outside_bridge_scope`）。
**②** §1328 四类转换各有处置、**各清播报授权**、各写决策日志；未声明桥接职责时不存在转换，故条件化。
**③** 「不产生旧房间播报」判**两个面**——处置面 `transition_keeps_stale_broadcast` + 状态面 `stale_room_broadcast_permitted`
（授权绑定**房间与连接代次**，`may_broadcast` 是运行时判据）；状态面**不受门控**。
**④** §347 退出转待机（`exit_without_standby`）与重连不恢复旧自动权限，**都落在转换处置的声明上**（否决另设描述符级引擎状态）。
**⑤** §349 能力快照 `unknown` 取**最严格**（读作已授予即报出），「**只**关闭对应功能」判**两个方向**——欠关闭 `feature_active_without_capability`
与因能力变更过关闭 `feature_stopped_despite_capability`（后者带 `stopped_by_capability_change` 前置，避免误报用户主动关闭）。
**⑥** §119 平台中断**三态**（撤自动、保手工、保回放），条件化于 `bridge_lost`（Provider 等降级不欠此规则）。
**⑦** §347 **原文七类**情形（多次启动/端口占用/SDK 失联/消息重复/旧房间事件/时间漂移/权限撤销）各有处置与记录。
**⑧** §27.1/§1075 官方 SDK 只经固定路径与签名/nonce/令牌校验加载，条件化于「声明已核验」；无官方 SDK 时如实记
`UNVERIFIED_EXTERNAL_DEPENDENCY`、**不用 fake connector 冒充**（该错误码此前在 workspace 内从未被使用）；回调不同步等待 LLM 或磁盘。
**⑨** `readiness` 三态且**先取审计**；支点是三条**不受门控**的独立判据（陈旧房间授权、伪造替代、功能开关双向）。
`audit_bridge` 是描述符纯函数，**十九条**稳定标记逐条可构造。
实测：`tests/bridge.rs` 44 项通过；`cargo xtask check --registry` 通过；`cargo xtask check --profile portable` EXIT=0（数字见报告）。
见 [平台生命周期指南](platform-lifecycle.md)、[ADR 0037](adr/0037-platform-lifecycle-boundary.md) 与
[报告](reports/2026-10-10-w35-platform-lifecycle.md)。
未做边界：不含任何真实交付（伴侣进程/官方 SDK 加载/握手/连接/网关/推流均由外部提供）、不重复 `PlatformLink` 的事件准入判据、
不改 `platform.rs`/`session.rs`、不新增 xtask 命令与证据目录；P01 保持 `blocked`。

W36 真实 Provider 接入纪律与真实调用证据已实现/实测（ADR 0038）：真实凭据到位后风险从「机制不存在」变为「接入会污染仓库或把事实读错」，
本轮把纪律固化成**可执行、可检查**的形态而非写进文档靠自觉。落 **`xtask/src/secrets.rs`**（tool 层，无依赖限制）与 **`scripts/provider-smoke.mjs`**
（Node 22，零新增依赖），**`provider-core` 零改动**、18 包与依赖方向不变：**①** §30.1/§1469/S07 落成 `cargo xtask check --secrets`，
扫描域取 **git 会发布的内容**（`git ls-files --cached --others --exclude-standard`）——被忽略的本地 `.env` **不在**域（否则本机无法持有凭据），
而**运行期新建、尚未暂存**的文件**在**域（否则检查只能在错误几乎铸成之后才发现），**两条测试各钉一个方向**；按**前缀＋最小长度表**
（`sk-`/`wk-`/`pk-`/`rk-` 32、`ghp_`/`github_pat_` 30、`glpat-` 18、`xox[baprs]-` 20、`AKIA` 16、`AIza` 30、`Bearer` 32）匹配，
命中只报**文件/行号/前缀族**、**不回显匹配内容**；扫描器源码**不得自命中**（测试夹具运行期拼装）。**②** 接入**只是配置**：
两家真实端点都是 OpenAI 兼容，`Protocol::OpenAiCompatible` 已同时 `serves` 文本与语音，故 `Protocol` 枚举、适配器集合与 `provider-core` **全部零改动**，
只新增一份 `ProviderProfile`。**③** 缺凭据 **= `CAPABILITY_NOT_READY`** 非零退出、打印缺失**变量名**、**不写出**任何证据或音频，
**绝不回退** `RehearsalTextGenerator`/`RehearsalSpeechSynthesizer`（§30.1 点名「用固定素材冒充」，D5）。**④** **可用性是账户状态**（F2）：
同端点逐模型记录，模型甲 `200`、模型乙 `403 insufficient_user_quota`（报文余量 `＄-0.000260`）、模型丙 `503 model_not_found`（渠道缺失记作**渠道事实**、
**不是**凭据无效），结论**只覆盖被测模型**（D6）。**⑤** 证据**只含事实、连凭据前缀都不含**：主机名/路径/方法/协议名/凭据**方案名**/状态码/网关错误码/
用量字段名/字节数/media type，**不记**请求头值、请求行原文与凭据片段（D7）。**⑥** 音频证据是**真实字节**，字节数取自响应体、media type 取自响应头，
空体/错误报文判为**未产出证据**（D8）。**⑦** 契约差异**以实测为准**（F3：音色裸名 `alex` 被 `400`＋`20047 Invalid voice.` 拒，端点要求的
`model:voice` 完整形式返回 `audio/mpeg`），**不静默归一化、不重试掩饰**，4xx 连同错误码如实记录且**不**读作「端点不可用」（D9）。
**⑧** 主机差异是**环境事实**（F4：本机对文本端点报 `CRYPT_E_REVOCATION_OFFLINE`，对语音端点不报），记为**主机**注记、**不**读作端点事实（D10）。
**⑨** **冒烟不是验收**（D11）：连通成功**只**新增连通性事实，**不改** B01/O01 登记状态。实测：`check --secrets` 全部待发布文件**零命中**；
`cargo test -p nai-xtask --lib` **35 项**通过；两条真实链路经**本栈**（`ProviderProfile → ProviderClient → 适配器 → 预算网关`）走通
（文本 `chunks=2 chars=2 terminal_chunk=true`；语音 `chunks=33` 且落真实音频字节；**本轮实测基于 `agnes-3.0-flash`**，
W37 修正适配器角色并改用 `agnes-2.5-flash` 后证据已重生成）；`check --registry` 通过；`check-deps` 18 包；
`cargo xtask check --profile portable` EXIT=0（数字见报告）。见 [接入指南](provider-live.md)、[ADR 0038](adr/0038-live-provider-evidence-boundary.md) 与
[报告](reports/2026-10-10-w36-live-provider-evidence.md)。未做边界：不挑选供应商、不保存凭据、不替账户充值；**不覆盖未知前缀的令牌**（不得据此宣称「仓库无任何密钥」）；
日志/诊断包/崩溃转储扫描仍未建（S07 保持 `implemented`）；不新增证据目录约定（§30.1 未为真实 Provider 证据指定目录）；
B01 保持 `blocked`（真实模型可用是**必要前提而非达标**）、O01 保持 `pending`（演练仍需人工）。

W37 文本请求的轮次呈现已实现/实测（ADR 0039）：W36 用真实凭据跑两条冒烟时，**经本栈**的文本链路在 `agnes-2.5-flash` 上被
`400 No user query found in messages` 拒绝。根因在**我们自己的适配器**——`permitted_context` 这个字段，Anthropic 适配器作为
`role: "user"` 发出（有注释说明理由），**OpenAI 适配器却作为 `role: "system"` 发出**，**同一语义字段两个相反角色**。W19 把该差异
当作「实测到的供应商差异」用测试钉住并写进对照表，但**记录差异不等于判断对错**；真实网关给出裁决（同一网关同一请求体，
`agnes-3.0-flash` 200、`agnes-2.5-flash` 400）⇒ **system-only 不是普遍合法形状**。本轮把 `openai.rs` 的 `messages[0].role`
由 `system` 改为 `user`（与 Anthropic 一致），并**把性质写进规格**（`api-provider-transport` 新增需求「permitted context 以恰好一条
user 轮呈现」，2 场景）而不只是改一行。**否决**「system+user 两条」（适配器 MUST NOT 自拟提示文本 = 发明内容）、**否决**「角色可配置」
（角色是最小合法形状而非供应商差异；做成配置就是把「哪种角色对」变成可配置的正确性）。**第二种问题**：修好角色后本栈冒烟返回
`chunks=1 chars=0`——链路通了却**没有可见输出**。实测根因是**推理模型与 token 上限的交互**（同一端点：`max_tokens=32` ⇒ 可见
`content` 为空、`reasoning_content` 67 字符、`finish_reason=length`；`max_tokens=256` ⇒ `"\n\n收到"`、542 字符、`stop`）：模型先流
`reasoning_content`（思考）再流可见 `content`，上限只够思考时冒烟会在**每项检查都通过**时报出**空心成功**。故两处冒烟的
`max_tokens` 由 32 提到 **256**（附注释说明理由），**不**把「可见输出为空」做成失败判据（那是参数与模型的交互，不是连通性故障）。
**第三种修正**：`sse_delta_keys` 原取**首帧**，推理模型的 `reasoning_content` 帧完全不被记录 ⇒ 改为记**所有增量帧键的并集**
（普通模型 `["content","role"]`、推理模型 `["content","reasoning_content","role"]`）。契约与共享组件**不变**（`Protocol`/`ProviderProfile`/
`ProviderClient`/SSE 解码/用量映射/预算接线），零新增依赖，18 包与依赖方向不变。勘误：`docs/provider.md` 对照表与 W19/W36 报告已加注记。
实测：`cargo test -p nai-provider-core --offline` **36 项**通过（lib 18 + provider 10 + substitution 8）；两处冒烟文本链路
由 400 变为 **200 且有可见输出**（本栈 `chunks=3 chars=4 terminal_chunk=true`）；`check --secrets` 680 文件零命中；`check --registry` 通过；
`check-deps` 18 包；portable 门控 EXIT=0（数字见报告）；前端 tsc×2 + `vite build` + desktop 5 项测试通过。
见 [ADR 0039](adr/0039-provider-message-turn.md) 与 [报告](reports/2026-10-10-w37-provider-message-turn.md)。
未做边界：不改 Anthropic 适配器、不改其余协议路径与用量字段名、不引入角色配置开关；B01 保持 `blocked`、O01 保持 `pending`（冒烟不是验收）。

W38 桌面审批面与 §30.1 的 UI 层已实现/实测：W09 交付了审批 **API** 与存储原子日志，但**没有界面**，且设计 §30.1 为 UI 层指定的
`tests/ui` 目录在仓库里**从未存在过**。本轮把两者都补上，并在摸清事实时撞到**两条硬约束**。**F1（未满足的验收）**：设计 §662（O02）与
§425（T-14）要求「审批按钮显示最终文本」，本栈做不到——`utterances` 表只保存 `text_hash`（`migrations/sqlite/0001-foundation.sql:10`），
审批列表接口也只返回哈希/元信息引用/期限/证据计数（`crates/nai-control-api/src/lib.rs:540`；`schemas/openapi/control.yaml:84-97`、
`ResourceView`/`ResourceItem` :279-299），载荷里**没有文本字段**。做法是界面**如实说**（`FINAL_TEXT_GAP` 写明「本载荷不含最终文本、
身份为候选哈希」并直接指向 §662），**不**把哈希当文本展示、**不**为此临时发明字段；补齐需存储侧保存可展示文本并同步契约，**不在本轮范围**，
已写进 O02 notes 的未满足项。**F2（时效）**：候选的有效性绑定 TTL 与会话代次（`crates/nai-storage/src/store.rs:731` 的 `list_pending_approvals`
在 SQL 里就按 `u.generation_epoch=?3` 与 `u.expires_at_ms>?5` 过滤），故「界面还显示着、但已经不该批」是正常会发生的事 ⇒ 动作前**复核新鲜度**
（`approvalFreshness` 比较面板载入时的快照与动作前的实时快照：会话换代/已不在最新队列/无有效期/已过期 ⇒ **不发请求**并给具名理由与下一步）。
决策 D1–D8：界面侧复核而非信任快照、批准二次确认而拒绝单步（批准是高危方向）、看不见文本就如实说、UI 层放 §30.1 **指定**的 `tests/ui`
且**不引入 DOM 库**、未实现的断言登记并点名前置、不改服务端与契约（Rust 侧**零改动**）、登记状态不变、零新增依赖。落
`apps/desktop/src/console.ts`（无 DOM 的可测逻辑：`approvalFreshness`/`nextApprovalStep`/`describeCommandResult`/`runApprovalDecision`/`UI_ASSERTIONS`）
与 `control.ts` 的 `approvals()`/`decideApproval()`（真实 `ApprovalCommand`：`candidate_hash` 取候选哈希、`hash_algorithm: sha256-canonical-v1`、
`seq` 单调、epoch/revision 取自真实视图、TTL 有界），界面为待审批面板 + 批准二次确认 + 拒绝。`tests/ui` **15 项**通过（11 项审批面：失效不发请求、
两步确认、命令字段逐字、假 ACK 不变成已批准且不重试、严格解析、控制 ACK 口径；4 项断言声明：恰为四条、状态确定、未实现点名前置）。
§30.1 四条里「模式切换条件」（缺 `POST /sessions/{id}/mode` 实现）与「升级与回滚提示」（缺 `nai-upgrade-core` 状态来源）登记为**未实现**并点名前置。
实测：`check --secrets` 689 文件零命中；`check --registry` 通过；`check-deps` 18 包；`check --profile portable` EXIT=0；两处 `tsc --noEmit` EXIT=0；
`vite build` 30 模块；desktop 5 项 + `test:ui` 15 项通过。见 [UI 层](ui.md)、[控制面指南](control.md) 与
[报告](reports/2026-10-10-w38-desktop-approval-surface.md)。未做边界：**不测渲染**（不引入 DOM 库 ⇒ 不构成浏览器/人工 UI 验收）；
`local_control` 未装配审批 backend（手工点开界面仍返回 `CAPABILITY_NOT_READY`）；真实候选来源/证据详情页/手机审核/生产 root 接线仍未建；
**O02 保持 `pending`**（界面出现不等于验收达标）、O05 未动。
（**计数勘误**：此前报告的「82 个测试目标」把 cargo 的 `Running ...nai-xtask.exe check --profile portable` 包装行多算了一个，
精确重数为 **81（64 Running + 17 Doc-tests）**；`675 passed / 0 failed` 不变。W36/W37 报告已加注记。）

W39 攻击者可控输入面的随机输入测试已实现/实测（S11 的「模糊」这一半）：S11 验收名是「IPC **模糊**与路径穿越」，
状态 `tested`，而同一行 notes 写着「**模糊测试待建**」，全仓库 `grep -ri fuzz` **零命中**——验收名里的一半没实现却被标成 `tested`，
属**登记与事实不一致**，比缺功能更危险。审计发现四个攻击者可控入口中**两个此前零测试**（`Envelope`/`CapabilityInvocation`/
`CancelRequest` 解码；`Handshake` 畸形 body），路径面只有 1 项手写用例，且「**撤销/期限先于内容解释**」的顺序不变式
此前只用**一个特定输入**钉过。本轮落 `crates/nai-plugin-hosts/tests/untrusted_input.rs`（**8 项**，**实现一行未改**、**零新增依赖**）：
断言**全域性与有界性**（任意字节 ⇒ `Ok` 或具名 `ErrorCode`、不 panic、不按输入无界分配；超长长度前缀在分配前拒；
取消/期限对**任意**输入都优先）与两条结构性质（随机 body 往返逐字节相同；**被拒的帧终止连接**，其后的合法帧不被继续服务）。
**非空洞性守卫**是关键：语料**结构化**构造危险形状并统计**实际命中**，计数为零即**测试失败**；守卫做过**反向自检**
（阈值调到不可能命中 ⇒ 两个测试确实失败并打印计数，随后恢复）。实测命中：帧流 `bodies=683/clean_eof=179/oversized=1982/truncated=1935`；
结构化 Envelope `invocation_decoded=1569/version_incompatible=601/invalid_argument=846/denied_or_absent=225/completed=185/cancel_acks=191`；
路径 `rejected=1927/accepted=121/traversal_rejected=651`。过程中 harness 逼出两处**真实语义**：**①** ACL 拒绝与能力缺失是
**result 级**错误——`dispatch` 把 `CapabilityResult{end:StreamError}` 写回对端后返回 `Ok(())`，故 `serve` 返回 `Ok` 不代表放行，
**只看返回值会把 225 次拒绝误计为成功**（harness 因此改为解析宿主写出的帧，并断言宿主只输出良构帧）；**②** 空 payload 是**合法**的
`CancelRequest`（protobuf 默认值），「看起来是垃圾」的帧会走到取消路径并收到 `CancelAck`。**口径**：这不是覆盖率导向模糊测试
（无 cargo-fuzz/libFuzzer、无 nightly、无独立语料目录），一律称「随机输入测试」；**阴性结果不是安全证明**——
本轮**未发现**缺陷，**不**据此宣称不存在缺陷；不新增仓库级证据目录（§30.1 未为模糊测试指定，per-crate `tests/` 是既有惯例）。
实测：`cargo test -p nai-plugin-hosts --offline` 6+3+8 全通过（约 0.5s）；`check --secrets/--registry/check-deps/--profile portable` 全通过。
见 [报告](reports/2026-10-11-w39-ipc-untrusted-input.md) 与 [宿主/IPC 指南](hosts.md)。未做边界：不测传输层对端身份
（`SO_PEERCRED` 在钉住 rustc 上仍不稳定、Windows Named Pipe peer PID/AppContainer/Job Object 未实测，Blocked）；
随机语料计数**不**是分支覆盖证据。

本轮 `w40-golden-eval-runner` 已实现/实测（ADR 0040）：把 B01 达标链条上**仓库内可控的两段**补齐——参考答案判据与评估执行体。
题集修订升到 2，每题**必填** `expected`（`must_include` 至少一条、`must_exclude` 可选），判定是 kernel 纯函数 `judge_answer`
（归一化子串匹配、**否定式优先**、空判据返 `Unknown` 而非 `Correct`）；**修订 1 不做双读**——同时接受两版会让一份漏写 `expected` 的
旧题集读成「没有参考答案要求」，静默改变用例含义（与 ADR 0033 拒绝未知字段同一理由）。新增执行体
`xtask/examples/golden_eval.rs`（与 `live_provider_smoke.rs` 同一惯例：真实链路放 `examples/`、不进 portable）：复用门禁**自己的**读取器
（`read_case_set`/`case_set_files` 与审计共用 `parse_case_set`，故「读得进」与「门禁放行」是同一件事），真实 `TextGenerator` 逐题生成并用
`GoldenCase::answer_verdict` 判定；缺题集/结构不合规/缺凭据一律 `CAPABILITY_NOT_READY` 且**不发起任何调用**（凭据只报变量名），真实调用失败退出 2。
**只驱动生成侧**：检索召回、检索 P95 与行为类判据（澄清/转义、无副作用、取消）具名打印为未驱动且**不填零**，并明示「不是 B01 达标」——
**否决**「用答案文本猜 `outcome` 喂 `evaluate`」：那会造出字段齐全但含义失真的报告（行为类**假失败**、注入类**假通过**，本路径没有副作用通道故恒为空）。
实测：夹具 `tests/fixtures/rag-golden/example-min.json`（修订 2）8 例 → **8/8 judged / 0 correct**（占位问题与夹具参考答案不匹配，正确率无意义，
只证链路通）；临时探针 1 例 → **1/1 correct**（证明判定双向往返可用）。缺口从**四段降到两段**（①100 题题集内容、④真实知识库内容，均外部投入），但**两段的充分性不同**：①到位即让门禁放行并出生成侧
`answer_accuracy`（零代码改动）；④到位**本身不产生**检索侧结论——未驱动项是**常量**（`golden_eval.rs` 的 `UNDRIVEN`，无条件打印），
检索侧与行为类判据要出数**仍需扩展执行体或另接采样器**。零新增包（仍 18），真实接线仅 `[dev-dependencies]` 故 portable 覆盖与耗时不变。
见 [报告](reports/2026-10-11-w40-golden-eval-runner.md)、[黄金集指南](golden-set.md) 与 [ADR 0040](adr/0040-golden-eval-runner-boundary.md)。

本轮 `w41-frontend-gate-profile` 已实现/实测（[ADR 0041](adr/0041-engineering-profile-frontend-boundary.md)）：`engineering-foundation` 规格从 D01 起就要求
「workspace 编译、测试和**前端检查**可执行」，但任务工具里没有这个入口——`check --profile portable` 六步全在 Rust 侧，前端一行都没有。
前端检查一直存在（两个前端包各自的 `typecheck`/`build`、桌面包 `test`、根 `test:ui`），却**从未被门控覆盖**：历次记录都把它们与 portable
**并列**写成人工结果，并列本身就说明「有人记得才有一次」。故缺口的准确性质是「前端检查**没有门控入口**」——portable 跑绿不能排除前端已破。
新增 **`cargo xtask check --profile full` = `portable` 全部步骤 + 前端门控**；`portable` 语义与历史口径不变（它的名字承诺「只要 Rust 工具链就能跑」），
两种 profile 共用 `engineering_checks`，故「full 包含 portable 全部步骤」是代码结构事实而非需同步的清单。`xtask/src/frontend.rs` 只管何时跑与失败怎么报；
`scripts/frontend-gate.mjs` 是「前端怎么跑」的单一真源：命令取自各包 `package.json` 的 `scripts`，只把可执行名解析成真实入口（已知仅 `node`/`tsc`/`vite`），
且一律经**当前 node** 运行其 JS 入口——npm 的 `.bin` 垫片是无扩展名的 POSIX 脚本，Windows 上不可执行。不认识的可执行与未实现的 shell 语法一律具名拒绝，
glob 自行展开且**空匹配即失败**；无 `node`/依赖不可解析/某步非零分别以 `FRONTEND_TOOLCHAIN_MISSING`/`FRONTEND_DEPS_MISSING`/`FRONTEND_STEP_FAILED` 具名失败，**绝不静默跳过**。
实测：`check --profile full` **EXIT=0**，前端六步全过（`vite v7.1.9` 30 modules、desktop `1..5`、`test:ui` `1..15`），Rust 侧 82 个测试目标、**695 passed / 0 failed**（较 W40 +1）。
三条非空洞自检（注入类型错误 / 未知可执行 / 未实现 shell 语法）均按预期失败并随后还原。
见 [报告](reports/2026-10-11-w41-frontend-gate-profile.md)。

本轮 `w42-ci-complete-profile` 把上述门控**接进流水线**（W41 有意留下的「另行决定」）：CI 改前只有 `portable`（Linux）/
`windows-local`（Windows）两条 profile 分支，加两平台各一次的根 `pnpm typecheck`/`build`，**不含** `test:ui`、`frontend-gate`
或 `profile full`——桌面包单测（5 项）与 `tests/ui`（15 项）因此**在 CI 中从不运行**。本轮两个 job **统一 `check --profile full`**
并删除被其逐包覆盖的两步根命令（保留等于让同一检查存在第二处定义）；`windows-local` 在工具中保留、CI 不再用它
（在 Windows runner 上 `full` 是它的严格超集）。规格新增两条需求：CI SHALL 执行完整工程 profile；CI MUST NOT 在 profile
之外另定义前端命令。验证：Node **解析 YAML** 的结构断言 **13/13**；本机 `check --profile full` **EXIT=0**（82 目标 / 695 passed，
与 W41 一致、零源码改动）；`validate --all --strict` **37 项**。**观测（原写「未经观测」，同日复核订正）**：仓库是 public，Actions 结果可**匿名**读（`api.github.com`），
且 `on: push` 使每次 push 自动触发——本次 run `38099556545` **两 job 全绿**（含第 10 步 `check --profile full`，ubuntu 与 windows），
故流水线**已实证**而非「未经观测」。但同次核对发现 ubuntu 侧 `Portable foundation` 步**长期间歇失败**
（近 30 次 run 中 13 次为该单点失败、同 run 的 windows 侧均通过，且同一代码在不同提交上时绿时红 ⇒ 非确定性），
定位需 admin 权限下的 job 日志。见 [报告](reports/2026-10-11-w42-ci-complete-profile.md) 的**勘误**段。

本轮 `w43-ci-failure-annotation` 补上「注释位可读、内容是空的」那一段：annotations API 匿名可读却只有
`Process completed with exit code 1.`，而日志端点需 admin（403）⇒ 间歇失败只能定位到步级。门控步改
`shell: bash` + **`set -o pipefail`** + `tee`，其后加 `if: failure()` + `continue-on-error: true` 的诊断步跑
`scripts/ci-diagnose.mjs`（信号行优先 + 尾部兜底，逐行转成 `::error::`；日志缺失/为空不输出注释）。
**`set -o pipefail` 是必需的而非风格问题**——`cmd | tee f` 的退出码恒 0，实测无它时失败路径 `EXIT=0`，
CI 会永远绿且看上去一切正常。端到端**两个方向**都实测：正常路径 run `38108824691` 两平台
`Complete[success]`+`Publish[skipped]`；失败路径（临时分支换成 `check --profile bogus`）run `38108847930`
两平台 `Complete[failure]`+`Publish[success]`，**匿名**读到 xtask 的具名拒绝信息（Windows 上另抓到 cargo 的
`error: process didn't exit successfully …`）⇒ 通道成立且两平台都成立；两平台门控步都 failure 反证
`pipefail` 在 Windows 的 Git Bash 下同样生效。probe 分支已删除；代价是仓库永久留下一个失败 run 记录。
**本轮只解决「查不到原因」，未解决那个间歇失败本身**。见 [报告](reports/2026-10-11-w43-ci-failure-annotation.md)。

W44 让这条通道**第一次真实使用**：W43 的勘误提交 `81ce88b` 触发 ubuntu 失败（run `38110014189`，第 11 步诊断步成功），
**匿名**读到 check-run `114383450000` 的 12 条注解，**首次拿到测试级结论**——`test halt_during_media_drill_prewarm_never_commits_a_frame ... FAILED`。
但 11 条里只有 1 条是信号（`thiserror` 编译行因**裸 `error` 子串**命中、一个**通过**的测试因名字含 `unimplemented` 命中并把上下文拖入、
信号稀少时被无关行填满配额），故 W44 修的是**摘要质量**：判据由「含不含某个词」改为**「有没有报告失败」**
（新增噪音类 `test <name> ... ok|ignored`、`error` 收紧为 `\berror(\[|:)`、选行以信号为中心且**绝不**填充、新增目标头前查），
并新增**截断自证**——本次采集到的日志**只有 11 行**而 job 跑了 **2 分 50 秒**、且无 `test result:` 汇总行，
现在这种形态会输出 `::warning::` 并给出总行数（**截断成因未定，如实登记**）。
同时**撤回一条历轮沿用的旁证**：失败的测试带 `#[cfg(target_os = "linux")]`（engine 6 个测试里 4 个如此，Windows 只跑 2 个），
故「本机 Windows 从未复现」是**结构性必然**而非非确定性证据（报告正文的判定依据是「同一份代码时红时绿」，不受影响）。见
[报告](reports/2026-10-11-w44-ci-diagnose-signal-to-noise.md)。

W48 **修掉**了 W44 定位到断言行的那条 ubuntu 间歇失败（`halt_during_media_drill_prewarm_never_commits_a_frame`）。
定性先说清：**engine 的拆除路径本来就是完整的**（`DrillGuard::tick` 在每个轮询点检查 graceful halt 与 epoch 撤销），
所以问题**不在**「engine 不会中止」，而在**测试没能保证 halt 真的先到**——`Engine::start` 返回后测试才写 halt 文件，
而 supervision 线程此时可能已把 drill 跑完并提交；断言「halt 先于提交 ⇒ 不得记录提交」里的那个**先后顺序是靠墙钟赌出来的**。
W48 **不放宽断言**，而是让前提成立：新增 Linux 专用夹具 `park_asset_on_fifo`（把首个 avatar 素材换成**无写端命名管道**，
render-worker 在 prewarm 按序读素材、`File::open` 即阻塞，于是它**不可能**走到提交），并在写 halt 前
`wait_for_worker_pid`（复用既有 `/proc` 扫描，`wait_for_keeper_pid` 抽成通用 `wait_for_supervised_pid`）确认
worker **确已进入 prewarm**——否则 halt 可能落在更早的 keeper 握手里，drill 根本到不了 prewarm，测试会**假通过**。
夹具同形（不带管道）在 `media_drill_produces_a_committed_frame_through_the_real_worker` 里确实提交过帧，
故它移除的是**时序赌博**，不是提交能力。**如实披露**：被修测试与夹具都是 `#[cfg(target_os = "linux")]`，本机（Windows）
**不编译**它们，故本机门控只能证明「未误伤可移植目标」，**成立与否以 CI 的 ubuntu job 结论为准**。见
[报告](reports/2026-10-11-w48-deterministic-prewarm-halt-drill.md)。

W49 收尾了 **O01 与 O05 中「外部依赖最少」的那一半**，并**不改两者的登记状态**（O02 的 W38 先例：逻辑/界面出现
不等于验收达标）。**O01** 的缺项原是「演示包未建」，此前全库没有任何落点（`preset`/`演示包` 两词在
`crates/`、`apps/`、`schemas/` 里一次都没出现过）；W49 把它落成**判定机制**——
`crates/nai-kernel/src/demo.rs`（与 O03 的 `monitoring.rs`、O04 的 `device.rs` 同层同形）把 §615 演示包五要素
（**授权的**演示形象/示例知识/示例场景/Provider 预设/一键连通测试与成本预估）与 §612 两条时间目标落成
`audit_demo_package`（**十六条**稳定标记）+ `DemoReadiness` 三态，要点是：**未声明即条件化**（尚未交付不是违规，
是 `Blocked`；声明了任一部分则其余成为欠项）、**「授权的」是要求而非形容词**（有形象而无授权引用是缺陷）、
**连通不等于达标**（常量桩与把冒烟当验收各报一条）、**未知成本须说明原因**（未知 ≠ 0）、
**时间戳早于安装就绪是不自洽**而非「跑得快」。`tests/demo.rs` 19 项，含「一组构造描述的审计并集**恰为**这十六条」
的并集断言；零新增依赖、零 xtask 命令与证据目录（§30.1 未为演示包指定目录）。**O05** 的缺项原是「成本显示未建」，
W49 补上呈现层 `apps/desktop/src/upgrade.ts`（零 DOM，与 `console.ts` 同形）：未知分项呈现为**原因**（绝不呈现为 0）、
部分和呈现为**下界+未知计数**并明说不是总额、载荷严格解析（十条具名拒绝）；`tests/ui` 34 项全通过。
**两者都保持 `pending`**：O01 的授权形象内容、示例知识与场景正文、一键连通真实接线与本机人工演练仍为**外部**；
O05 的控制面尚未暴露 `nai-upgrade-core` 的 plan 与成本来源（与 §30.1 第 4 条「升级与回滚提示」**同一缺失前置**），
故呈现层**未接入任何界面**，真实渲染与生产接线未做。见
[报告](reports/2026-10-11-w49-o01-o05-in-repo-closeout.md)、[docs/demo-package.md](demo-package.md)、[ADR 0044](adr/0044-demo-package-readiness-boundary.md)。

W50 把使用者提供的外部语料 **LiveChat** 接入为 B01 的**取材素材**（**不是**题集来源）。触发点是一个**口径缺口**：
§5.9 的三条**题集**来源未覆盖「外部语料取材」。故本轮**不改 §5.9**，而是定义**素材层**——语料供「贴近真实直播的
问题」（§284）的**措辞与语境**，**不**供产品知识库与每题的 `evidence`/`expected`，因而**不使 B01 达标**（保持 `blocked`）。
实测数据：**2,411,678 条**真实中文直播对话、346 主播（ACL 2023／MIT）；**安全摄取**（`.pk` 为 pickle，反序列化即
任意代码执行）——先经 **opcode 白名单**（`pickletools.genops`）再解析，8 个文件全通过；解压先校验成员路径防 zip-slip。
**候选提取**：从 1,440,191 条提取 **154,812 条**提问候选（带溯源），候选**不进仓库**、须**具名人工确认**才入
`tests/rag-golden`（复用 `promoted`+`confirmer`）。**一次被推翻的尝试**：按词自动分类 §5.9 类别假阳性极高
（「上麦/连麦」是正常直播功能），已**整段移除**——结论是该语料**只可靠覆盖「问题措辞」**，对非 `normal_answer`
类别基本不适用。**零仓库代码改动**（数据在仓库外）、零新依赖、零新命令与证据目录。见
[报告](reports/2026-10-11-w50-livechat-corpus-sourcing.md)、[证据](reports/evidence/livechat-corpus-provenance.md)。

W51 补齐 **O02** 的「审批显示最终文本」（§662/§425）在**逻辑面**的缺口。W09 交付审批 API、W38 交付桌面审批面，
但这条例验**一直未满足**——`utterances` 表只保存 `text_hash`（`migrations/sqlite/0001-foundation.sql:10`），
审批列表只返回哈希/元信息/期限/证据计数。本轮在**存储侧**承载：迁移 `0006-utterance-display-text.sql` 新增
`utterances.display_text`（`DEFAULT ''`，**只增不改**——`verify()` 逐文件 SHA-256，改 `0001` 会让既有库校验和漂移），
`record_candidate` 写入候选自身的 `display_text`，`list_pending_approvals`/`read_approval` 返回该列；
控制面载荷新增 `display_text`、契约 `ResourceItem` 增**可选**字段（可选**准确表达**「可能没有」，必填会让缺文本不可表示），
三份生成物随之重建；桌面 `console.ts` 的 `candidateText`/`approveConfirmPrompt` 显示文本并**点名身份为候选哈希**。
**口径要点**：**文本是只读呈现，身份始终是候选哈希**（命令也以哈希为准）；缺文本（`DEFAULT ''`，即早于 `0006` 的旧行）
**具名缺口**而非用空串冒充；`display_text` 在哈希覆盖范围内但存储只留哈希与文本两列、**无法**由文本重算哈希本地核对
⇒ **不声称「文本已被哈希校验」**，文本被篡改不会让审批绑定到另一候选、但**可能误导操作员**（**剩余风险**，ADR 0045）。
**O02 保持 `pending`**（真实候选来源/桌面渲染/生产 root 接线/手机审核未接）；**本机门控**因同步子进程创建被阻断而
跑不了契约生成，改用**同一生成逻辑 + 临时异步 shim + 逐字节比对**（脚本跑完**已还原**，`git diff` 为空）。见
[报告](reports/2026-10-11-w51-approval-final-text.md)、[ADR 0045](adr/0045-approval-display-text-boundary.md)。

W52 补上「开放兼容」的地基，并闭掉一条**门控盲区**。**目录**：`schemas/catalog/capabilities.json` 引入阶段字段
（`frozen` **27 条** / `draft` **6 条**——§37.4 的 `data.query@1`、`data.subscribe@1`、`device.sense@1`、
`device.control@1`、`asr.transcribe@1`、`market.catalog@1`），生成器**只为 frozen 生成消费者代码**
（draft 另列 `DRAFT_CAPABILITY_IDS`；draft 一旦声明请求/响应/流/会话作用域，JSON Schema 与 Rust **两侧都报错**）；
**门控**：注册表新增**契约可解析**校验（`market.catalog@1` 这类悬空引用必被**指名**报错，非能力标签须进
极小且附理由的白名单），并把**不依赖 protoc** 的静态契约 schema 校验并入 `check --profile portable|full`
（依赖编译描述符的拆到 `tests/contracts/descriptor.test.mjs`）。**同时更正一处结论**：W51 的 CI 实为
`failure`（ubuntu 与 windows 两平台同红在步骤 19），根因是 `backup.schema.json` 的版本常量改了而测试样本未同步，
且该测试**不在**本机门控内——**本机绿、CI 红**（详见 W51 报告勘误段与 [W52 报告](reports/2026-10-11-w52-open-contract-catalog.md)）。

W53 补上 **A03「新增连接器不改内核」的实物落点**。此前该命题**没有主语**：`plugins/` 下没有任何平台连接器，
`apps/` 下也没有 `platform-bridge`——判定规则（`bridge.rs` 的 `fake_connector_claimed_as_real_capability`）
在，但**没有被判定的对象**；`xtask/src/deps.rs` 的单测夹具甚至已经叫 `plugins/platform-manual`，
结构是照着「有一个平台连接器」设计的。**交付**：接缝落 `nai-plugin-sdk::connector`（层 `sdk`，只依赖 contracts；
内核不得依赖插件，故接缝必须在内核之外），新建 **`plugins/platform-unavailable`**（层 `plugin`，workspace 成员
**18 → 19**）登记**快手**与**视频号**两个**显式 Unavailable** 实例（§9.4 同目录、`platform_id` 互异）。
**可用性是声明的一部分**：`Verified` 必须给出所依据的官方接口修订号（空值即拒），`Unavailable` 的 `reason` 取自
**封闭五值**。**§27.1 的四项职责做成提供的公开方法**，先过 `require_available()` 再交给 `*_impl` 钩子
⇒ 不可用连接器**不可能**从任何职责返回成功，「返回 Ok 但什么都没做」在接缝里**没有表示**；失败统一是
`CAPABILITY_NOT_READY` + `details["reason"] = "UNVERIFIED_EXTERNAL_DEPENDENCY"`（§27.1 原文术语，
与 `bridge.rs` 同名）。**准入说明**覆盖 §13.1 五项 + §9.3 四项，缺项**按名拒绝**。**「不放伪造 SDK」是结构事实**：
该包只依赖 `nai-contracts` 与 `nai-plugin-sdk`，且 `tests/unavailable.rs` **读该包自身的 `Cargo.toml`**
做白名单与 SDK 形态断言（含「注入一个 vendor 依赖必须被抓到」的自检）。**A03 的两个方向现在都由 `check-deps` 强制**：
既禁「内核依赖连接器」，也**新增禁「平台连接器依赖内核」**（`plugins/platform-*` → kernel）。**未升级**：真实官方接口、
调试版伴侣 PoC 与平台准入决定（§9.3）仍是外部真值，两个平台一律如实记 `Unavailable { NoOfficialInterface }`，
不宣称可上线，**A03 保持 `implemented`、P01 保持 `blocked`**。见
[W53 报告](reports/2026-10-11-w53-explicit-unavailable-connector.md)、[平台指南](platform.md)。

W54 裁决 **桌面壳形态与 Tauri 边界**（用户五项决策的第 1 项）。**缺口性质**：形状**早已定了**
（§1248 明文 Tauri 2 + React + TS + Vite；§1260 产物含 `desktop-shell`），缺的**不是选型**而是**一条裁决**与
**可查的落点**——`docs/adr/` 的 44 篇里没有桌面壳形态这一条，`apps/desktop` 是**纯 Web**（无 `src-tauri/`），
而 §1151／§1259／§900／§1101 四组条款在全仓**零命中**，`tests/registry.yaml` 66 条里**没有**桌面壳条目。
**注意一条「不是缺口」的事实**：INV-18「内核不依赖 Tauri」**已由 `xtask/src/deps.rs` 强制**，本轮**不重复实现**。
**交付**：ADR 0046（形态 = Tauri 2；**壳只做四件事**——窗口与托盘生命周期／受保护 IPC 宿主侧／数据根解析／
sidecar 拉起与监督，业务语义 MUST NOT 进壳；**最小权限面「逐一相等」**且禁聚合权限集；CSP 无 `unsafe-eval`
与通配源、`connect-src` 含 `ipc:`；**受保护 IPC 为生产路径、loopback HTTP 为测试适配**；后台生命周期不绑界面、
不依赖 WebView 保活；sidecar 逻辑名不带三元组且须对应真实二进制包；**三形态共用边界**，差异只落在目标与分发）＋
`apps/desktop/src-tauri/{tauri.conf.json, capabilities/default.json, shell-policy.json}` ＋
`tests/ui/desktop-shell.test.mjs`（**15 项**，含非空洞守卫；经既有 `test:ui` 自动进入 `full` 门控，不改门控代码）。
**关键取舍**：**不引入真实 Tauri 依赖**——WebView2 导入库与网络会经构建链把**主机事实**混进门控结论
（ADR 0041 已裁过的禁忌），故 workspace 仍 **19 包**、**零新增依赖**、**Rust 侧零改动**。**未升级**：新增
**A12「桌面壳宿主边界」**（`pending`），缺失前置是真实依赖、可运行的壳体与打包/签名链。见
[W54 报告](reports/2026-10-11-w54-desktop-shell-boundary.md)、[ADR 0046](adr/0046-desktop-shell-form-and-tauri-boundary.md)、
[控制面指南](control.md)、[UI 层](ui.md)。

W55 把**平台**变成仓库的一等公民（用户五项决策的第 4 项：macOS 覆盖 Standard 与 Pro）。**缺口性质与前两项不同**：
W53／W54 都是「基线有明文、仓库零落点」，而这一项是**全新需求**——基线 V3.11 对 `macos`／`darwin`／`apple`
的命中数为 **0**（随基线订正重新实测：V3.9 亦为 0），registry 无任何平台维度条目 ⇒ 无判据、无验收、无目标三元组、无签名策略，故先做**可判定的一步**
而不是凭想象写 macOS 实现。**侦察到三处已存在却从未被登记的事实**：全仓平台条件编译 **23 文件／116 处**；
ADR 0017 已裁决帧槽为 **Linux tmpfs-file 工程演练后端**且「Windows／非 Linux 后端明确 `CapabilityNotReady`，
不改变 Windows 正式共享内存目标」；`data-root` 的 0700 权限、`path-containment` 的链接拒绝、
`process-supervision` 的退出状态走 `#[cfg(unix)]`——而 **`unix` 同时覆盖 macOS** ⇒ macOS 并非空白。
**核心判断：缺口是「缺登记」而不是「缺判定」**，这 116 处没有一处需要改代码。交付
`schemas/platform-matrix/platforms.json` ＋ `platforms.schema.json` ＋ `scripts/platform/matrix.mjs` ＋
`tests/platform/platform-matrix.test.mjs`（**22 项**，经 `engineering_checks` 自动进入 `portable`／`full`）＋
[平台能力矩阵](platform-matrix.md)。**三个设计要点**：理由码**从 `UnavailableReason::label()` 源码派生**
（不另立常量表）；**核心门控是「文件子集」**——全仓平台分支文件 MUST 是登记路径的子集，新增一处平台假设而不同步
矩阵即失败；**`bound_to` 一般化判据**使「抖音 SDK 是 Windows 原生目标」不必在校验里硬编码能力 id。
**macOS 两处硬约束**：抖音 SDK（§9.2／§687）与写实加速 CUDA／DirectML（§300，DirectML 为 Windows 专属）
均为 Windows 绑定 ⇒ 平台 SDK 在 macOS 上如实登记为 `explicit-unavailable(no_official_interface)`、
**不臆造等价路径**，且 macOS 档位内容须与 Windows 档位表（§14.1）**分别定义**。**未升级**：新增
**A13「平台能力矩阵与源码一致」**（`r1`／`implemented`）与 **A14「macOS 覆盖 Standard 与 Pro」**（`r2`／`pending`）；
**零 Rust 业务改动**、**零新增依赖**、**workspace 仍 19 包**。见
[W55 报告](reports/2026-10-11-w55-platform-boundary-matrix.md)。

W56 把「智能体 Harness 的工程化能力 + 开放互操作（MCP、A2A）」写进设计基线，产出
[V3.8 方案](直播数字人%20%2B%20智能体系统技术方案%20V3.8.md)，并由 [ADR 0047](adr/0047-design-baseline-v38.md)
升为唯一实现基线（V3.7 降为历史参考）。**这是本轮的边界型变更**：**零 harness 实现、零新契约名、
零能力目录改动、零既有 `status` 改动**，交付物是**边界、不变量与验收登记**。方法沿用 V3.6 → V3.7 的形状——
第四部分（§40–§48，**491 行**）**追加**在文档末尾，§1–§39 **一字不动**：实测仅 **8 行**改动（4 个 diff hunk，全部 1:1 行替换），
**1875 → 2366 行、行号一一对应**，既有 `§NNN` 引用解析结果不变。**缺口是实测的**：V3.7 全文 `Harness` 0、`A2A` 0、
`意图识别` 0、`工具调用` 1（§987 的 SSE 措辞「工具调用增量」）、`语义缓存` 3、`MCP` 4 ⇒ **有零件、无 harness**。
新增 **INV-27–INV-32**（装配可重建／记忆写入有门槛、读取有作用域／意图绝不构成授权／缓存命中不复制授权且
价格·库存·优惠·承诺禁入／外部返回按不可信数据且自称「只读·已批准」无效／每层失败须具名并按 §12.2 降级）。
**验收侧**：**H01–H18 就地登记**为 `pending`（注册表 69 → **87**），并在 `scripts/contracts/registry.mjs`
**实现**规格早已要求、却**从未实现**的**家族在册断言**（M/H 各 18 条逐号比对，缺号即失败并指名；
删 `H05`／整族删除／加 `H19`／删 `M18` 四种注入分别被抓到）——此前门控只查**已登记条目合法性**、**不查家族齐全**，
这正是 W46 那类缺口长期不可见的机制原因。工作项 **W56–W64**（V3.7 计划止于 W40，**W41–W44、W46–W55 已被实际执行轮次占用**——**W45 无任何记录**，V3.9 §56-C6 订正，
故不重排）。**明确不做**：本轮不新增静态门控（无实现可门控 ⇒ 只能是空洞门控）；三处阈值（意图置信度、缓存相似度、
上下文利用率）一律「待本场景回放实测」，**MUST NOT** 采用外部观察值。见
[W56 报告](reports/2026-10-11-w56-agent-harness-and-interop.md)、`openspec/changes/archive/2026-10-11-w56-agent-harness-and-interop/`。

W57 在 W56 开出的轨道上落下**第一个判定面**：记忆的**读写与遗忘**。产出 `crates/nai-kernel/src/evaluate/memory.rs`
的**只增不改**扩展（既有四个函数与 `MemoryPolicy` 一字未动）、`crates/nai-kernel/tests/memory.rs`（**21 项**，
新增第 **69** 个测试目标）、`docs/kernel.md` 的 W57 节与
[W57 报告](reports/2026-10-11-w57-memory-read-write-surface.md)。**缺口是实测的**：既有 `evaluate::memory` 是
V3.5 §23.5 的**子集**（`working_memory` 按 `played_ids` 过滤、`session_summary` 去重、`viewer_record_allowed` 默认关闭），
**没有「写入来源」这一维**——工具返回与模型草稿与正常内容不可区分；§42.3 的**读取路径完全不存在**；
§42.4 的删除链与 §42.6 的四项操作**零落点**。本轮补上：**写入（H03）**来源门槛（不可信来源一律不得写成事实或承诺，
**不按 `claim` 放行**；作用域/来源标识/时间是必填项；权威事实只落语义记忆且须带 §6 发布引用）；
**读取（H04）**固定链「作用域 → 时效 → 撤销 → 权限 → 近似顶替 → 配额」，**拒绝逐条具名**
（`refused` 报告哪一条、为什么，与「静默丢弃」可区分），超配额按「场次 > 工作 > 观众长期记忆」裁剪且**裁剪可见**
（`over_budget` 也是具名拒绝，同 §44 的「无静默截断」纪律）；**遗忘**四类触发共用删除链（先阻断读取、再异步清除；
宣称不得超过实际）；**四操作**只接受 `write`/`read`/`forget`/`scopes`。`MemoryRejection` 共 **23** 个具名拒绝，
测试断言「构造出的集合**恰为** `ALL`」并含顺序断言（同时越作用域又过期 ⇒ 报 `out_of_scope`）。**明确不做**：
**H03/H04 状态保持 `pending`**（判据是**运行时行为**，真实记忆子系统未建；沿用 A12／O01／O05 与 W32–W36 判定骨架轮先例）；
**不实现持久化存储**、不改契约与能力目录（`memory.access@1` 已 `frozen`，本轮是**冻结后语义补齐**）、零新增依赖、
workspace 仍 **19 包**；§42.5 跨会话边界本轮未覆盖。见
[W57 报告](reports/2026-10-11-w57-memory-read-write-surface.md)、`openspec/changes/archive/2026-10-11-w57-memory-read-write-surface/`。

W65 做的是**范围重排与升基线**，不是加能力。触发是一次外部审视（对 V3.8 的五维批评）与用户对它的反批评，
两份主张都被逐条取证核实（[裁定报告](reports/2026-10-11-v38-review-adjudication.md)）：**产品向批评成立**
（首版范围膨胀——收缩前 `r1` 56 + `slice_0` 10 = **66** 条；卖货能力排在扩展能力之后；版本只做加法，无「砍掉/延后/降级」栏），
**多项技术判断不成立**（`181.9` 全文 **0 命中**；§14.3 的「开播中只暂存」是升级语义；六进程里 `control-server`
标注为可选；§23.2 实测 **32** 项而非 44）。产出 [V3.9 方案](直播数字人%20%2B%20智能体系统技术方案%20V3.9.md)
（新增**第五部分 §49–§57**）与 [ADR 0048](adr/0048-design-baseline-v39.md)（V3.8 降为历史参考）。
**这是本仓库第一次在升基线时「就地订正」既有条款**——前两轮纯追加的前提是「无矛盾可订正」；本轮查出 **7 处**矛盾
（`A12–A14` 在基线正文零命中、`W45` 全仓无记录、两处「冻结 `memory.access@1`」被证伪、§47.6 的 W64 单行跨线、
§23.2 表数、`docs/control.md` 写死的 ADR 篇数、`spec-driven-delivery` 的 **V3.5 基线指针**），继续追加只会把矛盾登记第二遍。
V3.9 §56.2 因此确立一般规则：**活文档就地订正 / 历史记录保留原文 + 追加勘误段**，并给就地订正加硬约束——
**MUST 是 1:1 行替换**。实测：前 2366 行 **24 个 hunk / 42 行 / 全 1:1 / 零增删**（`a`、`d` 型 hunk 为 0），
**2366 → 2647 行**，⇒ `§NNN` 引用全部继续有效。规范订正 **C1–C9**，其中 **C6 实测「W41–W55」这条不实陈述散落在四个活文档**
（§47.6 编号说明、§48.6、`AGENTS.md`、本文件），四处一并订正。

**核心交付是机制，不是措辞**：新增**第六条发布线 `capability_pack`**，把 **29** 条（M01–M18、H05–H14、H16）
自 `r1`/`r2` 降为能力包，收缩后 `slice_0` **10** + `r1` **36** + `r2` **9** + `capability_pack` **29** + `r3` **1** +
`experimental` **2** = **87**（**只改归属，不加条目，不改任何 `status`**）；并在 `scripts/contracts/registry.mjs` 落**三向断言**
（集合恰为 29 条 / 无归属外 id 混入 / **无能力包 id 落在 `slice_0`/`r1`/`r2`**，即 **INV-33**），以「把 `M01` 提回 `r1`」、
「把 `H17` 标为能力包」、「清空能力包线」**三种注入**证其非空洞。**INV-33/INV-34 就是用户三条约束的可判定形式**：
轻量由**默认组合**定义而不由能力上限定义＝「降低运行维护成本」；降级是**排期**动作、不是**设计**动作＝「不降低扩展性和灵活性」；
能力包加装沿用**同一条**升级与迁移图、**MUST NOT** 有第二条安装路径＝「共用稳定内核并平滑升级」。
分界判据是一句可判定的问句：***「一个确定性的上下文装配函数能不能满足它？」*** 能 ⇒ 留在 R1；只有建独立子系统才能满足 ⇒ 能力包。
另引入**版本减法纪律**（每个版本的变化表 MUST 含**新增/砍掉/延后/降级**四栏且同权重评审），**本版砍掉的：无**。
其余：§52 平台准入三条命题互不替代、§53 基础讲品循环前移 R1（**不引入任何能力包**）、
§54 产品视角（画像/卖点翻译/「10 分钟」口径/讲品与业务指标）、§55 决策日志**限定宣称**（哈希链≠防篡改证明、
确定性回放与重调在线模型分开验收、允许混合投影；R07 线不变）。**明确不做**：不删任何能力、不整体移出第四部分、
不删 workspace 作用域、不删决策日志、不停止内核开发、不新增契约名（目录零漂移）、不改任何 `status`、不重排 W 编号。
**验证**：`cargo xtask check --profile full` **EXIT=0**，测试目标 **87（69 `Running` + 18 `Doc-tests`）**、
**761 passed / 0 failed**（**与 W57 完全相同**——本轮零 Rust 测试改动，数字不变即「未误改代码」的旁证）；
`check-deps` **19 包**；注册表输出串已为 V3.9。见
[W65 报告](reports/2026-10-11-w65-v39-scope-and-baseline.md)、`openspec/changes/archive/2026-10-11-w65-v39-scope-and-baseline/`。

W66 落 **W63（H15/H17）**——它是 V3.9 收缩后 R1 harness 轨道上**唯一完全未开始**的工作项（W56 交付 H01/H02、
W57 交付 H03/H04 的判定面）。触发是一次实测盘点：`grep -rn 'harness' crates/` 在判定逻辑上**零命中**，
即「这次调用有没有静默降级」今天只能靠人读代码回答。新增 `crates/nai-kernel/src/evaluate/harness.rs`：
五类观测在入日志前可判定（必需项齐备 + **扫值不扫字段名**的凭据扫描 + 观众原文脱敏与保留期），
六类失败各落到 §12.2 四级之一（首选级起沿序回退、静音待机兜底、错误码互异、恒可见），
`assert_no_free_form` 补上 INV-32 的后半段（降级后失去策略/人设约束 ⇒ 具名违规）。
**零新增依赖、零新增契约名、不新增第二个门控入口**。`tests/harness.rs` **24 项**，含四组非空洞守卫，
每组都用注入验证过确实会失败；其中「悄悄删掉 `crop_reason`」这条是本轮**补出来的缺口**——
在此之前 `required_fields()` 没有任何测试钉住 §47.1。**边界（如实）**：H15/H17 **仍 `pending`**，
本轮是判定面，追加进 `nai-storage` 哈希链与渲染进 `CapabilityView` 都属接线；故不宣称「已进决策日志」。见
[W66 报告](reports/2026-10-12-w66-harness-observability-and-degradation.md)、`openspec/changes/archive/2026-10-12-w66-harness-observability-and-degradation/`。

W67 落 **W64 的 R1 那一半（H18）**——V3.9 收缩后 R1 保留的 harness 基础纪律是 H01–H04、H15、H17、H18，
前六条已各有一个判定面（W56/W57/W66），**H18 是最后一条完全未开始的**。新增
`crates/nai-kernel/src/evaluate/ramp.rs`：四段爬坡（演练 → 影子 → 人工辅助 → 受监督自动）中
**受监督自动是唯一被门控的阶段**；晋升须同时过两条——§47.2 六类回归**声明受影响类别且全部通过、
且绑定当前 harness 修订**（修订变化 ⇒ `regression_stale`），以及启用记录**指名同一机制与目标阶段、
值内无凭据**（复用 `harness::CREDENTIAL_MARKERS`）。`RampRejection` 8 个具名拒绝，
`tests/ramp.rs` **13 项**含五组非空洞守卫，每组都用注入验证过确实会失败。
**照实登记的发现**：§5.9／§47.3 是四段，但契约 `SessionMode` 只有三个取值（**无 `Shadow`**），
且 §1.4／§17.3 把「影子模式」列在 **R2** ⇒ H18 的默认启用集合里有一个阶段在 R1 内**没有落点**；
`session_mode()` 对影子返回 `None` 并由测试钉死，**本轮不改基线文本**，作为待确认项交下一轮裁定。
**边界（如实）**：H18 **仍 `pending`**——按阶段真正启用机制属 runtime 接线，六类回归的执行体是
**H16（能力包）**，本轮只判「是否已记录为通过」。见
[W67 报告](reports/2026-10-12-w67-harness-ramp-gating.md)、`openspec/changes/archive/2026-10-12-w67-harness-ramp-gating/`。

W68 落 **§53 基础讲品循环**——它不是 harness 轨道，而是 V3.9 **自称「本版最重要的一条」**的那一项，
触发同样是一次实测：§53 把它写进 R1 的**定义句**（§14.1 档位矩阵、§56 的 R1 行、§2324 的定义段
「R1 = 单机、单会话、2D、LLM/TTS API、本地知识、**基础讲品循环**、…」），但 §48.5 的家族索引写「B01–B06」、
§57.3 的 R1 清单里**没有任何以它为主题的条目**，全仓检索「讲品／段落编排／插问／节目／讲解／商品／卖点／售后」
在 registry 的命中数**均为 0** ⇒ **门槛定义里有它、验收清单里没有它**。新增
`crates/nai-kernel/src/evaluate/selling.rs`（纯逻辑、零新增依赖、零新增契约名、只依赖 contracts）＋
能力规格 `basic-selling-loop`：**段落编排**（四段与顺序逐项照抄 §53；未定义段名、缺段**指名**、乱序各自具名；
判**序列**不判集合——排序后比较集合的实现会放行错序）、**插问后归位**（检查点只允许「所指段落＋已完成句」，
`carried_text` 非空即拒，该字段是为使违规**可构造**而设；恢复位置必须落在检查点所指段落）、
**段落级冷却与最小切换间隔**（两条**分开**判定，阈值由调用方给定、模块**不内建**——§48.7 待回放实测；
进入时刻须非降序，前置条件失败具名且区间规则不再评估）、**事实约束的行动提示**（§45.3 禁用域五类逐项写死；
「无绑定」与「引用非**当前有效版本**」分开具名——守卫样本取**同 object、不同 revision**）。
`PitchRejection` 10 个具名拒绝，`tests/selling.rs` **19 项**含五组非空洞守卫，每组都用注入验证过确实会失败。
**基线偏差（如实登记）**：新增 **B07** 后 §48.5 的「B | B01–B06」与 §57.3 的计数行「= 87（本版只改归属，不加条目）」
不再等于实际值；本轮**不改基线文本**（改基线是升基线轮次的事，且 MUST 是 1:1 行替换），偏差在报告与活文档登记，
留待下一轮升基线一并收录——与 W54 新增 A12、W55 新增 A13 的处置一致。**该偏差已在 W71 收录**：V3.10 §48.5 的家族索引为「B | B01–B07 | 第 16 章、53」、§57.3 的计数行为 `r1` **37** / 合计 **88**（§58.2 的 E1–E3）。
**边界（如实）**：B07 **`pending`**——交付的是判定面；段落内容与话术、TTS 时长、回放阈值属内容创作与运行时，
§5.7 的「恢复前重新校验产品、价格、活动、素材与授权」由守门与知识层执行。见
[W68 报告](reports/2026-10-12-w68-basic-selling-loop.md)、`openspec/changes/archive/2026-10-12-w68-basic-selling-loop/`。

W69 落 **H01/H02 上下文装配**——这两条是 W56 立轨道时的原定目标（§47.6 的 W56 行写的正是「上下文装配器」），
此后 W57／W66／W67 分别落下记忆读写面、harness 观测与逐层降级、harness 爬坡门控，**H01/H02 一直是
「有名称、有 registry 条目、无实现」**。触发点同样是一次核实：`harness.rs` 里 `Assembly` 出现十余次，
但**每处都是层名或字段名**（`ObservationLayer::Assembly`、`FailureLayer::Assembly`、
必需字段 `segment_budget`／`cropped_items`／`crop_reason`），**没有一处判定一次装配是否合法**
⇒ 我此前「R1 七条已全部有判定面」的说法**不成立**，本轮一并订正。另一处核实：`agent-harness` 能力**已有**
这两条需求 ⇒ 走 `MODIFIED`，而非新建能力。新增 `crates/nai-kernel/src/evaluate/assembly.rs`
（纯逻辑、零新增依赖、零新增契约名、只依赖 contracts）：**九段固定顺序**（逐项照抄 §41.1；判**序列**不判集合；
未定义段名与乱序各自具名；**不短路**——缺段与乱序可同时报出）、**不可裁段 1–3**（缺失即拒且**按名列出**缺哪些，
序号由 `UNCROPPABLE_COUNT` 派生而非另写清单）、**裁剪只从后段**（被裁的可裁段须构成**后缀**——「证据被裁、
而更靠后的技能与播完句完好」不可能由倒序行走产生；裁剪须同时记录被裁项与原因）、**分段预算**（token／字符／条数
**三维**、互不替代，超限报出**是哪一维**，不可裁段须有 floor；阈值由调用方给、模块**不内建**——§48.7 禁止采外部观察值）、
**片段标注**（七类来源逐项照抄；「观众文本／检索片段／工具返回／外部智能体返回一律标为数据」四类由
`must_be_data()` 表达，另三类 §41.3 无此约束故**不判**；作用域**必填**、时效「如适用」故**不判**；
`Trust` **不是** `Option`，使「缺标注」在类型上不可表达）、**可重建**（`rebuild_assembly` 只消费决策日志、
按**日志自身顺序**排出被引用片段再与记录比较——按记录顺序排序会让该断言恒真；「根本没记」与「记了但正文没落盘」
**分开具名**；明文凭据复用 harness 的 INV-11 标记表，不建第二张）。`AssemblyRejection` **14** 条、
`RebuildRejection` **6** 条，`tests/assembly.rs` **36 项**含两条「恰为 `ALL`」总账、逐项写死的基线表守卫
（九段／七类来源／不可裁序号／四类一律为数据）、跨模块守卫（装配记录字段 == harness 的 L1 必需字段表）
与**七组非空洞注入**（各自被抓住）。
**边界（如实）**：H01/H02 **保持 `pending`**——交付的是判定面；预算初值回放调优并记入 ADR、
装配记录追加进 `nai-storage` 哈希链、执行 §47.2 的六类回归（能力包 **H16**）均属 runtime 与证据生产侧。
**本轮不新增 registry 条目** ⇒ 不产生新的基线偏差（W68 登记的 B07 偏差仍未收录——**已在 W71 收录**，见 V3.10 §58.2 的 E1–E3）。见
[W69 报告](reports/2026-10-12-w69-context-assembly.md)、`openspec/changes/archive/2026-10-12-w69-context-assembly/`。

W70 **不落新功能线**，而是处理 W69 收尾时登记的两族 CI 红——它们**不属于任何功能线**，但每一轮 push 都在削弱
「推送可信」本身，故排在一切新功能线之前。核实后这两族**不是同一类模糊的「不稳」，而是两个可机械证明的缺陷**，
其中一个**是安全缺陷**（W48 报告 §5 第 2 条早已把这件事留给单独一轮：「Windows 侧 `nai-runtime` 的时序脆弱未修…需单独一轮」）：

- **缺口一（安全）**：`ControlApi` 与装配根共享同一个 `Arc<Mutex<Session>>`，两侧都 fail-fast 取锁；
  `DrillGuard::tick` **每 5 ms** 调 `live_epoch()`，旧实现以 `?` 上抛取锁错误 ⇒ 一次**微秒级、会自清除**的竞争
  被当成**故障** ⇒ 闭包返回 `Err` ⇒ **`supervise` 结束监督循环** ⇒ 此后 keeper 被杀**再也不被检测与撤权**。
  `Session::revoke` 自身只剩 `actor_allowed`（本场景恒 `true`）⇒「撤权被跳过」**只有取锁一条机械通道**，
  链条因此是唯一可能的原因。修法 = **一个预算一份定义**：撤权/故障处置用 `SESSION_REVOKE_BUDGET` = **250 ms** 有界重试，
  耗尽仍是**显式 `Conflict`**（**要么落地、要么被报告，绝不静默跳过**）；epoch 轮询用 `SESSION_POLL_BUDGET` = **5 ms**，
  耗尽返回 **`Ok(None)` = 「本 tick 未观测到」而非故障**；`live_epoch()` 签名变 `Result<Option<u64>>`
  （`Some` 正常／`None` 竞争／**`Err` 仅锁中毒**），把「没看到」与「出错了」在**类型上**分开。
- **缺口二（预算与工作量不匹配）**：`Store::open` 在**全新数据根**上跑**全链迁移**（`VERSION = 7`，7 个脚本，
  每段 `BEGIN IMMEDIATE`+`COMMIT`），连接以 **`synchronous=FULL`** 打开，却曾用**逐次调用**的 `SHORT_OPERATION` = 5 s
  ⇒ 慢盘上 `DEADLINE_EXCEEDED`。ADR 0004 的**上界是 30 s**、ADR 0038 称其为**安全层不变量**，同仓同类迁移工作一律 30 s
  ⇒ 新增 `BRINGUP_OPERATION` = **30 s**（`pub`，`apps/engine` 的 `--provision` 复用**同一常量**）；`SHORT_OPERATION` 保持 5 s；
  失败文案**指名步骤 + 已耗时**。

治理判据写进规格（可判定）：**宿主的瞬态条件（锁竞争、慢盘）MUST NOT 改变被测系统的结论。**
三个**被否决**的替代各给理由：把取锁一律改阻塞（把宿主竞争换成无限等待、控制面 `status` 会挂住）／
只在夹具里等（被修的是产品代码对瞬态条件的处理，不是调度假设）／`--test-threads=1`（是把断言**放宽**而不是**修**）。
**刻意的不改**：`apps/engine/src/pipeline.rs` 的两处 5 s 保持原样——它们在**已打开的 store** 上读、**不含迁移**，
这是判据的**结果**而非遗漏。测试全部落在**既有**目标内 ⇒ **不新增测试目标**（lib `2` + `tests/composition.rs` `12`，
此前 `0` + `9`）：3 条行为测试（**持锁 20 ms 期间** `control(Mute)` **仍返回 `1`**；持锁 30 ms 期间 `live_epoch()`
为 **`None` 而非 `Err`**；**正向前置**「撤权后 epoch 确实变化」）+ 2 条策略钉死，**持锁时序用 mpsc 握手**
（**不用 sleep 竞猜**），**五组非空洞注入**各自被抓住、源文件按**内容哈希**复原为 `IDENTICAL`。
**边界（如实）**：`engine.rs` 是 `#[cfg(target_os = "linux")]` ⇒ **本机 Windows 门控不能证明 Linux 侧修复**，以 CI 为准；
family 1 的链**从源码读出**、非从失败日志读出 ⇒ **不主张**已复现当时失败。
**本轮不新增 registry 条目** ⇒ 不产生新的基线偏差（W68 的 B07、W67 的「影子在 R1 无落点」仍待升基线轮次收录——**两项均已在 W71 收录**，见 V3.10 §58.2 的 E1–E4）。见
[W70 报告](reports/2026-10-12-w70-transient-host-conditions.md)、`openspec/changes/archive/2026-10-12-w70-transient-host-conditions/`。

W71 做的是**升基线（V3.10 订正版）**，不是加能力，也不是设计变更——它是**跨两轮的已登记偏差的收录**：
W68 在注册表新增 **B07**（`r1`）后，§48.5 的家族索引仍写「B | B01–B06」、§57.3 的计数行仍写「`r1` 36 … = **87**」；
W67 登记「§5.9／§47.3 的爬坡是**四段**（含影子），而 §1.4／§17.3 把影子列在 **R2**、`SessionMode` 只有三取值
⇒ **H18 的默认启用集合里有一个阶段在 R1 内没有落点**」。两处都已被**如实登记**、却都没被收进基线——
§56.2 明写「**纯追加 MUST NOT 被用来让矛盾长期存续**」，故本轮按 §56 规则**就地订正**而非追加。
**升版而非就地改 V3.9 的理由是先例**：`V3.9.md` 与 `V3.8.md` **各自只有一次提交**（即升基线那次），
W54 的 A12、W55 的 A13 也是在 **W65 升基线**时被收录——**每次基线变更生成新文件**，
被 ADR 批准的基线产物因此保持不可变（ADR 0048 的规模证据继续指向同一个 `V3.9.md`）。
产出 [V3.10 方案](直播数字人%20%2B%20智能体系统技术方案%20V3.10.md)（追加**第 58 章**）与 [ADR 0049](adr/0049-design-baseline-v310.md)。

**订正清单 E1–E5（14 行 1:1 行替换 + 追加 §58 共 66 行）**：E1 五处 R1 清单增补 **B07**（§1.4、§17.3、
§48.5 的 R1 汇总、§51.2、§57.3 的 R1 行）；E2 §48.5 的 B 行改「B | B01–B07 | 第 16 章、53」；
E3 §57.3 计数 `r1` 36 ⇒ **37**、合计 87 ⇒ **88**；E4 把「默认只在**演练、影子与人工辅助**下启用」改为
「默认只在**受监督自动以外的阶段**下启用」——**与阶段枚举解耦**，按 §5.9 爬坡中的**位置**判定；
影子在 R1 内**只是不存在**，MUST NOT 为对齐枚举而新增该阶段（§5.9 的四段定义不改，它描述**设计目标**）；
**代码侧一字未改**（`session_mode()` 早已对 `Shadow` 返回 `None`，并由测试钉死）；E5 把 §56.2 的「就地订正」对象写成**四情形**。
**契约证据**：整文件 **15 hunk = 14 个 `c` 型（全 1:1）+ 1 个 `a` 型（`2647a2648,2713`，尾部追加）+ 0 个 `d` 型**；
限定**前 2647 行**则**只有 14 个 `c` 型、零 `a`·`d`** ⇒ **行号一一对应，全部既有 `§NNN` 引用继续有效**；
规模 **2647 行 / 216,450 字节 ⇒ 2713 行 / 226,578 字节**。**88 条不变、归属不变、一条 `status` 未动**（H18 与 B07 仍 `pending`）。

**活文档同步按 E5 的四情形做**：声明「当前基线是哪一份」的位置更新（`openspec/specs/*` 的**基线声明**改为
**不写死版本号**，§56-C9 先例）；`§NNN` 的版本前缀**随基线更新**（W65 先例，**含轮次记录标题**）；
而**关于某一版的陈述**与**该版专属的版本章节**（§39／§48.1–48.2／§56／§57.1/§57.2/§57.4/§57.5）**保留原文**——
29 条能力包标记因此改写为 `【V3.10 §51.3（V3.9 收缩：自 rN 降为能力包）】`，否则会把 **V3.9 做的收缩记到 V3.10 头上**；
代码 doc-comment 前辍不改。改动前实测 **179 行 / 206 处**（口径见 W71 报告）：机械处理 **102 行** + 部分保留行 **19 处** + 顺带订正 **9 处**；
**改完做幸存者审计**（残留 **89 行 / 22 文件**，逐个交代去留），审计抓到 **1 处误留**
（`openspec/specs/platform-matrix/spec.md` 的基线声明是**当前指针**而非归属）。
**顺带订正**：W68 把计数行写作「**§57.4** 的计数行」，实测在 **§57.3**——同一条错引**散落四处活文档**（C6 教训重演）；
W68/W69/W70 段里「仍待升基线轮次收录」共**六处**加**闭环标记**（原文保留，只加标记）。
**明确不做**：不加能力、不改发布线归属、不改任何 `status`、不新增契约名（能力目录零漂移）、不重排 W 编号、
**不给 §16 的验收注册表增行**（插入行会使其后行号位移、破坏 `§NNN` 契约）、不改 `docs/reports/` 与 `openspec/changes/archive/`。
见 [W71 报告](reports/2026-10-12-w71-baseline-v310-errata.md)、`openspec/changes/archive/2026-10-12-w71-baseline-v310-errata/`。

W72 做的是**补门控断言**，不是升基线：**不改基线正文**（`… V3.10.md` 零改动）、**不改任何 `acceptance` 条目**、
**不改 Rust 行为**。它关闭的是 W71 报告里**如实登记的两处门控缺口**。
**断言形状是「对账」不是「相等」**——基线被 ADR 批准后**不可变**，实现轮次**没有权限**改 §57.3，
写死 `§57.3 == 注册表` 会让 W68 那样的合法新增**无路可走**（跳过门控，或为一条验收项开一次升基线轮次）：
**这不是严格，是死锁**。故写成 `在册 == 基线声明 ∪ baseline_deviations`，而**台账不是豁免**——
每条 MUST 给 id + 登记轮次 + 非空理由、MUST 对应一处**真实**差异（张冠李戴时两条都失败）、
且基线收录后不清空 MUST 按**陈旧条目**失败。⇒「已登记但尚未收录进基线」从一个**说法**变成**可判定**的状态。
**缺口①的裁定**：`admission-registry` 里「（当前为 M01–M18 与 H01–H18）」是**示例**不是枚举；
「基线已定义完整编号段」的取值 MUST 从 **§48.5 的家族索引逐行读出**（当前 **9** 族）——
`COMPLETE_FAMILIES`（M/H 各 18）**保留**，因为它挡的是「§48.5 自己被改小」，而新判据挡的是
「注册表少了 §48.5 声明的某一项」，且**只有后者覆盖 S/R/A/B/O/P/X**。
**核实中发现并订正的第三件事**：**W71 的 E5 订正没有传播到它自己的规格差量**——
`spec-driven-delivery` 的需求写着「版本归属引用（「V3.9 §51.3」）MUST NOT 随基线号变更」，
与 §56.2 情形②、也与 W71 **自己落地的 29 条能力包标记**直接相反；按载体分界处置：
`openspec/specs/`（活的主规范）**就地订正**为四情形，`docs/adr/` 的残留**追加勘误段**。
**非空洞**：定位按**章节号**（改措辞无影响、改号码必然失败）；「该节找不到」与「设计漂移」**分开具名**；
用例锚点 `replaceOnce` **恰好命中一次**——它当场开火（`` `r1` **37** `` 命中 2 处，因为
**§58.5 逐字复述了同一条计数行**；**W71 已把这条断言用散文写在 §58.5**，本轮把它变成机器可读的）。
交付 `scripts/contracts/baseline.mjs` + `tests/registry.test.mjs`（**4 → 11** 用例，经 `engineering_checks`
自动进入 `portable` 与 `full`）+ `baseline_deviations` 台账（**当前为空**）+ [ADR 0050](adr/0050-baseline-registry-reconciliation.md)
+ 三份规格差量；**注入验证 21 组**。**明确不做**：不做「规格 vs 基线」的自动对账（四情形是**语义**规则，只能靠读）。
见 [W72 报告](reports/2026-10-12-w72-baseline-reconciliation-gate.md)、`openspec/changes/archive/2026-10-12-w72-baseline-reconciliation-gate/`。

W73 从 W72 遗留第 2 条（§56.2「紧接着」vs「跨轮次收录」未裁定）出发，**核实之后改了计划**：
核实一发现**三条既有规格要求以「schema 校验」为前提，而那句校验根本没跑**——
`schemas/tests/registry.schema.json` **不被任何执行体消费**（不在 `validation.mjs` 的清单、无 `include_str!`、无脚本读它），
而 `tests/registry.yaml` 的形状一直只由手工检查把关。实测把它喂给该 schema：**只报一处错**，
即 **W72 新增的 `baseline_deviations` 未被声明**，其余 88 条、六条发布线、映射段**全部通过**——
⇒ 该 schema 不是文档残留（它随 W65/W71 更新过说明），它只是**从未接电**；**一次合法的新增就把一个无人检查的契约变成了假契约**。
核实二：`schemas/` 下的孤儿**不止一个**（`tests/registry`、`rag-golden/case-set`），而「有没有人读它」**没有守卫**。
核实三：把三种历史实例的「出现 → 收录」逐条读出来（A12–A14 是 **W56 的活索引诞生即落后**、W65 收录；
爬坡 W67→W71；B07 W68→W71），**零跳过** ⇒「紧接着」应读作**不晚于下一次基线修订轮次**。
**裁定与交付**：[ADR 0051](adr/0051-registry-schema-wiring-and-ledger-lifetime.md)。
① 注册表**接电**（schema 补 `baseline_deviations`；`validation.mjs` 导出 `AJV_SOURCES` 并纳入注册表；
未知顶层键与未知字段一律拒绝）；② 形状层与语义层在**三处重叠常量**上 MUST 逐字一致（id 家族 pattern / 发布线枚举 / 状态枚举）；
③ 台账条目扩为 `{id, since_baseline, registered, carried_at?, reason}`，**不变式：`since_baseline` MUST 等于当前基线版本**
（跨版只有两种处置：收录或**显式结转**）⇒ 把台账的**长度**换成**寿命**；④ 新增 `schemas/` **消费守卫**
（每份 schema 要么被执行体消费、要么被**具名声明**并附理由；消费关系**从源码派生**，扫描只认代码文件、
且**去掉整行注释**以免守卫在危险方向上变瞎）。
**不改基线正文、不改任何 `acceptance`、不改 Rust、不新增 xtask 步骤**（两个 Node 测试文件都已在 `engineering_checks` 内）；
台账**仍为空**（W71 已全部收录）。见 [W73 报告](reports/2026-10-12-w73-registry-schema-and-ledger-lifetime.md)、
`openspec/changes/archive/2026-10-12-w73-registry-schema-and-ledger-lifetime/`。

W74 从 W73 遗留第 2 条（`generate.mjs` 的**模板路径**清单）出发，**核实之后改了计划**：
核实把 W73 消费守卫的**三条声称里的两条证伪**——①「三条派生来源各自都被行使」那句**只由 Ajv 清单独自满足**
（实测删掉路径字面量来源后仍 **13/13 绿**）；② 判据扫的是**工作区**而不是仓库，一个**未跟踪**的 `.mjs`
就能把一个真孤儿**洗绿**。另牵出③ `.yaml`/`.js` 不在扫描集、注释语言按后缀硬判（`.yml`/`.yaml` 各错一半，
两个缺陷**互相掩盖**）与④ `AJV_SOURCES`（12）与 `jsonSources`（10）**两份清单互不校验**。
并订正一处归因：本机 node 对 `git`/`process.execPath`/`cmd.exe`/`sh` **一律 `EBUSY`**
⇒ 是**宿主禁止 node 派生任何子进程**，不是「node 自旋 node」。
**裁定与交付**：[ADR 0052](adr/0052-consumption-guard-boundaries.md)。
① 扫描集**结构性**（跳所有 `.` 开头的目录 + 恰 4 条具名排除，**每条 MUST 被 `.gitignore` 忽略**）
＋「跳与不跳消费集合 MUST 相同」的无害性断言；② `CODE_EXTENSIONS` **由语言表派生**；
③ 来源收为**两条**并改用**独有覆盖**判据（Ajv 独有 5 份、Rust 独有 1 份），**移除零独有覆盖的路径字面量来源**；
④ `TS_GENERATED_SOURCES` **单一来源** + 生成面 ⊆ 校验面 + basename 互异 + **生成目录与清单双向相等**。
**不改基线正文、不改任何 schema、不改任何 `acceptance`、不改 Rust、不新增 xtask 步骤**；生成物**零漂移**。
见 [W74 报告](reports/2026-10-12-w74-consumption-guard-integrity.md)、
`openspec/changes/archive/2026-10-12-w74-consumption-guard-integrity/`。

W75 从 W74 §八遗留第 1 条（「彻底消除需要『仓库文件集』这个输入，而**取它需要派生 `git` 子进程（宿主禁止）**」）
出发，**核实之后改了计划**：核实把这条陈述**拆成两半**——①「node 派生 `git` 会 `EBUSY`」**成立**（不动）；
②「**因此取仓库文件集不可行**」**不成立**：`.git/index` 是 Git 的 DIRC 格式，**纯 JS 可读**
（实测 `magic=DIRC version=2 entries=922`、**完整解析 922/922**）⇒ **F2 有根除路径**。
同期钉住三者关系：工作区扫描集 **282**、索引里代码文件 **283**、【A】扫描到但不在索引 = **0**、
【B】在索引但不在扫描集 = **1**（dot 目录的 `.github/workflows/foundation.yml`）、【C】工作区 ∩ 索引 = **282**。
另牵出 **F6**：`codeFiles()` 的 `dir.replace(/^\.\//, '')` 对初始 `dir === '.'` 不生效 ⇒ **根目录文件路径带 `./`**、
子目录不带；当前无可观测影响，但**任何「与仓库路径集比较」的判据都会因此假阴性**——而本轮正是要做这个比较。
**裁定与交付**：[ADR 0053](adr/0053-repository-scoped-evidence.md)。
① **仓库文件集 = `.git/index` 的路径集**（新增 `scripts/contracts/git-index.mjs`，纯 JS，DIRC v2/v3/v4；
`.git` 为文件时读 `gitdir:` 指针）——**必须是「已跟踪」而不是「git 会发布的内容」**：后者
（`git ls-files --cached --others --exclude-standard`）**含未跟踪文件** ⇒ 那个伪造消费者也在集合里，**修不了 F2**；
② 新增断言「**消费证据的来源 MUST ⊆ 已跟踪路径集**」——约束**证据来源**而非整个扫描集，
故不打断「提交时才 `git add`」的闭环，且攻击面恰在此处；
③ 扫描集路径改为 **POSIX 相对路径**（修 F6，否则与索引路径不可比）；
④ **索引不可解析 MUST 失败**且说得清是哪一类（`missing`/`bad-magic`/`unsupported-version`/`truncated`/`corrupt`）。
**实测的一条更重要结论**：W74 之后 F2 **难以洗绿**，但挡住它的是一条**形状**断言（`exclusiveTo(RUST)` 的
具名钉死——孤儿的加入让独有集合多一员），**不是**关于**来源**的断言 ⇒ **那是副作用，不是设计**：
任何人**合法地**让一份新 schema 只被 Rust 消费，都会让那条钉死变红，而最顺手的处置就是**把它改松**
（V1c 放宽形状断言后 `repositoryErrors` **独立兜住**；V1b 两条都停用则 **17/17 全绿**）。⇒ **「碰巧挡住」不能算挡住。**
**不改基线正文、不改任何 schema、不改任何 `acceptance`、不改 Rust、不新增 xtask 步骤**（解析器**不是**测试文件
⇒ `engineering_checks` 零改动）；生成物**零漂移**。**订正既有陈述**：`AGENTS.md` 就地 1:1 订正，
`docs/adr/0052`（两处）与 W74 报告追加勘误段——并**区分同形不同义**（`AGENTS.md` 与本文件里另有 `git ls-files`
的用例，那是 `check --secrets` 的扫描域、在 **Rust** 里跑，**不受 node 约束，不改**）。
见 [W75 报告](reports/2026-10-12-w75-repository-scoped-evidence.md)、
`openspec/changes/archive/2026-10-12-w75-repository-scoped-evidence/`。

W76 从**「离方案设计和规划任务还有哪些未执行」**这个盘点问题出发：全仓核实后，主干线未达标项与外部阻塞项
都已登记在案，**唯一一类「有载体而无台账」的东西是基线的四章「待决策与待确认」**（§18.2、§39.7、§48.7、§57.5
——一条**累积链**，后一章沿用前一章全部）。去重后 **34 条**，分章新增数 §18.2 **10**、§39.7 **11**、§48.7 **10**、
§57.5 **3**。逐条核实后，**四条其实已被基线自身回答**：MCP `sampling` 可接受场景（§46.2 给了「默认禁用 + 三条件」）、
上下文利用率观测线（§41.4 判「本轮**不设**告警阈值」）、`a2a` 契约名是否设立（§46.5 给了「不新增」+ 三条理由）、
能力包打包粒度（§51.3 已是**三行独立包**）⇒ 它们的正确处置是**已答性核实并关闭**，不是「新裁定」——
与 W67 把「『通过 §47.2 的回归』是全六类还是相关类」核实为**不是偏差**同型。
**裁定与交付**（[ADR 0054](adr/0054-pending-decisions-ledger.md)）：
① 新增 `tests/pending-decisions.yaml`——34 条，每条有 `introduced_in`（首次出现处）、`also_in`（复述处）
与一个**封闭枚举的处置**；
② **五态处置每态对应一个必填字段**（`answered_by_baseline`→`basis`、`decidable_in_repo`→`recommendation`、
`needs_precondition`→`precondition`、`needs_external`→`closure`、`out_of_scope`→`note`）——把「这条有没有人管」
换成可判定的「**那个字段在不在**」；
③ **依据必须指回真实存在的章节**：台账里出现的每一个 `§NNN` MUST 在基线章节标题集合里（写 `§99` 立刻失败）；
④ **外部条件必须写成「取到什么算闭合」**（§52.1 的硬门槛就是「**可留存**的书面答复」——「待平台确认」与空注释没有区别）；
⑤ **前置必须落在真实存在的东西上**（registry 验收 id 或基线工作项 `WNN`）；
⑥ **覆盖性与分布逐章、逐类写死**（`CHAPTER_COUNTS` 10/11/10/3、`DISPOSITION_COUNTS` 4/5/4/20/1、总数 **34**）
——只校验总数对「内容被改小／**被改类别**」是瞎的（W66 教训；注入 F2/F3 分别实测）。
分布落地：`answered_by_baseline` **4**、`decidable_in_repo` **5**、`needs_precondition` **4**、
`needs_external` **20**、`out_of_scope` **1**。
**验证**：`node --test tests/registry.test.mjs` **19/19**（14 → 19）；**文件级注入三组逐项开火并还原**
（F1 依据指向不存在的 `§99`、F2 首次出现章被改、F3 处置越出封闭枚举），测试内另覆盖五态必填字段、
前置不存在、删条目、id 重复、陈旧基线五类。
**门控路径不变**（断言**并入既有测试文件** ⇒ `engineering_checks` 零改动）；**不改基线正文**
（§48.7/§57.5 是**版本专属陈述**，按 §56.2 情形③保留原文）、**不改任何 `acceptance`、不改 schema、不改 Rust、
不新增契约名**（§46.5）。
见 [W76 报告](reports/2026-10-12-w76-pending-decisions-ledger.md)、
`openspec/changes/archive/2026-10-12-w76-pending-decisions-ledger/`。

**W77 修的是「一份基础定义被放在了错误的位置」**：`crates/nai-control-api/src/tests.rs::seed_approval_store`
自造 `Operation::new(Duration::from_secs(10))` 去跑 `Store::open`（全新数据根 + 全链迁移，即 bring-up 工作量），
而 **W75 在 CI 上的失败正落在该文件 `:364`**。最直觉的修法（引 `nai_runtime::BRINGUP_OPERATION`）被
**依赖方向否掉**——`nai-runtime` **依赖** `nai-control-api`（`nai-runtime/Cargo.toml:17`），反向引用是**环**。
裁定（[ADR 0055](adr/0055-bringup-budget-single-home.md)）：定义点归属**工作类别的执行者**而非首个受害者 ⇒
`BRINGUP_OPERATION` **下移**到 `nai-storage`（`nai-runtime` 改 re-export，API 不变、`apps/engine` 零改动），
并提取 `Operation::CEILING` 使「取上界」从注释里的默契变成可判定的等式；`SHORT_OPERATION` 因**只有一个消费者**
而**上移被否**（为不存在的问题造公共定义就是假契约）。
**11 个复制位点（落在 9 个文件里）、本轮共改 14 个文件，其中只有 1 个是错的数值**，其余是「**正确的数值、错误的位置**」——
最强的证据是 `live_provider_smoke.rs` 与 `golden_eval.rs` 各有一个**私有 `const OPERATION_CEILING`**：
那正是 `composition.rs` 注释所禁止的 *"a second, drifting copy"* 的**活标本**。
判据 **7 组非空洞注入全部按预期开火**（Node 侧 5 + Rust 侧 2）；`tests/registry.test.mjs` **19 → 21**；
另注意 `portable` **不编译 examples** ⇒ 三个 example 的改动必须用
`cargo clippy -p nai-provider-core -p nai-xtask --all-targets` 自己点名。
**不改基线正文、不改任何数值与行为、不新增依赖边。**
见 [W77 报告](reports/2026-10-12-w77-bringup-budget-single-home.md)、
[ADR 0055](adr/0055-bringup-budget-single-home.md)、
`openspec/changes/archive/2026-10-12-w77-bringup-budget-single-home/`。

**W78 修的是「一句真话 ≠ 一条判据」**：W76 把「能力包的打包粒度」登记为**已答**
（依据 §51.3 的能力包清单），可核实后发现 **§51.3 的表格从未被任何断言读过**——
现有两条门控都只到**集合**层，而 `CAPABILITY_PACK_IDS` 本身是**手抄的镜像**（写得对，却无法证明仍对）。
⇒ 把 `M13–M18` 从「市场客户端」挪走、或把 `H16` 并进别的包，只要 §57.3 与常量不动，**全部断言照绿**
（W66 的「钉住的是条数还是内容」教训**第二次适用**）；而 §51.3 的八行说的是**每一个编号属于哪一个包**
——那是**划分**，集合层对划分是瞎的（`{M01–M12, M05–M08}` 的并集一模一样）。
裁定（[ADR 0056](adr/0056-capability-pack-granularity.md)）：判据来源改为 **§51.3 的表格原文**
（新增 `parseCapabilityPacks`，复用 `sectionTable` + `expandIds`）；**划分与并集并列**；
**分界判据 = 两侧都非空 + 互斥**（§51.3 表后「保留在 R1 的基础纪律」与包并集互补——
即「*一个确定性的上下文装配函数能不能满足它？*」的可判定形式，且**刻意不写死那个集合**，
因为两侧数据都来自正文、不需要手抄）；**表形状逐项写死**（写死的常量在这里是**断言**不是**镜像**）；
**三向一致**（`§51.3 ∪` == registry 的能力包行 == `CAPABILITY_PACK_IDS`）。
判据并入 `reconcile` 的第 ④ 区块 ⇒ 既有 `against()` 助手与全部既有用例**自动带上它**，
`engineering_checks` **零接线改动**；`tests/registry.test.mjs` **21 → 24**；
**9 组非空洞注入全部按预期开火且具名**（F1–F9）。
**不改基线正文、不改 `tests/registry.yaml`、不改任何 Rust、不新增依赖边。**
见 [W78 报告](reports/2026-10-12-w78-capability-pack-granularity.md)、
[ADR 0056](adr/0056-capability-pack-granularity.md)、
`openspec/changes/archive/2026-10-12-w78-capability-pack-granularity/`。

**W79 修的是「地基上的搜索域没有边界」**：W78 的规格**刻意不读 §51.2**，理由是「它是散文、无表，
而 `sectionTable` 取的是『标题之后第一张表』⇒ 对它调用会**静默取到 §51.3 的表**」——
这条限制**只靠文档与记性维持**，而 `sectionTable` 是**三个解析器（§48.5／§51.3／§57.3）共同的地基**。
实测（只用公开 API）：一段「§57.3 标题在、本节内无表、后面跟着 §57.9 的一张表」的文本会让
`parseReleaseLines` 返回 `found = true`、`errors = []`，把 §57.9 的行当成 §57.3 自己的行——
**成功与失败两种情形的返回值形状完全相同**。
裁定（[ADR 0057](adr/0057-section-boundary.md)）：搜索域封闭在 `[标题行, 下一个层级 ≤ 该标题的行)`；
**层级更深的标题不截断**（写成「遇标题即停」会把子标题误当节界，那是**假阳性**方向）；
三态**分开具名**（标题不存在 / 本节内无表 / 解析成功），**MUST NOT 回落到邻节的表**、
也 **MUST NOT** 用「解析出一张空表」代替；`sectionTable` 因此**导出**，使
「§51.2 本节内无表」这条**前提**从**记性**变成**会被检查的判据**（§57.5 作第二个样本：
它的下一节 `## 58` 恰好带着两张表，正是最容易借错的形状）。
`tests/registry.test.mjs` **24 → 27**；**F0 先证基线为绿，F1–F7 七组注入全部按预期开火且具名**
（F7 是**反向注入**：正确层级的 `####` 必须**仍然解析成功**，证边界没被收得过紧）——
**只验「会红」不够，还要验「不该红时不红」**。
门控 **EXIT=0（4m33s）、91 目标（73 `Running` + 18 `Doc-tests`）、860 passed / 0 failed**；
顺带以完整日志**订正** W77/W78 报告里「92 = 74 + 18」的一处多算（`74` 含 cargo 包装行，
权威口径 `^test result:` = 91；正确值 **91 = 73 + 18**，与 W71 一致，`passed` 不变）。
**不改基线正文、不改 `tests/registry.yaml`、不改任何 Rust、不新增依赖边。**

下一主线：能在 portable 落地的机制项已全部完成（含 B02、O03、P01 的判定骨架与 O04 的设备侧、W36 的真实链路接入纪律、W37 的线上形状修正、
W38 的桌面审批面/UI 层、W39 的攻击者可控输入面随机测试、W40 的 B01 判据+执行体、W41 的完整工程 profile（前端门控）与 W42 的 CI 接线、W49 的 O01 判定机制与 O05 呈现层、W52 的开放契约册与契约解析门控、W53 的显式 Unavailable 连接器与 A03 落点、W54 的桌面壳形态与 Tauri 边界裁决、W55 的平台能力矩阵与平台边界登记，S11 与 B01 的登记缺口均已补；**W56 另开一条轨道**——智能体 Harness 与开放互操作（W56–W64，H01–H18 全部 `pending` 未达标），W56 只交付边界与登记，**W57 已落下该轨道的第一个判定面**（记忆读写与遗忘：H03/H04 机制已交付、状态仍 `pending`），**W65 已完成范围重排与升基线**（R1 收缩为 Slice-0 10 条 + 36 条，M01–M18、H05–H14、H16 共 29 条降为 `capability_pack`；基线与登记均已为 V3.9）），
**W66 已落下第二个判定面**（harness 观测 H15 与逐层具名降级 H17；机制已交付、状态仍 `pending`），
**W67 已落下第三个判定面**（harness 爬坡门控 H18；机制已交付、状态仍 `pending`，并登记「影子在 R1 无落点」这一基线待确认项），
**W68 已落下产品侧的第一个判定面**（§53 基础讲品循环 → 新增 B07；机制已交付、状态仍 `pending`，并登记「基线 §48.5/§57.3 的家族范围与计数尚未收录 B07」这一偏差——**W71 已收录**，见 V3.10 §58.2 的 E1–E3），
**W69 已落下第四个判定面**（harness 上下文装配 H01/H02；机制已交付、状态仍 `pending`，并订正了「R1 七条已全部有判定面」这一不实陈述）；
**W70 不落新功能线**，而是把两族 CI 红改判并修掉两个可机械证明的缺陷（ubuntu 族为**安全缺陷**、windows 族为**预算与工作量不匹配**）；
**W71 完成升基线（V3.10 订正版）**（把 W68 的 B07 与 W67 的「影子在 R1 无落点」两处**已登记偏差**收进基线；
**88 条不变、归属不变、一条 `status` 未动**，H18 与 B07 仍 `pending`；并顺带订正四处 §57.4 错引与六处失实前瞻陈述）；
**W72 补齐「冻结基线↔注册表」的对账门控**（关闭 W71 登记的两处门控缺口：缺口②由 `baseline.mjs` + `tests/registry.test.mjs`
的**对账**断言补上，缺口①裁定括号为**示例**、判据来源改为 §48.5 逐行读出；Node 用例 **4 → 11**、
注入验证 **21 组**；**不改基线正文、不改任何 `acceptance`、不改 Rust**；
并订正 W71 遗留在**规格**里的 E5 首版判据——规格就地订正，ADR 追加勘误段）；
**W73 把注册表的形状契约接上电，并给偏差台账加了寿命**（三条既有规格要求以「schema 校验」为前提，
而 `schemas/tests/registry.schema.json` **从未被任何执行体消费**——W72 新增的 `baseline_deviations` 就是在这个空档里进去的；
台账条目加 `since_baseline`，**MUST 等于当前基线版本**，跨版只有收录或**显式结转**两种处置；
并新增「`schemas/` 下每份 schema 要么被执行体消费、要么具名声明并附理由」的派生守卫；
**不改基线正文、不改任何 `acceptance`、不改 Rust、不新增 xtask 步骤**）；
**W74 复核并收紧 W73 这条消费守卫的边界**（把「三条来源各自都被行使」这个**自我满足**的断言换成**独有覆盖**，
并**移除**零独有覆盖、且会读任意工作区文件的**路径字面量来源**——它正是「未跟踪临时脚本就能洗绿真孤儿」的
全部入口；扫描集改为**结构性规则 + 付得起理由的具名排除**（每条 MUST 被 `.gitignore` 忽略）＋「跳与不跳
消费集合相同」的无害性断言；扩展名**由语言表派生**以闭合 `.yml`/`.yaml` 的互相掩盖；生成器与校验器
**共用一份清单**（生成面 ⊆ 校验面 + basename 互异 + 生成目录与清单双向相等）；并订正一处归因——
本机 node 对 `git`/`cmd.exe`/`sh` **一律 `EBUSY`**，是**宿主禁止派生任何子进程**，不是「node 自旋 node」）；
**W75 把这条守卫的输入从「工作区」收窄为「仓库」**（把 W74 遗留 1 的「取仓库文件集需要派生 `git` 子进程」
**证伪**——`.git/index` 是 DIRC 格式、**纯 JS 可读**，实测完整解析 922/922；据此新增「**消费证据的来源
MUST ⊆ 已跟踪路径集**」的判据，**根除 F2**；并修 F6「扫描集路径带 `./` 前缀」、把「索引不可解析」定为
**必须失败且可诊断**；实测还发现 W74 之后 F2 被一条**形状**断言**碰巧**挡住而非设计——**「碰巧挡住」不能算挡住**）；
**W76 给「待裁定项」建了台账**（基线四章待决策与待确认是一条**累积链**，去重 **34 条**；逐条核实发现
**4 条其实已被基线自身回答**——`sampling`（§46.2）、上下文利用率（§41.4）、`a2a` 契约名（§46.5）、
能力包打包粒度（§51.3）；台账用**五态封闭枚举 + 每态一个必填字段**，依据 MUST 指回**真实存在**的章节，
外部项 MUST 写「取到什么算闭合」，覆盖性与分布**逐章逐类写死**；**不改基线正文**——关闭已答项只落在
台账与 ADR 里，进入基线等下一次升基线轮次）；
**W77 把「一份被放错位置的定义」下移到执行者**（`BRINGUP_OPERATION` → `nai-storage`，
`nai-runtime` 改 re-export；提取 `Operation::CEILING` 使「取上界」可判定；7 组注入）；
**W78 给「打包粒度」配上了它的判据**（W76 记的「§51.3 已答」从**一句真话**变成**一条判据**：
解析 §51.3 的表格原文，**划分与并集并列**、**分界判据 = 两侧非空 + 互斥**、表形状逐项写死、
与 registry 的能力包行及门控常量**三向一致**；9 组注入；不改基线正文、不改 registry、不改 Rust）；
**W79 给「按章节号取表」配上了节界**（W78 遗留 2 登记的「§51.2 刻意未读」从**记性**变成**判据**：
`sectionTable` 的搜索域封闭在 `[标题行, 下一个层级 ≤ 该标题的行)`，三态分开具名、
**MUST NOT 回落到邻节的表**；F0 基线确认 + F1–F7 七组注入（含一条**反向注入**）；
并顺带订正 W77/W78 报告里「92 = 74 + 18」的一处多算（正确值 **91 = 73 + 18**）；
不改基线正文、不改 registry、不改 Rust）；
**W80 给「台账引用完整性」补上**它**漏掉的那三个字段**（W76 的断言只扫 `basis`／`introduced_in`／`also_in`，
而 `recommendation`／`closure`／`note` 里共 **17 条** `§` 引用**无人核**：把 `PD-24.recommendation` 的
`§40.4` 改成 `§99.9` 返回**空错误**）——扫描域改为**导出的单一清单** `CITATION_FIELDS`、
错误措辞**指名到字段**，并给校验器**自身两张常量表**加一致性断言（`REQUIRED_FIELD` 键集 == `DISPOSITIONS`、
两清单不相交、每个必填字段必有覆盖）；F0 + F1–F3（字段级）+ F4–F5（把清单改坏）+ **F5b（证明洞是真的）**；
台账数据一字未改、基线保持全绿；不改基线正文、不改 registry、不改 Rust）；
**W81 给「台账字段集」补上闭世界**（W80 的 `CITATION_FIELDS` 是清单，而**清单的补集就是盲区**：
给某条加未知字段 `rationale: "见 §99.9"` ⇒ 校验返回**空错误**；`question` 34 条全带却**只做非空检查**）
——新增**逐字写死**的 `LEDGER_FIELDS` 与三类划分（引用／id 清单／结构，**两两不相交、并集恰等于它**），
条目里出现的字段 MUST ∈ `LEDGER_FIELDS`（**只看名字、不看值** ⇒ 值干净也失败）、`question` 进引用扫描；
F0 + F1–F4（数据级，含**值干净**与**反向注入**）+ F5–F8（表级把清单改坏）八组注入；
台账数据一字未改、基线保持全绿；不改基线正文、不改 registry、不改 Rust）；
**W82 把闭世界推进到「信封层」**（W81 的闭世界只覆盖**条目内部**，于是台账**顶层**是盲区：
顶层加 `revision: "见 §99.9"`、值干净的 `"见 §40.4"`、以及把**条目字段名** `question` 写到顶层
**三例全部返回空错误**——三个已知信封键各有具名检查，但**「已知键各有人管 ≠ 键集封闭」**）
——新增**逐字写死**的 `TOP_LEVEL_FIELDS`，顶层键 MUST ∈ 它（**只看键名、不看值**）、
信封字段**必需**（声明即必须在数据里有它 ⇒ 错加幽灵字段**响得早**）、
并断言**两层级字段名集不相交**（两个闭世界同时在缝里放行是 UB3 的形状）；
F0 + F1–F4（数据级，含**值干净**）+ F5–F9（表级，含**两条反向注入**）十组注入；
台账数据一字未改、基线保持全绿；不改基线正文、不改 registry、不改 Rust）；
**W83 把「按字段存在触发」从 `§NNN` 一侧补到 id 一侧**（W80 立下「**扫描按「字段是否存在」触发，
MUST NOT 按处置触发**」这条纪律，却**只落到了 `CITATION_FIELDS`**：`precondition`——`ID_LIST_FIELDS`
的唯一成员——的 id 校验写成 `if (entry.disposition === 'needs_precondition' && …)`，于是
`precondition: ["W99"]` 挂到 `needs_external`／`answered_by_baseline`／`decidable_in_repo` 上
**三例全部返回空错误**；**对照组**：同条目的 `closure='§99.9'` **被抓**——同一个洞的两半只补了一半）
——新增**逐字写死**的 `REFERENCE_FIELDS`（八个）作引用扫描域的**单一来源**、扫描循环**只由字段存在
触发**（「必填」是**预设**断言按处置触发正确、「引用可解析」是**内容**断言按处置触发错误，两者分开）、
措辞「条目 + 字段 + 值」三件齐且字段名由 `${field}` 生成、**只拒不可解析的引用不拒放错位置的引用**、
`shapeErrors()` 双向具名断言 `REFERENCE_FIELDS ↔ CITATION_FIELDS ∪ ID_LIST_FIELDS`；
F0 + F1–F4（数据级，含**反向注入**）+ F5–F8（表级，含**两条反向注入**）八组注入；
台账数据一字未改、基线保持全绿；不改基线正文、不改 registry、不改 Rust）；
**W84 给「门控接线」补上同一族闭世界**（台账三层的盲区已由 W80–W83 补齐，W84 修的是**接线层**：
Node 测试靠**逐条列举 + 两个 glob** 接上电，**列举的盲区是它的补集**——一个放进 `tests/kernel/`、
**已在 `.git/index` 里**、含 `assert.fail` 的测试文件此前跑 `check --profile portable` 仍
`EXIT=0`（91 目标 / 860 passed / 0 failed），且其用例名在门控日志里**零出现** ⇒ 不是「未登记 = 不跑」，
是**静默的不跑**）——新增 `scripts/contracts/test-reachability.mjs`：**逐字写死**的
`TEST_REGISTRATION_SITES`（七个站点，`{id, host, marker, base, tier}`）作单一来源、
**覆盖集由 marker 原文在「已跟踪路径集」上解析得出**（MUST NOT 另行声明一份，否则「表 == 它自己」恒真；
用 `.git/index` 而非 `readdir` ⇒ 未跟踪文件不参与，探针必然触发闭世界）、
**假契约**（marker MUST 逐字存在于 host）与**非空洞**（站点 MUST 至少覆盖一个在册文件）、
**扩展名层闭世界**（`looksLikeTest` 宽判 + 扩展名 ∈ `TEST_EXTENSIONS` 窄判——`foo.test.ts` 连
「未被覆盖」都不会被报出）、**台账自清理**（`LOCALLY_UNREACHABLE` 条目已可达即红）、
**覆盖集非空**（与「台账为空时两集不相交退化成恒真」成对）；
F0 + F1–F9（数据级，含 F7/F8 两条反向注入）+ T0–T5（表级，T2 证「清单放宽 ⇒ 盲区重开」）共 **15/15**；
`tests/registry.test.mjs` **34 → 47**；探针文件已删除、基线保持全绿；不改基线正文、不改 registry、不改 Rust）；
**W85 给「契约文档的操作层」补上同一族闭世界**（`validation.mjs` 的 `apiDocument()` 两道逐操作检查——权限声明、实现状态——原先靠一张**手写方法清单** `['get','post','put','delete']`，**清单的补集**（`patch`／`head`／`options`／`trace` 都是 OpenAPI 3.0 的合法方法键）**既不查权限、也不查状态**；W85 探针实测：加一个无权限、无状态的 `patch` 操作 ⇒ 判定返回**空错误**，同位置换成 `get` ⇒ 立刻报错，而 `SwaggerParser` **两种情况都放行**）——新增 `scripts/contracts/openapi-ops.mjs`：**逐字写死**的 `HTTP_METHODS`（八个，OpenAPI 3.0 全表，MUST NOT 由「文档里现有方法」派生，否则闭世界退化成恒真）与 `PATH_ITEM_FIELDS`（五个）构成 path item 键集闭世界、`IMPLEMENTED_OPERATIONS`（八条）作已实现声明的**单一来源**且 MUST **无孤儿**（W75「已声明 ≠ 存在」：删掉一个已实现路径即报 `no such operation`）、**触发只由「文档里存在这个方法键」决定**（W83）、**相邻层不相交**（`HTTP_METHODS ∩ PATH_ITEM_FIELDS == ∅`，W82）、**非空洞**（文档 MUST 至少暴露一个操作）、`x-` 扩展前缀按规范放行；F0 + T1–T8（表级 **11/11**，T1 证「方法集收缩 ⇒ 逐操作检查不再覆盖 patch」、T7/T8 两条反向注入）；`tests/contracts/schema.test.mjs` **17 → 24**；`schemas/openapi/control.yaml` **一字未改**、基线保持全绿；不改基线正文、不改 registry、不改 Rust）；
**W86 把同一族闭世界推到「契约文档集合」这一层**（W85 只修好了「哪些**操作**被校验」，而「哪些**文档**被校验」仍是手写清单——`validation.mjs` 的 `apiDocument()` 把描述路径**硬编码**成 `schemas/openapi/control.yaml`，同目录的 `remote-knowledge.yaml` 是它的补集：**本地门控从不读它**，唯一读它的 `generate.mjs` 只在 **CI-only** 的 `cargo xtask schema --check` 里跑而本机对该步 `EBUSY`，且生成器里又给权限规则另写了一份定义（W86 改动前位于 `generate.mjs:125`）；W86 探针实测：往 remote 加一个**无** `x-required-permission` 的 `patch` 操作，`SwaggerParser` **放行（没拦）**、现有本地判据**根本不接触这份文档** ⇒ **本机门控全绿**）——重构 `scripts/contracts/openapi-ops.mjs`：文档集由**已跟踪路径**派生（`OPENAPI_DIR` ∩ `OPENAPI_EXTENSIONS`，闭世界**只看名字**，MUST NOT 手写「有哪些文档」）、新增**逐文档声明** `OPENAPI_DOCUMENTS`（`status` + `implemented` 的**单一来源**，逐字写死——「已实现的是哪些操作」是**每一份文档各自的属性**）、新增 `documentSetErrors()` 的**双向**闭世界（在册 ⊆ 声明、声明 ⊆ 在册，各报具名）、`operationErrors(document, declared)` **逐文档参数化且 `declared` 必需**（缺参／类型不对即具名失败，MUST NOT 退回另一份文档的默认值）、**非空洞**（文档集非空、每份文档 ≥1 操作、**至少一份**声明了非空 `implemented`）；`validation.mjs` 的 `apiDocument()` → `apiDocuments()` 遍历声明集；`generate.mjs` 改为**调用**判据而不复述它（只留 `operationId`）；F0 + F1–F10 + T1–T2 共 **21/21**（F7 缺参 MUST 具名、F8／F9 反向、F10 扩展名层、T2 三条文本守卫「代码里 MUST NOT 再有第二份权限规则」，整行注释不算）；`tests/contracts/schema.test.mjs` **24 → 29**；两份 OpenAPI 描述**一字未改**、基线保持全绿；不改基线正文、不改 registry、不改 Rust）；
**W87 做的是升基线（V3.11 订正版）**，不是加能力，也不是设计变更——它把 **W78 登记、连续八轮未收录**（W78–W86 §八）的一条**判据边界**补入正文，并顺带订正 §56.2 自身的一处**自相矛盾**：
§56.2 把 `openspec/changes/archive/` 列为「保留原文 + 追加勘误段」，却**未区分「上一轮已发布的归档」与「本轮刚归档、尚未入库」**——
W78 §九第 8 条撞上后者并作了**就地订正**，W76 §九第 6 条则对**已提交**的归档**追加勘误段**，二者**处置不同而判据相同**，
判别项是**「该原文是否已进入提交」**而非「轮次」（「本轮」在多人协作下无定义）；第二处是情形③ 把「**§56**」整体列为保留原文的版本专属章节，
而 V3.10 §58.2 的 **E5 自己就就地订正过 §56.2**、ADR 0049 决策 4 的「不改」清单亦**不含 §56**（只列 §39、§48.1/§48.2、§57.1/§57.2/§57.4/§57.5）
⇒ 若「§56」整体冻结，「随版本累积订正」这条**一般规则无法被订正**；两项都不属于「可纯追加」（§56.2 明写纯追加 MUST NOT 让矛盾长期存续），
故本版是 §56 规则的**第二次跨轮次适用**（第一次是 V3.10）——
产出 [V3.11 方案](直播数字人%20%2B%20智能体系统技术方案%20V3.11.md)：**E1** §56.2「历史记录」行补明**保护对象是「已发布的原文」**（判据=该原文是否已进入提交；同一轮内工作区新建、尚未提交的产物 ⇒ 就地订正）、
**E2** §56.2 情形③ 把「§56」精确为「**§56.1／§56.3／§56.4**」并注明「§56.2 是一般规则」，另追加**第 59 章**（V3.11 版本说明与订正索引）；
**契约证据**：整文件 **5 hunk = 4 个 `c` 型（`1c1`/`3c3`/`29c29`/`2573,2574c2573,2574`）+ 1 个 `a` 型（`2713a2714,2766`，§59 追加在末行之后）+ 0 个 `d` 型**，
限定**前 2713 行**（既有正文）只有 4 个 `c` 型、零 `a`·`d` ⇒ **行号一一对应，全部既有 `§NNN` 引用继续有效**，规模 **2713 行 / 226,578 字节 ⇒ 2766 行 / 233,290 字节**；
**指针同步按四情形分流**：改动前实测 **143 行 / 31 文件**，逐条判定（MUST NOT 批量替换）后**幸存 35 行 / 9 文件全属情形③**（升基线链条、`V3.10 §58.2` 的 E1–E5 收录记载、W71/W72 轮次记录、被拒改写的举例、`tests/registry.test.mjs:155`）；
**88 条不变、归属不变、一条 `status` 未动**（H18 与 B07 仍 `pending`）、**不实现任何代码**（Rust 行为零改动，随版本号同步的只有字符串常量）、不给 §16 的验收注册表增行、不重排 W 编号。
见 [W87 报告](reports/2026-10-13-w87-baseline-v311-archive-boundary.md)、[ADR 0065](adr/0065-design-baseline-v311.md)、`openspec/changes/archive/2026-10-13-w87-baseline-v311-archive-boundary/`）；
**W88 结清了 W76 台账的第一条推荐，并由此发现台账缺了一整个维度**（W87 §八第 1 条与 ADR 0054 遗留 3 都登记着「5 条 `decidable_in_repo` 的推荐尚未执行，每条值得单独一轮」，本轮采纳 **PD-09**——*静态数据加密所用的系统密钥保护机制*）——
核实结论是**缺口不在数据、在分类**：台账五态回答的都是「**何处能闭合**」（基线答了／可在仓库内决定／等前置／等外部／不在范围），**没有一态**表达「**仓库已作出决定、并且已落地**」⇒ 一个已结清的条目只能永远停在 `decidable_in_repo`（名为「**可**决定」）；
而 PD-09 的推荐**早已在仓库落地**——`crates/nai-security/Cargo.toml` 把 `keyring` **只**放在 `[target.'cfg(windows)'.dependencies]` 下、`NativeVault` 在 Windows 走系统凭据库而非 Windows 一律 `CapabilityNotReady`（**失败关闭，不是静默降级**，有测试钉住）、`schemas/platform-matrix/platforms.json` 的 `secret-protection` 能力行逐平台登记（`linux`/`macos` = `explicit-unavailable`）⇒ 推荐的四条子句**逐条成立**；
**同时排除了更省事的那条路**：MUST NOT 记作 `answered_by_baseline`——基线 §11.5 明写「（**具体机制待选型验证**）」，**基线没有回答它，是仓库回答了它**，写成「基线已答」会是不实声明（这条排除是**判据级**的）——
产出 [ADR 0066](adr/0066-decided-in-repo-landing.md)（ADR 0054 **追加勘误段**）：**新增第六态 `decided_in_repo`**（决定已作出且已落地），必填字段 **`landing`（落地点）**——与 `answered_by_baseline` 用 `basis`（答在哪一节）而不是答案原文是**同一条纪律**，台账钉「管到哪」这个可判事实（「每态**一个**必填字段」不变）；
**落地点 MUST 是仓库已跟踪的路径**，判据输入由 `.git/index` 派生（`git-index.mjs`，W75），**MUST NOT** 遍历工作区（那是 W75 的 F2 根因；探针以 `node_modules` 为样本把两种读法**分开**），且**不用作业项编号**（实测基线工作项表**不含 W41–W55**，§47.6 的编号说明 ⇒ 落地轮次 `W55` 无法作为 `W\d{2}` 解析，会让必填字段恒假）；
**新增第三类检查类别 `REPO_PATH_FIELDS`**，与 `ID_LIST_FIELDS` **不合并**（解析器不同），四类 MUST 两两不相交、并集恰等于 `LEDGER_FIELDS`（`shapeErrors()` 三条断言从三扩到四）；
**「清单型 / 文本型」改由类别表决定，MUST NOT 写死字段名**（原实现 `field === 'precondition'`；实测改前给一个**合法跟踪路径的字符串** ⇒ **0 error**、改后 ⇒ 具名失败）；
**路径校验按「字段是否存在」触发，MUST NOT 按处置触发**（W80／W83 的纪律，`landing` 出生即遵）；`validatePendingDecisions` 新增必填依赖 **`repositoryFiles`**（缺即具名报错，不降级）；
**判定不引入 `tests/pending-decisions.schema.json`**（ADR 0054 遗留 5 说「等第二次结构变更再判」，本轮**正是**那次变更，结论是**不引入**——校验器已用闭世界 + 枚举 + 类别划分钉死形状**且接上了电**，再写一份 schema 会在**同一件事上出现第二处定义**）；
数据侧 `PD-09` 由 `decidable_in_repo` 迁到 `decided_in_repo`、`DISPOSITION_COUNTS` `decidable_in_repo` **5 → 4** / `decided_in_repo` **0 → 1**（总数仍 **34**、分章计数不变），`recommendation` **原文保留**为注解；`tests/registry.test.mjs` **47 → 50**，非空洞注入 F0–F7（含改前/改后对照）；
**不改基线正文、不改 `tests/registry.yaml`、不实现任何代码（Rust 零改动）、不新增依赖边与契约名、不改余下 4 条 `decidable_in_repo` 的处置、不重排 W 编号**。
见 [W88 报告](reports/2026-10-13-w88-decided-in-repo-landing.md)、[ADR 0066](adr/0066-decided-in-repo-landing.md)、`openspec/changes/archive/2026-10-13-w88-decided-in-repo-landing/`）；
**W89 把「观众长期记忆默认关闭」收成单一来源、并补上写入面的执行体**（W88 §八第 2 条登记的「`PD-31` 的『空集』与 W57 已交付的 `allowed_viewer_fields` 非空存在张力」）——
核实结论比登记的张力**更靠前**，三条均为实测：
**F1 配置面是死键**——`schemas/config/runtime.schema.json` 的 `session_defaults` 是 `additionalProperties:false` 且 **`required` 明列** `viewer_memory_enabled`，而全仓**非测试**代码里 `composition.config()["session_defaults"]` **只被读一次**（`apps/engine/src/pipeline.rs:874`）且**只读同层的 `allow_auto_without_platform_grant`** ⇒ 把它改成 `true` **没有任何效果**（同层字段「一个有主、一个无主」，这个**对照本身**就是判据）；
**F2 判定面只覆盖一半**——`viewer_memory_enabled` 只被 `read_records`（读取面）与 `viewer_record_allowed`（**无生产调用方**）消费，**写入面 `admit_write` 既不接受策略也不检查它** ⇒ 默认关闭下一条 `kind = "viewer"` 的候选**会被接受**（真跑改前那一行：返回 `Ok(())`）；
**F3 措辞同形不同义**——推荐的「空集」论据是「默认关闭**使字段集没有对象**」，指**运行时被写入的字段值集合**，而 `allowed_viewer_fields`（`["preference","answered_topic"]`，D10 沿用、W57 明写「不新造取值」）是**启用后才生效的允许字段白名单** ⇒ 台账**用同一个词指了两样东西**；
⇒ 故**不是实现缺陷**，而是**「默认关闭」的落点不闭合**：三处载体里只有读取面一处有执行体；
裁定**判定面收口**——新增 `viewer_memory_gate(policy)` 作这条开关的**唯一判定处**（读取面／写入面／请求准入面共用，MUST NOT 各自复写 `if !enabled`）、**写入面补上执行体**、判据位置与读取面同序（**结构必填 → 能力开关 → 来源/授权**）且有**顺序断言**；
设计上 **MUST NOT** 把开关塞进 `MemoryCandidate`（那是 W57 §四.1 已排除的「把门槛交给被审对象自己填」）⇒ `admit_write` 增加 `policy` 入参（全仓调用方只有本 crate 与其集成测试）；legacy `viewer_record_allowed` 保留 `EvaluateError` 契约、只做**错误类型映射**（映射不是第二处定义）；拒因**复用既有 `viewer_memory_disabled`**（同一件事 MUST NOT 有两个名字 ⇒ `MemoryRejection::ALL` 仍 **23**，既有总账断言不放宽）；
**非空洞注入**：F0/F1 改前/改后对照（**真跑改前那一行**：默认策略下 viewer 候选改前 `Ok(())` 静默通过、改后 `Err(viewer_memory_disabled)`）、F2 **承重**（移出写入面 gate ⇒ 2 failed）、F3 **顺序断言**（同时「未启用 + 不可信来源」⇒ 报能力未启用，改前报的是 `untrusted_source_as_fact`）、F4 反向不红（启用后合规候选通过、非观众类别不受影响）、F7 **反转 gate** ⇒ 读取面与写入面 **6 failed 同时变红**（证明两面确实共用一个判定）；
数据侧 `PD-31` 由 `decidable_in_repo` 迁 `decided_in_repo` + `landing`，并把「空集」**就地订正**为两个具名对象（W89 另**补正** W88 漏改的台账头部注释——它当时仍只列五态）；`DISPOSITION_COUNTS` `decidable_in_repo` **4 → 3** / `decided_in_repo` **1 → 2**（总数仍 **34**）；`tests/memory.rs` **21 → 23**；
**F1（配置面死键）只登记不改**（修它要么改变运行时行为、要么立一条新类别的断言「配置面的 `required` 键 MUST 有消费者」，后者本身是一个独立母题）；不改基线正文、不改 `tests/registry.yaml` 的 `status`（H03／H04 仍 `pending`）、不新增依赖边与契约名、不重排 W 编号。
见 [W89 报告](reports/2026-10-13-w89-viewer-memory-single-answering-point.md)、[ADR 0067](adr/0067-viewer-memory-single-answering-point.md)、`openspec/changes/archive/2026-10-13-w89-viewer-memory-default-off-single-home/`）；
**W90 兑现 W89 遗留 1 的母题「配置面 `required` 键 MUST 有消费者」**——把 W89 那条**一次性对照**（同层字段「一个有主、一个无主」）下推成**键级**的可执行判据：
实测（扫描**非测试、非生成、已跟踪**源码，读取形状 `EXPR["<key>"]`）`schemas/config/runtime.schema.json` 的 **45 个 `required` 键**里 **8 个是「有 `required` 子键的容器」**（消费由子键蕴含，JSON 索引链决定）⇒ **受判键 37**，其中 **[A] 有读取点 10**（`edition`／`deployment`／`workspace_id`／`runtime.max_active_sessions`／`session_defaults.allow_auto_without_platform_grant`／`media.lease_renew_ms`／`lease_expire_ms`／`startup_buffer_ms`／`max_buffer_ms`／`budgets.per_session_limit_minor`）、**[B] 无读取点但值被 `const` 钉死 4**、**[C] 既无读取点也未被钉死 23** ⇒ **W89 的 `viewer_memory_enabled` 不是特例，是 23 分之 1**，改这 23 个键的值**不改变任何行为**；
**[C] 的成因逐条实测**（记在 `scripts/contracts/config-consumption.mjs` 的成因表，6 条）：`constructor-injected` 12 条（值以构造器/参数由调用方注入，而调用方**在生产代码里不存在**——`Book::new(workspace, limits)`／`EventIngress::new(…, capacity, …)`／`Scheduler::new(…, policy)`／`RemoteGateway::new(policy)` 的调用方**只有 `tests/`**）、`hardcoded-default` 1 条（`Session::new` 写死 `SessionMode::Assisted`）、`surface-absent` 5 条（非测试代码里**连键名都不出现**）、`same-name-other-object` 3 条（`cloud.*` 的同名者是 `nai-upgrade-core` 读的**升级清单**字段）、`binding-consumer-absent` 1 条、`awaiting-decision` 1 条；
判据四条：**受判键集合派生**（`required` 里减去「有 `required` 子键的容器」；**容器由结构判定**、MUST NOT 写成键名清单；**无 `required` 子键的 object 键 MUST 自己受判**，`bindings` 即此）、**三分类双向闭世界**（两两不相交、并集恰等于受判键集合；**[A] 与 [C] 两侧都双向**——有读取点的键 MUST 具名在册＝**观测不能替人签名**、在册的键 MUST 真的没有读取点＝**签名不能遮住观测**）、**读取形状只认 `EXPR["<key>"]`**（`[` 前必须是表达式字符：实测 `xtask/src/deps.rs:441` 的 `&["knowledge"]` 是 Rust **数组字面量**，宽松正则会让它凭空当读者；代价是将来改用反序列化读配置会被报成未接线 ⇒ **假阳性方向**安全）、**两张台账手写 + 自清理**（`[A]` 每条写**证据文件**并断言文件里真有该形状且被跟踪；`[C]` 每条写成因 id，成因表每条 MUST 至少被一个键引用；缺失/陈旧/遮蔽/未知成因都报错）；
扫描面**按结构排除、每条排除付理由**（测试面按**路径段**，含 `crates/*/tests/`／`src/tests.rs`／`*.test.mjs`、生成面、判据自身）；**定义面不靠具名排除**——`.json` 不在语言表里，schema 凭**语言闭包**就在扫描集之外（第一版把它写进排除表，**判据自己**报了「陈旧排除」）；
**非空洞注入 F0a–F12**：三类非空／扫描面 >100 文件、定义面凭语言闭包在扫描集外、**F0c 两张台账都承重（清空 `WIRED` 必须报错——本判据第一版的真洞：闭世界只要求「落在三类之一」而 [A] 由扫描自动成立 ⇒ 清空台账判据照旧全绿）**、F1 挖掉**真实源码文本**里 `store.rs` 的 `["max_buffer_ms"]` 并 `deepEqual` 钉死唯一一条消息、**F1′ 手工真跑改前/改后**（真的改成 `["max_buffer_ms_"]`：改前 **30 pass / 0 fail**、改后 **29 pass / 1 fail** 且名指该键，还原后 **sha256 逐字一致**、复测 30/0）、F2 证据文件不含形状、F3 在册遮蔽真读者、F4 陈旧在册、F5 缺成因／未知成因、F6 被钉死的键被登记为未接线、F7 新增 `required` 键不接线不登记、F8 取消钉死（证明 [B] 派生）、F9 容器边界三条、F10 数组字面量 vs 真索引、F11 整行注释不算、F12 陈旧排除；
**明确不做**：**不给 [C] 的 23 个键接线**（改变运行时行为，属产品轮次）、不把配置面的键接到 `MemoryPolicy`（ADR 0067 已裁定「判定面收口」）、不新增 JSON Schema 约束这份台账（ADR 0054 遗留 5 的同款判断）、不动 `tests/pending-decisions.yaml`、不改基线正文、不重排 W 编号；`tests/contracts/schema.test.mjs` **29 → 30**、`cargo xtask` **零改动**。
见 [W90 报告](reports/2026-10-13-w90-config-surface-key-consumption.md)、[ADR 0068](adr/0068-config-surface-key-consumption.md)、`openspec/changes/archive/2026-10-13-w90-config-surface-consumption/`）；
**W91 把配置面的键级门控从 `runtime` 一份 schema 扩到 `schemas/config/` 全部 6 份**——W90 只覆盖一个文件、W73/W74 的文件级守卫覆盖 `schemas/` 全部，**中间一层空着**（其余 5 份 schema 的 59 个键无人核对）；
**不能原样扩面的实测理由**：W90 的读取形状是**裸键名** `EXPR["<key>"]`、**不带对象上下文**，96 个受判键里 3 个裸名跨 schema 重名（`schema_version` ×5／`mode` ×3／`currency` ×2），通用名词**跨对象污染**（实测 `["sample_rate"]` 命中 `apps/render-worker`、`["session_id"]` 命中 `crates/nai-control-api`、`["path"]`/`["sha256"]`/`["id"]` 命中 `crates/nai-plugin-sdk`）⇒ **判定单元改成 `(schema, 键路径)`**，读取点 MUST 落在**归因文件集**内（`include_str!` 该 schema 的文件 ∪ 具名外部读者；实测 `binding-plan` **无**归因文件）；
**读取形状三态全部实现**（少一种即整族**假阴性**）：`index`（顶层 `[` 前须是表达式字符以排除 Rust 数组字面量；嵌套须**父键锚** `["<parent>"]` 或标识符 `<parent>`，后者即**中间变量**写法）、`serde`（`let x: T = serde_json::from_value(...)` 且 `struct T` 在**同文件** ⇒ `T` 字段名 ∩ 受判键名；**实测订正**：`struct Manifest` 与 `struct Config` **同在** `plugins/avatar-2d/src/lib.rs`，拦下 Manifest 字段的是**判定域**而非同文件）、`helper`（**读键辅助函数**——函数体含变量下标或传递调用，如 `amount`→`text`；以字符串实参调用算一次读取，MUST NOT 推广成「任何带字符串实参的调用」）；
**实测三分类 `96 = [A] 49 + [B] 13 + [C] 34`**（形状分布 **serde 7／index 28／helper 14**），**`runtime` 的 37 键扩面后仍 10/4/23、与 W90 逐项一致**（已写成断言 `[37,10,4,23]`）；**[C] 成因 8 条**：`constructor-injected` 12、`hardcoded-default` 1、`surface-absent` 7、`same-name-other-object` 6（`provider.timeout_ms`/`max_concurrency` 命中**技能**字段、`max_retries` 命中**知识源**字段）、`binding-consumer-absent` 1、`awaiting-decision` 1、**`validator-only` 5**（`binding-plan` 只有 Ajv 校验、无归因文件）、**`write-only` 1**（`backup.created_at_utc_ms` 写入侧生成、读侧从不读）；
判据五条（`partitionErrors`/`evidenceErrors`/`causeErrors`/`attributionErrors`/`scanExclusionErrors`），受判面**派生自磁盘**；**非空洞注入 F1–F17 + 6 条非空洞断言**，其中 **F1 与 F12/F13 手工真跑改前/改后**（真实挖掉 `store.rs` 的 `["max_buffer_ms"]`／`lib.rs` 的 `max_buffer_samples`／`manifest.rs` 的 `"install_bytes"`：改前 **30/0**、改后 **29/1** 且各只指名那一个键、还原后 **sha256 逐字一致**、复测 30/0）；
**明确不做**：不接线任何新增 [C] 键（产品决策）、不做跨语言（TS／生成面）的键级消费、不给 `binding-plan` 设具名例外（**事实登记**而非豁免）、不新增 JSON Schema 约束这份台账、不动 `tests/pending-decisions.yaml`、不改基线正文、不重排 W 编号；`tests/contracts/schema.test.mjs` **30 → 30**（**替换而非新增**）、`cargo xtask` **零改动**。
见 [W91 报告](reports/2026-10-13-w91-config-key-attribution.md)、[ADR 0069](adr/0069-config-key-attribution.md)、`openspec/changes/archive/2026-10-13-w91-config-key-attribution/`）；
**W92 把 `tests/pending-decisions.yaml` 的 `decidable_in_repo` 一态清到 0**——该态必填字段是 `recommendation`（**"建议"**），判据只钉「有一个建议」、**不钉**「建议落地没有」（ADR 0066 立第六态时**没有回头处理**剩余 3 条，ADR 0066 遗留 1 与 ADR 0067 遗留 4 逐代传下来）⇒ 三条各走一条路：**PD-22／PD-24（A2A 首版边界）落到同一段活规格**（处置迁 `decided_in_repo`、`landing` 指 `openspec/specs/agent-harness/spec.md`），规格补两句——**R1 首版入站只响应本机与本地信任配置中已登记的受信对端**（原正文只说「对端身份由本地信任配置**派生**」，那约束"身份从哪来"、**不约束"谁可以到达"**，是实现可以"接受任意第三方再查身份"的那道缝）与**R1 首版委派链深度上限 MUST 为常量、MUST NOT 提供配置面**（原正文写「深度 MUST 有上限（**初值 1**）」——"初值"恰好暗示可调，而 PD-24 要裁的正是那个自由度）；**PD-34（用户画像验证方式）订正为 `needs_external`**（基线 §54.2 标题即「初版，未经验证」、§57.5 明写「MUST 在 R1 实现期以**真实使用者验证**」⇒ 验证方式已被基线答出、未闭合的是**执行**即真人访谈，必然在**仓外**；原登记 `decidable_in_repo` 是**不实分类**，也不是 `decided_in_repo`——闭合条件在仓库里不存在）；
**不越权**：基线 §46.3 的「初值 1」是**一般描述**、规格的「首版常量」是 **R1 具体化**，分层不矛盾 ⇒ 基线正文**一字不动**；§48.7 本就登记为待决策 ⇒ 规格补上是从"待决"变"已决"；
**「清空一个态」暴露的守卫隐含依赖（本轮教训）**：两处测试用例按**处置**定位样本（`find(entry => entry.disposition === X)`），态一空即失去作用对象（实测立刻 **2 条红**：#16／#22）；危险修法是 `if (!item) continue`（把「该态没有实例」与「该字段不再被扫」混为一谈），采用修法是**样本定位改为按字段存在**（`Object.hasOwn`，与 W80／W83／W88 的「触发条件 MUST 只由**字段是否存在**决定」同源），并新增空态双向一致断言与本轮成果断言；
**非空洞注入 F1–F8**（改真实台账→跑真实测试→抓具名→还原）：F1 具名串 `PD-22: landing crates/nai-security/src/no-such-file.rs is not a file tracked by this repository`、F2 `PD-34: closure references §99.9, which does not exist in the baseline`、F4 `PD-24: disposition decided_in_repo requires a non-empty landing`，F5 用**工作区有、索引无**的 `node_modules` 证明判据读的是索引，F6／F7 反向（合法 landing／closure 挂到**别的**处置上）**不红**，F8 清空态后真跑 **50/0 全绿**，每次注入后 **sha256 逐字还原**；
**明确不做**：不实现 A2A（H13／H14 仍 `capability_pack` + `pending`，INV-33）、不改基线正文、不改任何验收 `status`、不给"深度上限"加无消费者的常量（W73 假契约教训）、不重排 W 编号；`tests/registry.test.mjs` **50 → 50**（**替换而非新增**）、`DISPOSITION_COUNTS` `decidable_in_repo` **3 → 0**／`decided_in_repo` **2 → 4**／`needs_external` **20 → 21**（总数仍 **34**）、`cargo xtask` 零改动。
见 [W92 报告](reports/2026-10-13-w92-decidable-in-repo-settlement.md)、[ADR 0070](adr/0070-decidable-in-repo-settlement.md)、`openspec/changes/archive/2026-10-13-w92-decidable-in-repo-settlement/`）；
**W93 补的是 W92 自己造大的那个风险**——`decided_in_repo` 断言「决定已作出**且已落地**」，而判据只验 `landing` 的每个元素是**仓库已跟踪路径**，「落在哪」被验了、「**落在那里的东西还在不在**」没人验（两个探针实测：① `PD-22.landing` 换成 `README.md`（真实存在、已 git 跟踪）⇒ **50/50 全绿**；② `landing` 不动、删掉规格里 `PD-24` 的落地句 ⇒ **50/50 全绿** ⇒ 「已落地」是一条**判据放过的空声明**，即「已声明 ≠ 已执行（无执行体即假契约）」的形状）；
新增字段 **`landing_anchor`**：与 `landing` **等长、逐项对应**，第 *i* 个锚点 MUST 真实出现在第 *i* 个落地点文件的**内容**里，三处取舍是**平行数组**（不把 `landing` 改成对象数组——那会重写 `REPO_PATH_FIELDS` 的解析器并改 4 条既有数据形状）、**第五类检查 `ANCHOR_FIELDS`**（锚点是"文件内容证据"，不是 `§NNN`／id／路径／结构字段中的任何一类，且与四类**两两不相交**）、**耦合断言 `COUPLED_REQUIRED_FIELDS`**（`landing` 与 `landing_anchor` **同生同灭且等长**——锚点若可选，"不给锚点"就是绕过判据的那条缝），判据新增依赖 `readTrackedText` 且**读不到文件 MUST 具名失败**（「没看到」与「出错了」分开，MUST NOT 静默降级），触发条件一律**按字段存在**、与 `disposition` 无关；
**四条锚点**（逐条实测）：PD-09 → `[target.'cfg(windows)'.dependencies]`／`NativeVault`／`secret-protection`、PD-22 → `R1 首版入站只响应本机与本地信任配置中已登记的受信对端`、PD-24 → `R1 首版委派链深度上限 MUST 为常量`、PD-31 → `viewer_memory_enabled: false`，PD-22／PD-24 的**落地点是同一个文件、锚点不同** ⇒ 正说明「落地点相同 ≠ 决定相同」；
**锚点守什么、不守什么（如实披露）**：把门槛从"路径存在"提高到"**所指文件里真有那段内容**"，但**不**验"这个串只应出现在那里"（指到另一个恰好含该锚点的文件仍绿）、也**不**验那段内容**语义上**兑现了决定（仍由人读，ADR 0054 决策 2）⇒ MUST NOT 被读作"已落地已被证明"；
**本轮合法地改了既有用例的前提**：W88 的反向用例「可解析 `landing` 挂别的处置上 ⇒ 不红」注入时只给 `landing` 不给锚点 ⇒ 现在会红（原因是**缺内容证据**而非"放错位置"）⇒ 补上锚点后仍验原意，与 W92 的「清空一个态暴露隐含依赖」同族（修法是**补齐前提**，MUST NOT 用短路把判据关掉）；
**非空洞注入 P1/P2 + F1–F8**（全部真跑 + sha256 还原校验 OK）：**P1／P2 由绿转红是本轮成果**，F1 锚点不在文件里／F2 长度不等（`correspond one-to-one`）／F3 有 landing 无 anchor／F4 空串／F5 挂别的处置 ⇒ **红**，F6 反向（合法锚点挂别处）**不红**，F7 闭世界漏登记（`unknown field landing_anchor`）／F8 类别并集漏掉 `ANCHOR_FIELDS` ⇒ **红**；⚠️ 两处自我纠错：F1 探针值一度选了 `viewer_memory_enabled: true`（它**真的存在**于 `memory.rs` ⇒ 假阴性），F7 的替换只替换注释前缀、把后半句留成裸代码 ⇒ `pass=0 fail=1` 是**注入自身**的错；
**另两态实测无可订正的数据（本轮未动）**：`answered_by_baseline` 4 条 `basis` 都真的答出了（§46.2 sampling 默认禁用／§41.4 不设阈值／§46.5 不新增契约名／§51.3 清单逐行独立），`needs_precondition` 4 条前置**全部未达成**（H05/06/07/08/13/14/16 与 W61 的 H11/H12 均 `pending`）；
`tests/registry.test.mjs` **50 → 51**（新增 1 个用例）、`LEDGER_FIELDS` **11 → 12**、`shapeErrors()` 的类别划分**四类 → 五类**、`cargo xtask` 零改动、**Rust 零改动**；**明确不做**：不实现 A2A、不改基线正文、不改任何验收 `status`、不把锚点做成"全仓唯一"（无法判定且会把判据变脆）。
见 [W93 报告](reports/2026-10-13-w93-landing-content-anchor.md)、[ADR 0071](adr/0071-landing-content-anchor.md)、`openspec/changes/archive/2026-10-13-w93-landing-content-anchor/`）；
**W94 堵的是同一族缝的第三种形状**（W93 堵「已落地」）——`needs_precondition` 断言「这条现在还不能裁定，因为它在等前置」，而判据只验 `precondition` 的每个 id **解析得开**（探针实测：把 `PD-26.precondition` 换成 `["S03"]`，而 `S03` 在 registry 里是 `status: tested`、**早已达成** ⇒ **51/51 全绿** ⇒ 「还在等」是一条**判据放过的空声明**，而六个态里只有这一个态的**有效期会随仓库自身进展而过期**：前置达成了台账不会有任何信号，条目会一直挂着）；
判据新增**每个前置 MUST 仍未达成、已达成 ⇒ 具名失败**，四处取舍是**注入事实而非判定**（`acceptanceStatus` + `workItemAcceptance` 两张表；若注入 `preconditionMet(id)` 这类判定函数，注入方算错时判据照样绿 ⇒ **守卫自我满足**，与 `repositoryFiles`、`readTrackedText` 是**同一个陷阱的第三次出现**）、**`W\d{2}` 经关联验收派生**（基线工作项表**没有状态列**，只有 `编号|内容|关联验收|发布线` ⇒ 措辞只说「`W61` 的关联验收 `H11/H12` 均已达成」，MUST NOT 冒充「W61 已完成」）、**取值域闭世界两道**（`MET_STATUSES` ∪ `UNMET_STATUSES` 必须**恰好划分** `ACCEPTANCE_STATUSES`，否则将来新增一个 `status` 取值时判据会**静默地不认识它**，与 W92「清空一个态」同族）、**不可解析 ⇒ 具名失败**（工作项表 36 行里 **11 行（W00–W10）第 3 列是路径／包名**，无关联验收 ⇒ 不可判定）；
**`not_applicable` 归「未达成」，依据实测反例而非字面直觉**：`S12` 的 `notes` 明写「依赖真实平台规则核对」⇒ 它**仍未闭合**，把它算成已达成会漏掉整整一类「不适用但仍悬空」的前置；
**本轮合法地改了既有用例的前提（第二次出现）**：W88 的反向用例取 `workItemIds` 的第一个元素（实际是 `W00`），而 `W00` 现在**不可判定** ⇒ 改用「有非空关联验收、且那些验收全部仍未达成」的工作项（实测 `W61`），不是放宽断言而是把样本换成**本轮口径下真正还悬空**的那一个；
**非空洞注入 P1 + F1–F8**（全部真跑 + sha256 还原校验 **ALL-OK**）：**P1 由绿转红是本轮成果**，F1 另一条已达成／F2 W 派生路径／F3 不可判定（`W00`）／F4 按字段触发（`PD-01` 是 `needs_external`）⇒ **红**，F5 `S12`（`not_applicable`）**不红**、F6 合法 `pending` **不红**，F7 分类认领域外取值／F8 域里没人认领 ⇒ **红**；⚠️ 一处自我纠错：F7 第一次选的值不对——把 `tested` 从取值域拿掉后它仍在 `MET_STATUSES` 里，运行时不会判成域外，报红的是 `shapeErrors` 的**另一个方向**，修正后 F7 改验方向②，**运行时**遇域外 `status` 由测试 ⑤（`domainBreach.set('H05','deferred')`）覆盖；
**零数据改动**（纯判据）：4 条前置当前全部 `pending`（H05/06/07/08/13/14/16 与 W61 的 H11/H12）⇒ 补判据后仍全绿；`tests/registry.test.mjs` **51 → 52**、必填依赖 **6 → 8**、`LEDGER_FIELDS` 仍 12（不新增字段类别——达成状态是**同一字段的第二条断言**）、Rust 零改动；**另两个候选实测无可做的事**：21 条 `closure` 确实闭合在仓外，`question` 逐字对账**过脆**（34 条中 11 条未命中 ⇒ 会造 11 条假阳性）。
见 [W94 报告](reports/2026-10-13-w94-precondition-freshness.md)、[ADR 0072](adr/0072-precondition-freshness.md)、`openspec/changes/archive/2026-10-13-w94-precondition-freshness/`）；
**W95 换了一层对象**——本机门控（`cargo xtask check --profile full`）与 CI（`.github/workflows/foundation.yml`）是判定的两个执行入口，而后者**多跑一批判定步**（`schema --check`、8 个 `test --suite`、含 `descriptor.test.mjs` 的契约步、`spec:validate`、`openspec validate --archived`），**这个集合没有任何在册台账**（它只存在于 `schema.test.mjs` 那句「本地门控从不读它」的注释里，是一句**解释**不是判据），两个探针实证：**往 workflow 插一个 step ⇒ 本机 3 套件（schema 30／platform 22／registry 52）全绿、零信号**，**删掉 `schema --check` 这个判定步 ⇒ 同样全绿**（一个判定**静默消失**），而 `grep -rn foundation.yml crates/ xtask/` 为空、`test-reachability` 只从 workflow 读**一个 marker**（`descriptor.test.mjs`）⇒ 无替代守卫（与 W84「测试文件静默不跑」同族）；
判据是**文件层 + 步层两层闭世界**：步的**身份**由解析得出（有 `name` 用 `name`，否则 `uses`／`run` 首行）且 MUST 唯一，每步 MUST 归入闭集四类之一（`infra`／`local`／`ci-only`／`diagnostic`），四处取舍是 **`local` 必须付代价**（引出的 `{file, marker}` MUST 在门控源里**逐字存在**——W75「已声明 ≠ 已执行」）、**`ci-only` 必须付代价且双向**（成因 ∈ 闭集 `compiled-artifact`／`platform-toolchain`／`not-in-profile`，且 MUST NOT 同时挂本机凭据；⚠️ **W108 就地订正**：原文写「四格 `host-subprocess`／…」，`host-subprocess` 已由 W108 逐出 ⇒ 现为**三格**，见 §W108）、**`infra` MUST NOT 是后门**（`run` 命中判定命令形状 ⇒ 红，否则「把判定标成环境准备」就绕开了整套检查）、**`diagnostic` 由结构认出**（`if` MUST 含 `failure`——`runner.os == 'Linux'` 过不了这条）；
**分类是静态声明，MUST NOT 由运行时探测得出**（铁律二：`EBUSY` 是宿主事实，换一台机器会对同一个仓库得出不同分类；且「能跑但没接进门控」（`spec:validate`）与「根本跑不了」（`schema --check`）风险不同、成因不同，运行时探测区分不出）；
**非空洞注入 P1/P2 + F1–F8**（真实文件 + sha256 还原校验 **ALL-OK**）：**P1（加法）与 P2（减法）由绿转红是本轮成果**，F1 未登记判定步／F2 删已登记步／F3 改名（两侧同时报）／F4 凭据指向不存在的串／F5 成因域外／F6 ci-only 挂凭据 ⇒ **红**，F7 换成另一处**真实存在**的落点 ⇒ **不红**，F8 新增一份未登记 workflow 文件（真文件 + `git add`）⇒ **红**；**与 `test-reachability` 的边界实测**：删它的站点 ⇒ workflow 判据 **0 红**／registry **2 红**，删一条 `WORKFLOW_STEPS` ⇒ workflow **5 红**／registry **0 红** ⇒ 二者**互不顶替**（前者管「workflow 的 step」，后者管「测试文件的可达性」）；
`tests/contracts/workflow.test.mjs` **13 个用例**（新增套件）、`xtask/src/lib.rs` 只加一行登记（**Rust 零行为改动**）、`test-reachability` 站点 **7 → 8**（新增测试文件时 W84 的闭世界与 `registry.test.mjs` 的逐字清单**同时红**——这正是它该有的行为）；**明确不做**：不验「CI 真的跑了某步」、不验 `ci-only` 的成因是否成立（语义，仍由人读）、不改 `foundation.yml` 一个字符。
见 [W95 报告](reports/2026-10-13-w95-workflow-step-closure.md)、[ADR 0073](adr/0073-workflow-step-closure.md)、`openspec/changes/archive/2026-10-13-w95-workflow-step-closure/`）；
**W96 接着 W95 换另一层对象**——W95 管「**CI 侧**的执行面」（`foundation.yml` 的 step 集合），W96 管「**本机门控的入口面**」：`xtask/src/lib.rs` 的 `execute()` 这个 `match args…as_slice()` 的 **24 条臂**，它**住在同一个文件里**、与 `check --profile full` 的门控闭包相隔几十行却**无在册台账**，而同文件里的 `Usage: cargo xtask …` 字符串是命令集合的**第二次书写**（两处无任何机制要求一致），三个探针实证（改真实 `lib.rs` → 跑本机 4 套件 → `git checkout --` 还原 → `sha256` 逐字校验，改前 `bfdd6d2e…`）：①插一条臂 `["check", "--audit"] => Ok(())` ⇒ registry **52**／schema **30**／platform **22**／workflow **13** **全绿、零信号**，②**删掉** `["check", "--secrets"] => secrets::check(root)` 这条判定命令 ⇒ **同样全绿**（一条判定**静默消失**），③usage 字符串追加 `| check --audit` ⇒ **同样全绿**（usage 与 dispatch **分家**），而 `grep -rn "Usage:" tests/` 为空 ⇒ 无替代守卫（与 W84「测试文件静默不跑」、W95「判定步静默消失」同族）；
判据是**命令面闭世界 + usage 双向对账 + `gate` 付代价**：判定单元 MUST 是**命令签名**（空格连接的顶层字面量序列），MUST NOT 是裸命令名（W91「同名」≠「同一个」——`check --golden` 与 `check --golden --dir` 是**两条**命令；匹配锚是整条签名，不是 `"--secrets"`，后者会在 `secrets::check` 这类**别的对象**上命中），**usage 与 dispatch 对账**（不是消除第二处：usage 是自然语言，不可能由 match 臂渲染，同 W93「无法消除第二处时改为断言一致」）即 `usage ⊆ dispatch` 且 `dispatch \ usage ⊆ HELP_SIGNATURES`（三条**具名**豁免 `help`／`--help`／空串——少写一条**判定命令**是缺陷、少写 `help` 不是，混进同一个「其余」里就会溜过去），四类闭集 `gate`／`standalone`／`artifact`／`help`（触发条件只由「字段存在」决定，W83；`artifact`／`help` 两个维度都不适用——**不合并维度**）；
**`gate` 的代价是「落在门控闭包内」而不是一个「逐字存在」的串**：`evidence.marker` MUST 在**门控区域**（`engineering_checks` 的函数体 1898 字符 ∪ `check --profile` 两条 arm 体 403／277 字符，由**解析**得出）内逐字存在——只要求「在文件里逐字存在」的话 marker 就能填 **arm 自己**的文本，把「本机门控真的跑它」偷换成「这条命令自己存在」（**自我满足**的典型形态），这是本项目「注入事实而非判定」这一族的**第五次出现**（`repositoryFiles` → `readTrackedText` → W94 两张表 → W95 `gateSources` → 本轮 `gateRegions`）；`standalone` 的成因取自闭集 `requires-compiled-artifact`／**`superseded-by-workspace-run`（本轮新增**，记录一个真实且容易误判的事实：`test --suite ×8` 不是「跑不了」，而是「门控跑的是它们的**超集**」）／`deliberate-on-demand`（ADR 0043 有文档依据）；⚠️ **W108 就地订正**：原文写「四格 `host-subprocess`／…」，`host-subprocess` 已由 W108 逐出 ⇒ 现为**三格**，见 §W108；
**非空洞注入 P1–P6**（真实文件 + `sha256` 逐字还原 **ALL-OK**，每个注入都产生**具名**错误）：P1 未登记臂 ⇒ `dispatches the command "check --audit", which nobody declares — an unregistered command is not judged`＋`dispatched but never appears in the usage string`，P2 删命令 ⇒ `a registered command that vanished is a judgement that silently disappeared`＋`usage must not promise what does not exist`，P3 usage 漂移 ⇒ `the usage string advertises "check --audit", which the dispatch does not implement`，P4 把 `check-deps` 的落点移出门控闭包 ⇒ `which is not inside the local gate closure (engineering_checks, arm@…)`，P5 删 `windows-local` arm 的独有落点 ⇒ 同上，P6 usage 少写 `sbom [--out <path>]` ⇒ `dispatched but never appears in the usage string`（`sbom` 与 `sbom --out` 两条同时报）；另有 17 个用例内的 F 级注入（未登记/消失/改名两侧/usage 两个方向/凭据不存在/凭据在文件里但在闭包外/凭据指向未注入的文件/无凭据/成因域外/standalone 挂凭据/artifact 挂凭据/help 挂成因/空 dispatch/duplicate 签名/不可解析），其中**「凭据在文件里逐字存在却不在门控闭包内」是本层独有的覆盖**（只验「逐字存在」的判据会放它过去）；
**与 W95／W84 的边界实测**（改真实表 → 跑两个套件 → 还原）：删一条 `WORKFLOW_STEPS` ⇒ workflow **2 红**／xtask-commands **0 红**，删一条 `XTASK_COMMANDS` ⇒ xtask-commands **4 红**／workflow **0 红**，删新增的 `test-reachability` 站点 ⇒ registry **2 红**／xtask-commands **0 红** ⇒ 三者**互不顶替**（分别管「workflow 的 step」／「`execute()` 的 CLI 命令」／「测试文件的可达性」）；`tests/contracts/xtask-commands.test.mjs` **17 个用例**（新增套件）、`test-reachability` 站点 **8 → 9**、**Node 套件 6 → 7**、门控目标数不变、`xtask/src/lib.rs` 只加一行登记（**Rust 零行为改动**，`execute()` 与 usage 一个字符未动）；**明确不做**：不验「CI 真的跑了某条命令」、不验 `standalone` 的成因是否成立（语义，仍由人读）、不验「`check --profile portable` 的证据专属于它」（如实披露：`engineering_checks(root)?` 同时出现在 `full` 的 arm 里，是**假阴性方向**的宽松）、不改 `execute()` 与 usage 一个字符。
见 [W96 报告](reports/2026-10-14-w96-xtask-command-surface.md)、[ADR 0074](adr/0074-xtask-command-surface.md)、`openspec/changes/archive/2026-10-14-w96-xtask-command-surface/`）；
**W97 接着 W95／W96 补「层与层之间的接线」**——前两轮的闭世界各自成立，但包含关系没有被计算过：「门控测哪些包」与「每个 `test --suite` 测哪些包」都由**实参**决定，而 ADR 0073 那 8 条 suite step 的 `localEvidence` **全部填了同一条 marker**（`["test", "--workspace", "--locked", "--exclude", HARNESS]`），其判据只做 `gate.get(file).includes(marker)` ⇒ 一条 `--workspace` 的证据回答的是「**全 workspace 被跑了**」，**没有一条**回答「**这个 suite 自己的包集被跑了**」，即**用超集冒充专属**，这是同一个陷阱的**第六次**出现（`repositoryFiles` → `readTrackedText` → W94 两张表 → W95 `gateSources` → W96 `gateRegions` → 本轮：**包含关系必须算出，不许用超集糊过去**），三个 Mutation 实证（改真文件 → 真跑 → `sha256` 逐字还原）：①**M1** 把门控的 `--workspace --exclude HARNESS` 换成 `-p nai-storage` ⇒ **9 个 suite 全部失去覆盖 + 17 个成员不再被测、零信号**（`the suite "contracts" tests "nai-contracts", and no single command in the local gate closure covers all of it — coverage by a union of commands is not coverage`，逐条点名每个 suite 与每个失去覆盖的成员），②**M2** 某 suite 的 `-p` 改成幽灵包名 ⇒ `the package "nai-phantom" … is not a package of this workspace`（本机门控与静态判据都不发现，跑到那条 suite 才红，而本机门控**不跑**它），③**M3** 往 `members` 加成员 ⇒ **如实披露**：`--workspace` 形态**自适应**于成员集合，`cargo test --workspace` 确实会跑到新成员 ⇒ 判据**不**该报警；真缺口在「门控改用**显式**列表并漏掉某个成员」那一天 ⇒ `member added but never run is a test surface that quietly shrank`；第三层：CI 执行面写着 **10 条** `cargo xtask …`，而 ADR 0073 只认它们「**形状**像一条命令」（`JUDGE_COMMAND_SHAPES`），没有回 ADR 0074 的 dispatch 台账核实它们存在 ⇒ `a CI step calling a command that does not exist`；
判据（新 `scripts/contracts/gate-coverage.mjs`）：把 `["test", …]` 实参数组解析成覆盖集合（`--workspace`〔可经 `--exclude` 挖洞〕与 `-p/--package` 两种形态，`COVERAGE_KINDS` 闭集；**`--locked`／`--lib`／`--tests` 不参与集合计算**——它们约束的是**目标类型**不是**包**），此后判据回答「**谁包含谁**」：**V1** suite 登记表（`TEST_SUITES`，**9 条**）与 dispatch 派生的 suite 集合**双向**闭世界；**V2** 包集由 `driver`（`inline` 内联 ／ `delegated` **穿透** `schema::contracts` 的函数体）从源码算出，`TEST_SUITES` **只声明「从哪算」、不承担包集**（W93：同一件事 MUST NOT 两处定义）；**V3** 每个 `-p` 值 MUST 落在真实成员包名上，`HARNESS` 由 `xtask/Cargo.toml` 的 `name` **派生**而非写死，解析不了 ⇒ **具名失败**（当成「没有 `--exclude`」会让 workspace 覆盖多算一个包、把缝隙掩盖成绿的）；**V4** 每个 suite 的包集 MUST 被**单一条**门控命令覆盖——**不许用并集拼**（否则把 `--workspace` 拆成 `-p a`／`-p b`／`-p c` 三条时每条都能通过，覆盖率会在「看起来还在」的形态下被切走）；**V5** 每个成员 MUST 被这些命令的并集覆盖；**V6** CI 的每条 xtask 命令 MUST 在 dispatch 在册，**复用** `xtask-commands.mjs` 的 `dispatchSignatures`（**不写第二套解析**）；**空态 MUST 被显式断言**（W92，本轮实测出来的）：driver 标错形态时（如 `contracts` 其实是 `schema::contracts(root)` 却标成 inline）包集算成 **∅**，而 inclusion 对空集**恒真** ⇒ 补「MUST 至少解析出一条 test 命令」与「包集 MUST 非空」两条；**注释不是实参**：注释里一句 `[…]` 形状的例子曾被当成实参数组去解析（本轮新登记的注释就踩到了）⇒ 加 `stripRustComments` 且须**跟踪字符串状态**（`"https://x"` 里的 `//` 不是注释，用行正则会吃掉字符串尾巴）；
`tests/contracts/gate-coverage.test.mjs` **24 个用例**、`test-reachability` 站点 **9 → 10**、registry 逐字清单同步（**如期变红，是它该有的行为**）、**Node 套件 7 → 8**、`xtask/src/lib.rs` **+1 行登记**（含注释 6 行，Rust **零行为改动**，不改任何被测实参）；**与 W95／W96／W84 的边界实测**（改真实表 → 跑两个套件 → 从备份拷回 → `sha256` 校验）：删一条 `TEST_SUITES` ⇒ gate-coverage **4 红**／workflow **0 红**，删一条 `WORKFLOW_STEPS` ⇒ workflow **1 红**／gate-coverage **0 红**，删一条 `XTASK_COMMANDS` ⇒ xtask-commands **3 红**／gate-coverage **0 红**，删新增的 `test-reachability` 站点 ⇒ registry **2 红**／gate-coverage **0 红** ⇒ 四者**互不顶替**（分别管「被测面的包集合」／「workflow 的 step」／「`execute()` 的 CLI 命令」／「测试文件的可达性」）；**明确不做**：**不判**「每条 suite 命令 MUST 有 CI step」——`test --suite upgrade` 在 CI 执行面没有具名 step，而 KNOWLEDGE 与 workflow 的四次提交历史里**都没有**关于它的记载 ⇒ 给它配一个闭集成因就是**给未知事实贴标签**（W90：一个未知成因是一个标签，不是一个理由），本轮只把这件事作为**新发现的事实**登记进报告 §八遗留；不验「某个包里真的有 `#[test]`」（`--workspace` 对没有测试函数的包也是合法覆盖）；不验 CI 的运行结果；
见 [W97 报告](reports/2026-10-14-w97-gate-coverage.md)、[ADR 0075](adr/0075-gate-coverage.md)、`openspec/changes/archive/2026-10-14-w97-gate-coverage/`）；

**W98 换第四层对象：npm 脚本的执行面**——W95／W96／W97 管的是 CI 的 step 集合、`cargo xtask` 的命令面与 Rust 侧的包集合，而**脚本「谁调用它」**完全不在判据里（3 份 `package.json`、13 个脚本）。三个 Mutation 实证零信号（改真文件 → 真跑现有 6 个 portable 套件 → 备份拷回 → `sha256` 逐字还原）：① 往根 `package.json` 加 `"typecheck:fast": "node scripts/nowhere.mjs"`、② 把 `frontend-gate.mjs` 的 `STEPS` 里 `['apps/desktop','test']` 改成不存在的 `'tests'`、③ 加自引用 `"test:loop": "pnpm test:loop"`——三者都是 **158 passed / 0 failed**；**如实记录的反例**：M1（CI 里 `pnpm spec:validate` 拼错）**会红 2 条**，因为 ADR 0073 的 `localEvidence` marker 逐字比对抓到了，但它抓的是「**那一行文本变了**」而非「**那个脚本没有消费者了**」，**同一处文本、两种语义**；
判据（新 `scripts/contracts/npm-scripts.mjs`）：**判定单元是 `(包目录, 脚本名)` 配对**（`typecheck` 在三个包里同名）；**文档不是调用**（`.md` MUST NOT 进引用扫描面）；**自引用 MUST NOT 充当消费者**（全 `package.json` 并入扫描面，因为根包的 `pnpm --recursive typecheck` 是一条**跨包**引用）；成因闭集 **3 格**（`covered-by-driver`／`manual-alias`／`manual`，**判定域两两不同**——「冒烟」与「开发服务器」不拆，拆开会让合法改签不被发现）；`covered-by-driver` 的**递归委托只覆盖同名脚本**；把 `frontend-gate.mjs` 的**运行时拒绝静态化**（判定域**只**对驱动表那 6 项，根包其余脚本头是 `pnpm`／`openspec`／`cargo`，拿驱动表的尺子量它们是**用错了对象**）；
`tests/contracts/npm-scripts.test.mjs` **34 个用例**、`test-reachability` 站点 **10 → 11**、**Node 套件 8 → 9**、`xtask/src/lib.rs` **+1 行登记**（Rust 零行为改动，被审对象一个字符未动）；注入 **P1–P15** 全红且逐字还原，边界 **b1–b5 = 4/2/4/3/2** 与 W95／W96／W97／站点清单**互不顶替**；**两条判据缺陷是本轮测试抓出来的**：一行两条命令时贪婪正则吞掉第二条（**假阴性，危险方向**）与 `packages` 为 null 时仍被访问；
见 [W98 报告](reports/2026-10-14-w98-npm-script-surface.md)、[ADR 0076](adr/0076-npm-script-surface.md)、`openspec/changes/archive/2026-10-14-w98-npm-script-surface/`）；
（W98 就地订正：W97／W98 两段原写 `openspec/changes/<name>/`，归档后真路径在 `archive/` 下。）
**W99 换第五层对象：站点图层声明（`tier`）**——W95／W96／W97／W98 管的是 CI 的 step 集合、`cargo xtask` 的命令面、Rust 侧的包集合与 npm 脚本的执行面，而 `TEST_REGISTRATION_SITES` 每条站点的 **`tier`**（「**在哪一层跑**」）此前**只有形状检查**（`siteShapeErrors` 里的 `TEST_TIERS.includes(site.tier)`）⇒ 一个**未付代价的声明**；探针 P-A 实证（改真文件 → 真跑 7 个 portable 套件 → 备份拷回 → `sha256` 逐字还原 `f61b2c73…728c`）：把 `tests/contracts/npm-scripts.test.mjs` 的注册从 `engineering_checks` **移进** `["check","--profile","full"]` arm、站点仍声明 `tier: 'portable'` —— **192 passed / 0 failed，零信号**（顺带证明**注册点位置本身也没有守卫**：portable 面少跑一个套件，无人发现）；
判据（新 `scripts/contracts/tier-payment.mjs`）：**`tier` 的语义 MUST 先定死 =「跑它的最低一层门控」**（语义不定，反向断言无从写起），**兑付面由解析得出**（`portable` 用 `gateRegions` 的 `engineering_checks` 区域、`full` 用 `driverSteps`＋`packageScripts` 的脚本体、`ci` 用 `workflowStepsOf` 的 `run` 文本），**兑付形状由 host 派生而不留可选 `via` 字段**（host 是宿主文件 ⇒ 兑付串 = marker；否则 ⇒ `/<module>::\w+\(root/`，`registry::check(root)?;` 是实例而 marker 字面量在 `registry.rs` 里），**「出现过」≠「被调用」**（`apps/desktop` 有三个 STEP，只有 `test` 的脚本值含 `tests/*.test.mjs`），**反向断言不可省**（`full`／`ci` 的 marker MUST NOT 落在 portable 区域里，否则「混进 portable 面却声明 `ci`」是一条**合法的逃离路径**），**取值域闭世界两道**（`TIER_PAYMENTS` 键集 == `TEST_TIERS` ＋ 每个取值 ≥ 1 站点）；
**注释陷阱本层再实测一次**：`lib.rs` 第 46 行注释里写着 `tests/contracts/descriptor.test.mjs` ⇒ `engineering_checks` 区域**原文含、剥后不含** ⇒ **消费 `gateRegions` 的一方 MUST 自己 `stripRustComments`**（`gateRegions` 有意不剥），否则两个 `ci` 站点被那条注释**自我满足**；
`tests/contracts/tier-payment.test.mjs` **22 个用例**、`test-reachability` 站点 **11 → 12**、**Node 套件 9 → 10**（portable 面 **192 → 214**）、`xtask/src/lib.rs` **+1 行登记 + 一段注释**（Rust 零行为改动，**被审对象一个字符未动**）；注入 **P1–P6** 全红且逐字还原（`lib.rs` `4ac2bbc1…9e05`、`foundation.yml` `2f46d5f5…8c1c`），边界（W84／W95／W96／W97／W98／W99）= P1 `0/0/0/0/0/3`、P2 `1/0/0/0/0/3`、P3 `0/0/2/0/0/3`、P4 `0/0/0/0/0/3`、P5 `0/0/0/0/0/3`、P6 `0/2/0/0/0/0` **互不顶替**；**本轮另踩到一个流程缺陷并当场修掉**：探针循环若在**上一次被中断的**残留改动上取备份，`RESTORE OK` 会退化成「把坏状态备份拷回」的**假绿** ⇒ **每轮 MUST 先按索引复原并断言干净，再取备份**；**如实披露**：`portable` 的拒否靠**剥离注释后的文字域**而非「marker 是否为真实调用」（有意的宽松），且「具名 step」近乎恒真；
见 [W99 报告](reports/2026-10-14-w99-tier-payment.md)、[ADR 0077](adr/0077-tier-payment.md)、`openspec/changes/archive/2026-10-14-w99-tier-payment/`）；
**W100 补「判定的执行配置面」——跑不跑、在哪儿跑、失败了算不算数**：前八轮各补**一个字段/一个集合**（`repositoryFiles` → `readTrackedText` → W94 两张事实表 → W95 `gateSources` → W96 `gateRegions` → W97 包集合 → W98 脚本执行面 → W99 站点层级声明），本轮补的是一个**二维面**（`matrix` 的轴 × 每步的 `if:`）**加**一个**开关**（`continue-on-error`）；W95 的解析器只产 `{identity, condition, run}`，`matrix`/`continue-on-error` **根本不进判定域**、`condition` 只被 `diagnostic` 分支读过一次 ⇒ 六个探针（P-A1／A2／A3／A4／A6／B1）8 套件**全 `[0,…]` 零信号**，P-A5（删诊断步 `if: failure()`）红 2 条作**对照组**（证明不是判据整体失效）；**最危险的一个是矩阵**：`os: [a, b]` → `[b]` 之后两条 Linux-only 步（含三语言契约套件）**永远不跑**，而「21 个步都在册、身份都在、`kind` 都在闭集里」——**每一格都还是绿的**，CI 也绿；
判据（新 `scripts/contracts/step-config.mjs`）：**可达性 MUST 是集合级、MUST NOT 是字段级**（`platformLegsOf` 返回**执行平台腿列表**；`if: runner.os == 'macOS'` 在矩阵没有 macOS 时返回**空列表**——「写了条件」与「会跑」是两回事），**两层取值域拒否、合并不了一处**（`runner.os == 'FreeBSD'` ⇒ 取值域；`runner.os == 'macOS'` 而矩阵没有它 ⇒ 集合为空；`matrix.os: []` ⇒ **声明本身空洞**；合并后错误消息就分不清「不存在的平台」与「矩阵里没有这个平台」），**失败语义 MUST 与角色一致且双向**（`local`／`ci-only` MUST NOT 带 `continue-on-error`——判定的结论必须能红，否则是**装饰**；`diagnostic` MUST 带——诊断的问题不得**替换**它所转译的那次失败的结论；仓库里那句「保证诊断自身的问题不会掩盖或替换原始失败的结论」是**散文**，**注释不执行任何东西、判据才是兑付**），**成因与条件 MUST 互相兑现且双向**（`platform-toolchain` 若没有平台限制，「它需要特定平台」在 CI 上**没有任何可见后果**；反过来给与平台无关的成因加平台条件会让该步在别的平台**静默不跑**；比较用 **OS 族**而非标签计数），**形状的支持集 MUST 按实测的平台事实写**（`sudo` 的支持集**不是** `['Linux']`——macOS runner 也有 `sudo`，写成 `['Linux']` 会在 macOS 矩阵下**误报一个正确的配置**），**`run` 要扫整段而非首行**（`sudo apt-get update && sudo apt-get install …` 里 `apt-get` 在 `&&` 之后，只用首行会让 `debian-package-manager` 这一格**零实例**），**非空洞要求刻意不同（规则表 vs 字典）**（`CONDITION_SHAPES`／`PLATFORM_COMMAND_SHAPES` 每格 MUST ≥ 1 实例；`RUNNER_OS_VALUES`／`RUNNER_LABEL_PREFIXES` 是**平台事实的字典**，只要求矩阵里出现过的标签可分类）；
解析器**只留一份定义却产出两个视图**（`workflowJobsOf` 给 job 视图——`matrix` 是 **job 的属性**不是 step 的；`workflowStepsOf` 在原有三字段上**增补** `matrix`／`continueOnError`，W95 的 37 个用例全部不变）；
`tests/contracts/step-config.test.mjs` **15 个用例**、`test-reachability` 站点 **12 → 13**、**Node 套件 10 → 11**（portable 面 **214 → 229**）、`xtask/src/lib.rs` **+1 行登记 + 一段注释**（Rust 零行为改动，**被审对象 `foundation.yml` 与 `WORKFLOW_STEPS` 的 21 条一个字符未动**）；注入 **V1–V11** 全部真改文件、真跑 9 套件、逐字节还原（`foundation.yml` `2f46d5f5…8c1c` 前后一致），边界（W84／W95／W96／W97／W98／W99／W100）= V1 `0/0/0/0/0/0/3`、V2 `0/0/0/0/0/0/3`、V3 `0/0/0/0/0/0/4`、V4 `0/0/0/0/0/0/2`、V5 `0/0/0/0/0/0/2`、V6 `0/0/0/0/1†/0/2`、V7 `0/0/0/0/0/0/2`、V8 `0/2/0/0/0/0/3`、V9 `0/0/0/0/0/0/2`、V10 `0/0/0/0/0/0/3`、V11 `0/4/0/1†/0/0/1†`（† = **夹具前提被扰动**的假红）；
**本轮新增两条探针陷阱并印证一条旧教训**：① Python `Path.write_text` 在 Windows 上把 `\n` 翻成 `\r\n` ⇒ 破坏夹具里所有含 `\n` 的字面锚点、探针**自己制造红**（修法＝`read_bytes`／`write_bytes` 逐字节写入 + 断言 `\r` 计数不变）；② **某些步名被测试当作夹具锚点**（`Kernel registration and binding` 在 `workflow.test.mjs` 里出现 **11** 次）⇒ 对它们注入会**扰动夹具**、产生假红（修法＝探针选零命中的步）；③ **跨套件红 MUST 先确认前提**（V6／V11 除本判据外还打红了别的套件，根因是**那些用例的 `replace` 锚点已被探针改掉** ⇒ 注入变成 no-op、断言前提没了——**不是判据在响**，V11 上 `stepConfigErrors` 返回 `[]` 确实沉默）；
**明确不做**：不验测试真的能跑通；不实现 GitHub 的 `if:` 求值语义（只做**闭形状**分类，`always()`／`success()`／`github.event_name == …`／`!cancelled()` 一律**具名拒绝**，拒否方向落在**假阳性**）；不判 `infra` 步的 `continue-on-error`（环境准备失败会让下游判定步失败，是**自曝**而非静默）；**「步身份 ↔ 判定目标」的绑定在本轮仍未管**（P-B1：把判定步的 `run` 换成另一条**同样像判定**的命令零信号，ADR 0075 只做形状级判定）——**W101 已兑付**（`target` 与 `run` 解析双向对账）；R5 是形状级且会扫到 `run` 里的注释文本；
见 [W100 报告](reports/2026-10-14-w100-step-configuration.md)、[ADR 0078](adr/0078-step-configuration.md)、`openspec/changes/archive/2026-10-14-w100-step-configuration/`）；
**W101 换第十层对象：判定步的「目标绑定」——这一步跑的到底是哪个目标**——而这一次换的不是又一个字段或集合，而是**一条声明与它实际跑的对象的配对**：前九轮补的全是**集合层**（`repositoryFiles` → `readTrackedText` → W94 两张事实表 → W95 `gateSources` → W96 `gateRegions` → W97 包集合 → W98 脚本执行面 → W99 站点层级声明 → W100 执行配置面），而**集合层对「配对」是瞎的**——W95 的在册条目只声明 `{host, identity, kind}`，**`identity` 是名字、不是目标**，`- name: API Provider transport and retry…` 与 `run: cargo xtask test --suite provider` 之间**没有任何断言**；实测（改真文件、真跑 9 个 portable 套件、逐字节还原、`sha256` 逐字一致，基线 229/0）：`--suite hosts` 与 `--suite session` **互换**、`Scheduling…` 改跑 `--suite provider`（scheduler 在 CI 消失、provider 跑两遍）、`Knowledge…` 改跑 `--suite storage`、**把 provider 判定步整条改跑 `cargo xtask check --secrets`** —— **全部零信号**，而两个「看似有信号」的探针（改 profile、`schema --check` → `schema`）红的其实是 W97 一条**越界断言**（钉 `check --profile full` 与 `schema --check` 两个**具体串**），它与 W97 **自己的边界声明**（「不验签名的取值」）矛盾，既**假阳性**又**假阴性**；
判据（新 `scripts/contracts/step-target.mjs`）：**`target` 住条目自己身上、MUST NOT 另开一张表**（一个 step 是一个对象，另开表就是同一件事的第二处定义），**钉取值 ≠ 钉形状**（W96 管「入口的**形状**」，W101 管「这一步调用的是哪一个**入口实例**」——对象不同，两个答案都必要），**判据的输入 MUST 是「这一步自己的 `run`」，且 MUST 先按 shell 段界（`&&`／`||`／`;`／`|`／换行）拆段**（`… --suite kernel && … check --secrets` 里两条命令**都会被执行**，「一行取一条」会让第二条判定**静默逃出**目标绑定——**假阴性方向，危险**），**`infra`／`diagnostic` MUST 双向**（不声明目标 **且** 解析出**零个**——单向是装饰，真正的后门是「把判定塞进环境准备」；W95 那条同目的检查**只看首行**、只认 5 个正则，本条是**整段解析**），**对账 MUST 是双向集合相等**（解析出而没声明＝目标被悄悄换掉；声明了而没解析出＝凭据是空话；判定单元是 **`(shape, value)`** 而非裸值——W91：同名 ≠ 同一个），**判分由在册条目驱动、不重复报 W95 的判决**（未知 `kind`／已消失的步／重复身份一律跳过 ⇒ 本判据对**改步名沉默**，实测 C1 返回 `[]` 而 W95 报 2 条），**越界断言就地收回形状级**（W97 那条改为 `/^check --profile \S+$/` 与 `/^schema(?: --check)?$/`，取值绑定只留 W101 一处）；
解析器**只留一份**：`targetsOf` 的 `xtask` 那一支**调用** W97 的 `ciXtaskCommands`（剥壳规则抽成共享的 `stripShellSyntax`、行为一字不变），MUST NOT 写第二份剥壳逻辑；
`tests/contracts/step-target.test.mjs` **16 个用例**、`test-reachability` 站点 **13 → 14**、**Node 套件 11 → 12**（portable 面 **229 → 245**）、`xtask/src/lib.rs` **+1 行登记 + 一段注释**（Rust 零行为改动、**被审对象 `foundation.yml` 一个字符未动**、`WORKFLOW_STEPS` 只**增补** `target`）；注入 **V1–V11** 全部真改文件、真跑 10 套件、逐字节还原（`foundation.yml` `2f46d5f5…8c1c` 前后一致），边界（W84／W95／W96／W97／W98／W99／W100／W101）= V1–V5 与 V8–V10 均 `0/0/0/0/0/0/0/0/0/2`（**只有 W101 一个判据在响**）、V6 `0/0/0/2/0/0/0/0/2/2`、V7 `0/0/0/2/0/0/5/0/1/2`、V11 `0/0/0/0/0/1/0/0/0/3`、C1 `0/0/0/2/0/0/0/0/1/2`（本判据 `[]` **沉默**，其余全是「前提：W95 一致」被扰动）；
**同族用例的前提构造 MUST 遍历站点表自己的键**（本轮新增一个站点一次让**三条既有用例**变红：`registry`／`tier-payment`／`step-config` 的可达性正向前提——根因是 W99／W100 把前提写成 `new Set([...tracked, '<自己那一轮的文件>'])`，**前提跟着轮次走而不是跟着站点表走**；修法是导出 `declaredMarkerPaths()` 并让前提改用它）；
**本轮三条探针方法论**：① **第一轮探针的红大多不是判据在响、是夹具锚点被扰动**（`Kernel registration and binding` 那一整段 `name+run` 就是 `workflow.test.mjs` 的锚点，一改它 `.replace()` 匹配不到、注入变 no-op、用例因**前提没了**而红）⇒ 选样本前 MUST 先统计命中次数；② **别把「身份被顺带改掉」当成「目标被改」**（无 `name` 的步其身份**就是** `run` 首行，改它会**同时**触发 W95 两条——实测 V7 的 W101 判据返回 `[]`，红的是 W95 与 W98）；③ **跨套件红 MUST 逐条读 `not ok` 与它的 assertion message**；
**明确不做 / 如实披露**：不剥 `run` 里的 shell 注释（W97 的既有边界，假阳性方向安全）；不实现 shell 语义（变量展开、条件分支 ⇒ `if`／`for` 包裹的命令被当成**无条件目标**）；不判目标在矩阵各腿上的等价性（W100 的对象）；每个形状的**实例数不钉**（W92 的教训）；
见 [W101 报告](reports/2026-10-14-w101-step-target-binding.md)、[ADR 0079](adr/0079-step-target-binding.md)、`openspec/changes/archive/2026-10-14-w101-step-target-binding/`）；
**W102 换第十一层对象：workflow 的「触发面」`on:`——门控什么时候跑**——前十一轮补的全是「workflow **里面**」的层（步集 → 命令面 → 包集合 → 脚本面 → 站点层级 → 执行配置 → 目标绑定），而「这个 workflow **什么时候会跑**」**不在任何判定域内**：`workflowJobsOf(text)` **只读 `doc?.jobs`、从不读 `doc?.on`**，全仓 `grep`「`.on`／`trigger`／`pull_request`／`branches:`」在 `scripts/contracts/*.mjs` 与 `tests/**` 下**零命中** ⇒ 它是 W95–W101 **全部判定的前提**，而这个前提**没有任何判据**；实测（改真文件、真跑 10 个 portable 套件、逐字节还原、`sha256` 逐字一致，基线 245/0）：删掉 `pull_request`（PR 不再被门控，P-C）、整个 `on:` 缩成仅 `workflow_dispatch`（push/PR 都不再触发，P-D）、`push` 限定到一个**不存在**的分支（push 事实上不再触发，P-E）—— **全部 `[0,…]` 零信号**；这三条不是「漏了一个字段」，而是**让整套门控静默地不再运行**，而所有步层判据照样全绿——仓库里对此**只有一句散文**（「workflow 有 `on: push`，每次 push 都已自动触发」，`AGENTS.md:651`／本文件 `:541`）；
判据（新 `scripts/contracts/workflow-triggers.mjs`）：**在册表 `WORKFLOW_TRIGGERS` 单独一份、MUST NOT 塞进 `WORKFLOW_STEPS`**（触发器**不是任何一个 step 的属性**，而是整个 job 集的前置条件——对照 W101 决定 1 的判据是「它是不是这个对象的属性」），**事件集双向闭世界**，**过滤器双向对账且判定单元是 `(event, filter-key)` 而非裸键名**（`branches` 在 `push` 与 `pull_request` 上是**两个可分别篡改的过滤器**，按裸名比较看不见互换——W91：同名 ≠ 同一个），**至少一条自动触发在在册侧与解析侧各自断言**（双向闭世界让两侧**大多数情况**同真同假、但**不是所有情况**：补上 `workflow_dispatch` 同时删掉 `push` ⇒ 事件集对账成立而解析侧仍须红），**事件名是闭世界**（`AUTOMATIC_EVENTS` ∪ `MANUAL_EVENTS`、**不相交**）＋**`kind` 由事件表推导、MUST NOT 成为在册字段**（结构蕴含者不得再具名一次；手写一定会漂移，而漂移方向恰好是「把手动触发当成自动触发」⇒ **假阴性**），**过滤器键闭集**＋取值 MUST 是非空字符串数组，**解析侧只认形状、判定侧才认域**（域检查塞进解析器会让一个笔误 `branch:` 少个 `s` 把**整个触发面**判成「读不懂」），**缺输入／空注册表／`on:` 缺失或空／事件重名／不可解析 ⇒ 具名失败**，**条目字段集闭世界**（「`kind` 不存」这条决定的**兑现物**——探针 P-B5 实测：给一个条目**手写** `kind: 'automatic'` 时判据**一个字都不说**，那不是少报，而是**一条没人会读的声明静静地挂在表上**，正是母题的反面；⇒ 键集 MUST 恰好等于 `TRIGGER_FIELDS = ['host','event','filters']`，错拼的 `filter` 同理）；⚠️ **「除手动表以外都算自动」是错的**——那样一个**拼错的事件名**（`pus`）会被推导成自动触发 ⇒「至少一个自动触发」在一个**永不触发**的 workflow 上通过（**假阴性，最危险的方向**）；⚠️ **层级差是立论核心**：W100 已在「**步**」这层判了「会不会跑」，但它的输入是 `job.strategy.matrix` × `step.if` ⇒ **读不到 `on:`**，一个 workflow 可以**每个步都「会跑」**而整个 workflow **永不触发**；
形状域（实测，`yaml` v2.9.1）：`on:` 三写法（`on: push`／`on: [push, pull_request]`／映射）都归一化，**`on` 是字符串键、不是布尔 `true`**（`Object.keys(doc)` 为 `['on']` ⇒ `doc.on` 可靠）；事件配置 MUST 是 `null` 或「值为**非空字符串数组**的映射」，`schedule: [{cron}]`（值=数组）与 `workflow_dispatch: {inputs: …}`（值=对象）⇒ 解析器**抛具名错误**（域外 ⇒ 具名，MUST NOT 静默降级）；
`tests/contracts/workflow-triggers.test.mjs` **15 个用例**、`test-reachability` 站点 **14 → 15**、**Node 套件 12 → 13**（portable 面 **245 → 260**）、`xtask/src/lib.rs` **+11 行**（4 行登记 + 7 行注释；登记行超出 rustfmt 行宽 ⇒ 由 `cargo fmt` 折行）（Rust 零行为改动、**被审对象 `foundation.yml` 一个字符未动**）；注入 **P-A1–P-A8 + P-B1–P-B5（13 条）+ 1 条等价改写对照** 全部真改文件、真跑 **11** 套件、逐字节还原；**判据直调**（不依赖测试管线）的边界矩阵（W95／W100／W101／W102）**每一条注入都是 `W95=0 / W100=0 / W101=0 / W102≥1`**（P-A2 4 条、P-A4／P-B3／P-B4 2 条、其余 1–3 条；两文件 `sha256` 前后一致、`CR=0` 不变——`foundation.yml` `2f46d5f5…8c1c`、`workflow-triggers.mjs` `ddb0c886…e67b`），**P-A8（`on:` 等价改写为列表写法）四个判据全 `0`**；
**本轮再次实测到「夹具锚点脆」这一类假红**：P-A8 第一次跑出 2 条红，读 `not ok` 后确认**不是判据在响**——两条正交性用例的锚点是字面串 `'  pull_request:\n'`，`on:` 一换成列表写法就**匹配不到** ⇒ 用例因**前提没了**而红（W101 §2.2 的同型）；**处置 = 修前提**（写一个覆盖两种写法的 `withoutPullRequest()`，第三种写法出现时**具名失败**）、**MUST NOT 改断言**（铁律一）；
**本轮就地订正一处不实陈述（活文档）**：`scripts/contracts/test-reachability.mjs` 的台账注释原文写「实测 **9** 个测试文件全部落在某个站点的覆盖集里」，随站点增补**早已不实**，且正是「**易漂移的计数 MUST NOT 进活文档**」的禁令 ⇒ 改为**不钉数字**的表述（⚠️ 同形不同义：[ADR 0062](adr/0062-test-reachability-closure.md)／`AGENTS.md` 与本文档的 W84 段里的「七个站点」是**关于 W84 那一轮**的记录，**不订正**）；
**明确不做 / 如实披露**：当前仓库的 `on:` **没有任何过滤器** ⇒ 过滤器对账的单元集合在真实仓库上是**空集**，其非空洞由**合成世界**（覆盖一个带过滤器的单元 + 一个裸事件）与**注入用例**（P-A3／P-A4／P-B2）共同证明；**不判事件配置**（`workflow_dispatch.inputs`／`schedule.cron`，出现即具名失败）；**不判分支/路径是否真的存在**（那要读 refs，且宿主瞬态 MUST NOT 改变结论）；**不判 `permissions:`／`concurrency:`／`env:`**（workflow 头部是各自独立的一层）；**P-A／P-B／P-F 的跨步数据传递缝本轮不裁**（门控日志写方 `tee "$RUNNER_TEMP/nai-gate.log"` 与读方 `ci-diagnose.mjs "$RUNNER_TEMP/nai-gate.log"` 是两处独立字符串、无对账 ⇒ 登记为遗留）；
见 [W102 报告](reports/2026-10-14-w102-workflow-trigger-surface.md)、[ADR 0080](adr/0080-workflow-trigger-surface.md)、`openspec/changes/archive/2026-10-14-w102-workflow-trigger-surface/`）；
**W103 交付 H15 的 runtime 接线：把 W66 的判定面接上真实执行体**——`evaluate_observation` 此前**在生产代码里零调用方**（`grep -rn 'evaluate_observation\|ObservationRecord\|ObservationPolicy' crates/ apps/` 只命中 `crates/nai-kernel/tests/*.rs`），而 W66 模块文档自己写着「Appending it to the actual hash chain in `nai-storage` is runtime wiring and is **not** claimed here」；于是「一条被拒的记录会不会照样进链」「进链的载荷是不是判定输出的脱敏材料」两条**无法被判**——缝型与 W54（桌面壳只有配置没有壳）、W68（讲品循环只有判定没有循环）同型：**判定面存在、执行体不存在**，「有判定面」与「有执行体」是**两件事**（前者是后者的必要条件，不是充分条件）；
落点 `crates/nai-runtime`（**推出来的**不是偏好：接线要同时看见 `nai-kernel` 的判定与 `nai-storage` 的只追加链，而该 crate 同时依赖两者；放 kernel 会引入 kernel→storage 越界依赖、放 storage 会让存储层认识 harness 的领域类型 ⇒ `cargo xtask check-deps` 会红），**零新增依赖**；
接口 `Composition::record_observation(record, policy)`：**判定与追加合并为一个入口**（不暴露「先 `evaluate` 再 `append`」两个出口——那会把「不许追加未判定的记录」推给每个调用方，一个人忘了就破了而**测试看不出来**，即 W92/W93「把门槛交给被审者自己填」在**接口层**的又一实例）；
**runtime 是传输者、不是加工者**：可落日志 ⇒ 追加载荷**恰为**判定输出的脱敏材料（层标签 + `verdict.redacted` + `verdict.redacted_viewer`），MUST NOT 取 `record.fields`、MUST NOT 添加任何判定**没审过**的字段 ⇒ **不带** `record.subject`（判定只扫 `fields`，`subject` 永不被审 ⇒ 带它等于开一条「凭据从 `subject` 溜进日志」的旁路；标识性材料本就在 `fields` 里）——把未审的部分补进结果不是「补全」，而是把判定**扩不到的地方**变成**默认可信**；不可落日志 ⇒ `ObservationRefusal{layer, rejections, redacted}`，**一个字节都不落盘**，且返回类型是枚举 ⇒「已落日志」与「已拒绝」**类型上**可分（铁律二）；`DecisionKind::Observation` 是 telemetry 级（`criticality()` 既有口径，未改）；
`crates/nai-runtime/tests/observation.rs` **8 项** + **四组非空洞注入**（真改 `observation.rs`、真跑、逐字节还原、`sha256` 一致）：I1 载荷改取 `record.fields` ⇒ **1 条红**、I2 拒绝分支不再早退 ⇒ **4 条红**、I3 只接一类 layer ⇒ **5 条红**、I4 载荷被 `record.subject` 富化 ⇒ **1 条红**；⚠️ **I3 的样本定位 MUST NOT 按「态」定位**（W92）：五类的断言遍历 `OBSERVATION_LAYERS` **自己**，MUST NOT 遍历手写的层名清单；⚠️ **I4 是设计选择带出来的守卫**——样本不是「凭据藏在字段里」（那会被判定拦住、与 runtime 无关），而是**凭据藏在 `subject` 里而字段干净**（判定放行、runtime 若富化就泄漏），正是能**区分两种实现**的那一例；
`composition.rs` **+2 行注释 + 1 处可见性**（`next_trace` 放宽到 `pub(crate)`——复用而非复制一份格式，[ADR 0064](adr/0064-openapi-document-set-closure.md)「一处定义、两处使用」）、`lib.rs` **+2 行**；规格 `runtime-composition` **+2 added**、`agent-harness` **1 处 modified**（W66 那条需求末句 **1:1 行替换**，其余四段场景逐字不动）；`evaluate_observation` 的**判定规则一行未改**；
**本轮避开先做 O05（升级数据源）**：它以「体量更小、还能解锁 O02」排在建议顺序首位，但 O05 要给 `/upgrades/plan|execute|rollback`（`schemas/openapi/control.yaml:158/160/162`，已声明、control-api 零实现）接数据源 ⇒ **必然改 OpenAPI 契约** ⇒ 必然触发 `scripts/contracts/generate.mjs` 再生三语言产物，而该再生的校验入口 `cargo xtask schema --check` 在宿主机**跑不了**（`spawnSync(process.execPath)` 报 `EBUSY`，managed/system node 均复现）——**CI-only** ⇒ **「本机验不了的改动」不满足「可自主推进」的定义**（「小」不是判据，「本机可验证」才是）；H15 **零契约改动、本机可全程验证**，故本轮先做它；
**明确不做 / 如实披露**：**H15 保持 `pending`**——本轮可测的是「判定**之后**那一步真的发生且形态正确」，而**五类观测的真实产生者**（装配裁剪、意图判定、记忆读写、工具调用、缓存命中）**仍未接线**，属 **H01/H02/H03/H04/B07** ⇒ 报告 MUST NOT 出现「五类观测已进决策日志」的措辞；降级侧（`evaluate_degradation` → `CapabilityView` 与界面）**不做**，属 H17 的另一轮；不加便利谓词（枚举本身已可区分，再加一个 `is_logged()` 就是**同一件事两处定义**）；
见 [W103 报告](reports/2026-10-14-w103-observation-log-wiring.md)、[ADR 0081](adr/0081-observation-log-wiring.md)、`openspec/changes/archive/2026-10-14-w103-observation-log-wiring/`）；
轨道二的自备资源**已有真实凭据落地**（文本／语音两条真实链路经本栈走通并产出真值证据，文本模型标准化为 `agnes-2.5-flash`）；剩余 **O01**（**W49 已交付判定机制**；仍需授权的演示形象内容、示例知识与场景正文、一键连通的真实接线，以及约 10 分钟首句演练与约 30 分钟真实输出验证的**人工执行**）、
**O02/O05**（UI 验收，按既有惯例 `pending`；**O05 的呈现层 W49 已落地但未接入界面**；**O02 的「显示最终文本」W51 已在逻辑面满足**——存储新增 `display_text` 列、控制面载荷携带、界面显示并具名缺文本，但真实候选来源/桌面渲染/生产 root 接线未接，故仍 `pending`）与阻塞项 **B01**（**判定机制、载荷载体、参考答案判据与评估执行体均已就位**；**W50 已登记外部语料素材来源**——LiveChat 供「问题措辞」，素材≠题集、不使门槛满足；缺 100 题集内容与真实知识库内容，均为外部投入）、**B02/D12**（模型与目标机证据）、
**O03**（M0b 定案与真机 S09）、**O04**（干净 Windows 安装、真实音频设备变更与真实回退；安装侧已由 `nai-upgrade-core` 覆盖）、
**P01**（官方 SDK 与生产宿主；判定机制已由 W35 交付，D13）均需外部条件。
（**W46 已补一处登记缺口**：基线把开放平台与技能市场的 M01–M18 列为「唯一验收编号体系」的一部分（§37.5/§38.10，且 §1.4 明写
R1 含 `M01–M07、M13–M16、M18`、R2 含 `M08–M12、M17`），而注册表一条未列、id 家族白名单 `^(S|R|A|B|O|P|X)[0-9]{2}$` 也不含 `M`。
现已登记 18 条 `pending`（在册未开始）并扩白名单、加家族守卫；**不改任何既有 status**。见
[报告](reports/2026-10-11-w46-register-m-series.md)。）
仓库内仍可控的剩余缺口：**S08 的真实签名链**（**W47 已消除「SBOM」这个无定义空位**——立 `supply-chain-sbom`
规格并落地 `cargo xtask sbom`：CycloneDX 1.5、零新增依赖、离线、逐字节确定，产物自带范围声明；
但基线同样要求的**依赖漏洞与许可政策审计**（需 advisory 数据源与允许/拒绝清单）仍缺，故 **S08 保持 `implemented` 不升级**。
见 [报告](reports/2026-10-11-w47-sbom-supply-chain.md) 与 [ADR 0043](adr/0043-sbom-generation-and-scope.md)）；
**ubuntu 侧 CI 的间歇性失败**（W42 登记事实、W43 补上观测通道；**W44 由该通道首次真实捕获**，失败已定位到**测试级**——
`halt_during_media_drill_prewarm_never_commits_a_frame`，且该测试为 Linux-only，故「本机 Windows 从未复现」属**结构性必然**；
但**根因类别已定**：推送后该 run 在 ubuntu 上再次失败，新脚本产出 **11 条注解全部是信号**且**无截断警示**，
并给出精确到行的根因——`panicked at apps/engine/tests/engine.rs:446:5`，即**第二个**断言
（halt 后决策日志不得再出现 `media_drill_committed`），**不是** `halt_and_wait` 的 15 s 上限、**不是 hang**；
机制是 `Engine::start` 返回后测试才写 halt 文件，而 supervision 线程此时**可能已把 drill 跑完并提交了帧** ⇒
**halt 与 drill 的时序竞态**。**W48 已修**（**不放宽断言**：给被测 render-worker 一个确定性的 prewarm 阻塞点——
把首个 avatar 素材换成**无写端命名管道**使 worker 钉死在 prewarm，且**等到 worker 进程真的被派生**才发 halt；
断言与决策链校验一字不改。该测试与夹具均为 Linux-only，本机门控**不能**证明修法成立，**以 CI ubuntu 结论为准**）；
**截断成因仍未定**）。
同日 `064d754`（**只改文档**）的 run 为 **ubuntu `success` / windows `failure`**：同一份 Rust 代码在 ubuntu 上时红时绿
（`ca47168` 红、`064d754` 绿）⇒ 非确定性再添一例；**windows 侧失败是 10-10 以来首次**，落在 `crates/nai-runtime` 的 4 个测试上
（`StorageError { DeadlineExceeded, "operation stopped" }` / `{ PermissionDenied, "scope permission missing" }`）⇒
与 ubuntu 侧不同测试、不同根因，**但同属「并行 + 共享资源 + 慢主机」下的时序脆弱**。
**〔W70 订正〕** 上面这句「同属…时序脆弱」是**当时的表征，不是根因**。W70 逐条核实后改判为**两个可机械证明的缺陷**：
ubuntu 那族**是安全缺陷**（一次微秒级、会自清除的共享会话锁竞争被当成故障 ⇒ 监督循环永久终止 ⇒ keeper 被杀不再被撤权），
windows 那族**是预算与工作量不匹配**（全新数据根上的全链迁移被挤进 5 s 的逐次调用预算）。
两者都已按「瞬态条件 MUST NOT 改变结论」修掉，详见 W70 段与
[W70 报告](reports/2026-10-12-w70-transient-host-conditions.md)。
**把前端纳入工程门控**已由 W41 关闭（`check --profile full` 覆盖两包 typecheck/build、桌面包单测与 `tests/ui`），
其**流水线接线**已由 W42 关闭（CI 两个 job 统一执行 `full`，此前 20 项前端测试在 CI 中从不运行）。

### W104 装配判定接上真实哈希链（H02 runtime 接线）

**W104 交付 H02 的 runtime 接线：把 W69 的判定面接上真实执行体**——`rebuild_assembly` 此前**在生产代码里零调用方**
（`grep -rn 'rebuild_assembly\|AssemblyRecord\|LoggedFragment' crates/ apps/` 只命中 `crates/nai-kernel/tests/*.rs`），
而 W69 模块文档与 `docs/kernel.md` 自己写着「把装配记录追加进 `nai-storage` 的哈希链……是 runtime 与证据生产侧的事」；
于是「一次被判可重建的装配会不会照样被写进链」「进链的载荷能否**只靠链**重排出同一段片段序列」两条**无法被判**
——缝型与 W103（H15）、W54（桌面壳）、W68（讲品循环）同型：**判定面存在、执行体不存在**。

**实现**：新增 `crates/nai-runtime/src/assembly.rs`——`record_assembly` 是「判定 + 追加」的**唯一**入口
（不暴露两个出口，否则不变量退化成调用方的纪律）；可重建 ⇒ 追加一条 `DecisionKind::Assembly` 条目，
载荷**恰为**判定放行的那一份（按**记录进入顺序**的片段 `id`／来源标识／**字面正文** + 模型/提示词版本），
`content` MUST NOT 为空、MUST NOT 是「指向当时内存的指针」；不可重建 ⇒ `AssemblyRefusal` 具名拒绝、
**一个字节都不落盘**。`rebuild_assembly_from_log` 是**只读**的另一半：读回 `assembly` 条目、按**日志自身顺序**
解出片段、交给**同一个** `rebuild_assembly`（判定是**调用**、不是复写），映射为 owned 的 `AssemblyRebuild`。
`tests/assembly.rs` **12 项**，含**遍历 `RebuildRejection::ALL`** 的非空洞守卫（样本构造函数对拒绝枚举
**穷尽 match** ⇒ kernel 加变体而 runtime 未覆盖即**编译失败**）。

**本轮最重要的实测发现——种类是两处定义**：`migrations/sqlite/0005-decision-log.sql` 把种类写成
`CHECK(kind IN(…12 个…))`，与 Rust 的 `DecisionKind` 枚举构成**同一件事的两处定义**。只改枚举不改 CHECK ⇒
插入被 schema 拒绝，且**不响亮**：telemetry 的「写失败 ⇒ 进有界缓冲」策略让条目静静躺在内存里
（`ack.persisted == false`）。**首跑即复现**（3 个用例红在 `persisted` 与「日志里没有 assembly 行」）。
⇒ 新增迁移 `0007-decision-log-assembly-kind.sql`：SQLite 不能就地改 CHECK，故**逐列重建**该表、
`INSERT … SELECT` **逐字复制**既有行（含四个哈希列与 `seq`）、`DROP` 旧表、`ALTER … RENAME` 回原名、
重建索引与两个只追加触发器；链不受影响（`entry_hash` 的 preimage 不含表名）。`migration::VERSION` 6 → 7。
**升级路径实测**：`migration::tests::version_six_upgrade_preserves_the_decision_chain_and_accepts_the_assembly_kind`
先在 v6 库上**证明旧 CHECK 拒绝 `assembly`**，再升级，然后断言既有行逐字保留 + 新种类被接受 + `DELETE` 仍被拒。

**连带的版本号面**：`backup.schema.json` 的 `db_schema_version` 与 `migration::VERSION` 成对（ADR 0045）⇒
同步 schema const、其 TS 生成物、本地契约测试样本（并把「紧邻上一版」负例由 5 改 6）、清单断言，共四处。
⚠️ **如实披露**：`db_schema_version` 属 `TS_GENERATED_SOURCES`，再生入口 `cargo xtask schema --check`
（→ `scripts/contracts/generate.mjs`，内部 `spawnSync(process.execPath)`）在宿主机 `EBUSY`、**本机跑不了**。
生成物手工同步**一个 token**，依据是**已提交的一对**（schema 的 `const: 6` 与 `backup.ts` 的
`db_schema_version: 6;` 逐字对应）⇒ 该不变量当前成立，手工同步保持它成立；由 CI 的 `schema --check` 复核。
这不是把本机验不了的改动当成已达标，而是**把不可再生面压缩到一个 token 并明说**。

**非空洞注入五组**（真改文件、真跑、逐字节还原、`sha256` 一致、复跑基线 4/4 与 12/12 全绿）：
I1 载荷 `content` 落 `null` ⇒ **5 红**；I2 拒绝分支不再早退 ⇒ **7 红**；I3 片段按 id 排序落盘 ⇒ **1 红**；
I4 载荷漏 `model_version` ⇒ **1 红**；I5 迁移 CHECK 去掉 `assembly` ⇒ storage **1 红** + runtime **4 红**。
⚠️ **两组注入逼出了两处测试缺口并已补齐**：I3——原往返用例用**升序** id，排序实现与忠实实现不可分
⇒ 新增 `the_log_preserves_the_entry_order_rather_than_re_sorting_it`（非升序 id）；I4——原先**无断言**
钉住载荷携带版本号 ⇒ 在载荷形状用例补两条断言。**没有这两处修补，I3/I4 都会是零信号。**

⚠️ **归档当场逼出一个真实缺陷——校验面错位**：`openspec validate <change>` **只**校验变更自身的 delta 结构，
**不施加** spec 级的「需求正文 **> 500 字符**」规则 ⇒ `agent-harness` 那条 MODIFIED 需求被追加句从 **424**
推到 **652**，**归档前照样报 `is valid`**，归档后第一条 `validate --specs` 立刻 **1 红**。
根因：`pnpm spec:validate`（= `openspec validate --all --strict`）与 `openspec validate --archived` 在本仓属
**`not-in-profile`**（`scripts/contracts/workflow-steps.mjs` 明写「本机能跑、没接进 `check` profile」）——
**门控不跑、CI 跑**（`.github/workflows/foundation.yml`）⇒ 不补跑就会红在 CI。
处置＝把追加句压到房风格最短形式，**活 spec 与归档 delta 两处 1:1**（归档目录本轮未提交 ⇒ 就地订正）；
复跑四条 validate 全绿（`--specs` 43/0、`--changes` 无、`--all` 43/0、`--archived` 102/0），
并**复跑第三次门控 EXIT = 0**（计数现测不变 93/883）。

**明确不做 / 如实披露**：**H02 保持 `pending`**——本轮可测的是「判定**之后**那一步真的发生、且只靠链可重建」，
而**装配器的真实产生者**（把九段片段喂给模型、§41.2 分段预算初值标定、§47.2 六类回归属 **H16**）**仍未接线**
⇒ 报告 MUST NOT 出现「装配器已接入」「已不依赖当时内存」这类运行期断言；H17（`evaluate_degradation` →
`CapabilityView` 与界面）**不做**；不加便利谓词（枚举本身已可区分）。

见 [W104 报告](reports/2026-10-14-w104-assembly-log-wiring.md)、[ADR 0082](adr/0082-assembly-log-wiring.md)、
`openspec/changes/archive/2026-10-14-w104-assembly-log-wiring/`。

### W105 爬坡启用记录接上真实哈希链（H18 runtime 接线）

**W105 交付 H18 的 runtime 接线：把 W67 的判定面接上真实执行体**——`evaluate_promotion` 此前**在生产代码里
零调用方**（`grep -rn 'record_to_append' crates/ apps/` 只命中 `crates/nai-kernel/tests/ramp.rs`），
而 W67 模块文档自己写着「把启用记录追加进 `nai-storage` 的哈希链……是 runtime 接线」；缝型比 W103/W104
更刺眼：判定面**自带** `RampVerdict::record_to_append: Option<EnablementRecord>`（`ramp.rs:257`），
`EnablementRecord` 是**拥有所有权**的类型 ⇒ 判定**已经把要落盘的记录算好了**，却没人落盘。
于是①「放行的晋升算出的记录会不会照样进链」②「`record_to_append == None` 的两条原因（被拒 /
放行但阶段不在门控内）在运行期不可区分」两条**无法被判**——缝型与 W103（H15）、W104（H02）、
W54（桌面壳）、W68（讲品循环）同型：**判定面存在、执行体不存在**（本仓**第八次**）。

**唯一入口**：`crates/nai-runtime/src/ramp.rs` 的 `Composition::record_promotion(request)`（判定 + 追加
合并 ⇒ 不变量由结构保证）。**三态**结局：放行且有记录 ⇒ 追加 `DecisionKind::Approval`（**critical 级**）；
放行但目标阶段在门控之前 ⇒ `NoRecordRequired{from,to}`（**不追加、非拒绝**）；拒绝 ⇒
`RampRefusal{rejections, missing_categories, leaked_fields}`（逐条拒绝名 + **全部**缺失类别 + 凭据**字段名**）
且**一字节不落盘**。载荷**恰为** `mechanism`/`from`/`to`/`fields` 四项，**不含** `req.touched`/`req.passed`。

**为什么必须三态**：`record_to_append == None` 的两条原因塌成两态，无论塌向哪边都**说谎**（报「已落日志」
而一个字节没落，或报「已拒绝」而它没被拒）；且**不可**用 `record_to_append.is_some()` 反推 `allowed`
（kernel 模块文档开头警告的折叠）。**零迁移、零契约改动**：**复用** `DecisionKind::Approval`
（在枚举与 `0005` 的 `kind CHECK` 两个闭世界里都已存在；`criticality()` 归 **Critical** ⇒ 写入失败
**原样上报**而非静默进缓冲），`migration::VERSION` 保持 **7**，**不产生** W104 那种「本机不可再生的
TS 生成物」面；代价如实披露为一个种类两种载荷形状（实测无读者按 kind 解析、无守卫枚举 `DecisionKind`）。
**为什么先做 H18 而非 H01**：H01 的 runtime 步是「喂给模型」＝真实产生者（属 H16/外部），H18 的判定面
**自证**无能力包亦保持可判定（INV-33）⇒ 更自主。

**规格面**：`agent-harness` 那条爬坡需求**末句** 1:1 追加指向新落点的一句（其余正文与全部 5 个场景逐字不动）
——**改前就实测**正文字符数（W104 归档当场被 `>500` 的 strict 规则红过一次）：**436 → 446**。

**非空洞注入五组**（真改文件 + 真跑 + 逐字节还原 + `sha256` 一致 + 复跑基线 9/9 全绿）：
I1 拒绝分支照旧追加 ⇒ **4 红**；I2 载荷漏 `record.fields` ⇒ **2 红**；I3 门控之前的阶段也追加 ⇒ **2 红**；
I4 载荷夹带 `touched`/`passed` ⇒ **1 红**；I5 把 `allowed` 折进 `record_to_append.is_some()` ⇒ **5 红**。
**宿主机实测**：`LNK1104` 在注入期间命中 **4** 次 ⇒ 判据＝**重试即可过**、**非代码缺陷**（重试、绝不改代码）。

**门控实测（现测）**：`check --profile full` 末次 **EXIT = 0**——Rust **94 目标 / 892 passed / 0 failed**
（**76** `Running` + **18** `Doc-tests`，`Running` 原始 77 减 1 行伪目标）；Node TAP 根 **13** / **317** 用例 /
**0 fail**；`error[`／`LNK1104`／OOM **0**。与 W104（93/883）逐项对得上（+1 目标 = 新测试文件，+9 passed = 其 9 条）。
`fmt` 与 `clippy -D warnings` 门控内**一次通过**。⚠️ **门控共跑 6 次**：4 次红在宿主 `LNK1104`
（全是 `nai-engine` 测试链接目标，点名 exe 每次哈希后缀不同）；判据＝单目标 `--no-run` EXIT=0 且产出**正是**
被点名 exe ⇒ **非代码缺陷**，处置＝重试 → 第 5 次绿；第 6 次**归档后复跑**绿、计数逐项一致。
**归档后四条 validate 一次全绿**（`--specs` **43/0**、`--archived` **103/0**、`--all` **43/0**、`--changes` 无）
⇒ W104 的归档教训已**前置**（动笔时即量需求正文 **436 → 446**）。

**明确不做 / 如实披露**：**H18 保持 `pending`**——本轮可测的是「判定**之后**那一步真的发生」，
而**按阶段真正启用机制的机制侧**（属 H16/H01）与 **§47.2 六类回归的执行体**（**H16**，能力包）**仍未接线**
⇒ 报告 MUST NOT 出现「爬坡机制已接入运行期」「六类回归已执行」这类运行期断言；不加便利谓词
（枚举本身已可区分）。

见 [W105 报告](reports/2026-10-14-w105-ramp-enablement-log-wiring.md)、[ADR 0083](adr/0083-ramp-enablement-log-wiring.md)、
`openspec/changes/archive/2026-10-14-w105-ramp-enablement-log-wiring/`。

### W106 装配判定接上 runtime 装配入口（H01 runtime 接线）

**W106 交付 H01 的 runtime 接线：把 W69 判定面的**另一半**接上真实执行体**——`evaluate_assembly` 此前
**在生产代码里零调用方**（`grep -rn '\bevaluate_assembly\b' --include=*.rs crates apps | grep -v /tests/ | grep -v src/evaluate/`
空），而 W104 的写入口 `record_assembly(record, fragments)` **不接收 plan**。两条**同时**成立的缺口：
① §41.1 的硬规则「不可裁段（1–3）缺失时 MUST 拒绝调用」**在 runtime 上不可表达**；
② §41.5 要求落链**四项**，而 W104 的载荷只有**三键**——「各段预算占用」与「裁剪项与原因」**住在 plan 上**。
缝型与 W103（H15）／W104（H02）／W105（H18）**连续第四轮同型**；**不同点**在前三轮是「判定面完全没有调用方」，
本轮是**同一个判定面只接了一半线**。

**为什么 H01 现在可自主推进**：W105 判过「H01 卡外部前置」且**成立**——但只对**其中一件事**成立。依据是
`assembly.rs` 模块文档那句话的**标点**：`feeding the model` / `appending the record to the hash chain` /
`executing the six §47.2 regression classes` 三件事**逗号并列**。卡外部的是**喂模型**；H01 判定面
**不消费模型**（输入全来自调用方）⇒「追加进链」与「喂模型」**可分**。

**唯一入口**：`crates/nai-runtime/src/assembly.rs` 的 `Composition::record_assembly(plan, record, fragments)`
——**收下 `plan`**、两次判定**都跑**、结局**四态** `Logged`／`NotCallable`／`NotRebuildable`／`Neither`
（拒绝侧带**两张**拒绝名表 + `missing_segments`）。**入口一致性前置**：`plan` 片段**序列** != `record.fragment_ids`
⇒ `Err(assembly.input_ids_differ)`（**调用方错误**、不是结局）。载荷**补齐** §41.5 四项：新增 `segment_usage`
与 `crops`，取值**照抄判定输入**（MUST NOT 由正文重算、MUST NOT 夹带未审字段）。新增
`read_logged_assemblies(limit)` **逐行**读回（不可解析 ⇒ 具名失败；W104 旧形状行缺两键 ⇒ 空列表）。
**零迁移、零契约改动**：复用 `DecisionKind::Assembly`（W104 已付迁移代价），`migration::VERSION` 保持 **7**，
**不产生** W104 那种「本机不可再生的 TS 生成物」面。

**规格面**：`runtime-composition` **+4 added / 1 modified**（**不改** `agent-harness`——其 H01 需求正文已
**472** 字符、门限 500、余量太薄）；改的 5 条 delta 全部 **< 500**（332／277／167／266／**385**）。

**非空洞注入八组**（真改文件 + 真跑 + 逐字节还原 + `sha256` 一致 + 复跑基线 25/25 全绿）：
I1 只跑 H02 不跑 H01 ⇒ **4 红**；I2 载荷仍只落三键 ⇒ **4 红**；I3 H01 拒绝时短路 H02 ⇒ **2 红**；
I4 把 `Neither` 折进 `NotCallable` ⇒ **2 红**；I5 `segment_usage` 由正文重算 ⇒ **3 红**；I6 一致性前置删掉 ⇒ **1 红**；
I7 逐行读回改池化 ⇒ **1 红**；I8 旧形状行当成解析失败 ⇒ **1 红**（共 **18** 红）。

**门控实测（现测）**：`check --profile full` 末次 **EXIT = 0**——Rust **94 目标 / 905 passed / 0 failed**
（**76** `Running` + **18** `Doc-tests`，`Running` 原始 77 减 1 行伪目标）；Node TAP 根 **13** / **317** 用例 /
**0 fail**；`error[`／`LNK1104`／OOM **0**。与 W105（94/892）逐项对得上（目标数不变 = 未新增测试文件；
passed **+13** = `tests/assembly.rs` 12 → 25）。⚠️ **门控共跑 3 次**：①首轮 + ②重试**全红在宿主瞬态**
（`nai-runtime --test composition` 的 `DeadlineExceeded`，两轮**换了一个用例**）；判据＝**逐目标 3/3 能过** +
**整包 3/3 能过**（56/0）+ **该文件一行未改** ⇒ **非代码缺陷**；处置＝**限并发**（`RUST_TEST_THREADS=1`）→ ③绿。
**这条瞬态 W84 已登记过**（`KNOWLEDGE.md` §10）⇒ 既有宿主坑再次现身。

**明确不做 / 如实披露**：**H01 保持 `pending`**——本轮可测的是「§41.1 的拒绝**在 runtime 上有表达**」与
「§41.5 的**四项**真的落盘、且能逐行读回」；**喂模型**这一半（属 **H16**／仓库外）、**§41.2 分段预算初值标定**
（§47.2 黄金集回放，§48.7 禁采外部观察值）与 **§47.2 六类回归的执行体**（**H16**）**仍未接线**。
另：`rebuild_assembly_from_log` 的片段池**跨行合并**（W104 语义）曾是**具名登记的弱化**，
**已由 W127 收紧**：现在把**每一行作为自己的条目**判定，链上两行各持一半时报具名原因
`rebuild.not_in_one_entry`（不再报可重建），见 [ADR 0105](adr/0105-rebuild-in-one-entry.md)。

见 [W106 报告](reports/2026-10-14-w106-assembly-judgement-wiring.md)、[ADR 0084](adr/0084-assembly-judgement-wiring.md)、
`openspec/changes/archive/2026-10-14-w106-assembly-judgement-wiring/`。

### W107 记忆写入判定接上真实记忆存储（H03 runtime 接线）

**W107 交付 H03 的 runtime 接线：把 §42.2 的写入判定接上真实执行体**——`admit_write` 此前
**在生产代码里零调用方**，而 `memory_records` 表（`0001-foundation.sql` 九列，与 `MemoryRecord`
契约九字段逐字对应）**零生产读写**（全仓只有两条测试里的目录级断言）。判定面不落库、存储面不认识判定
⇒「一次被拒绝的记忆写入到底有没有落库」在 runtime 上**不可表达**。
与 W103／W104／W105／W106 **连续第五轮同型**，**不同点**：前四轮的执行体是**只追加哈希链**，本轮是**领域表**。

**落点**：`crates/nai-runtime/src/memory.rs`（新模块）+ `crates/nai-storage/src/store.rs` 的两个访问器。
`Composition::write_memory(candidate, policy)` **先**跑判定：放行 ⇒ `Written(record)` 并落
`memory_records`；拒绝 ⇒ `Refused(MemoryWriteRefusal)`（判定自己的拒绝名）且**一列不落库**。
**判定 + 落库是一处**（与 W103–W106 同形）；结局**恰两态**（H03 只有一项判定，多一态是无对应事实的空壳）。

**零迁移**：不新增 `DecisionKind`（执行体是领域表不是决策日志——记忆**观测**落链已由 W103 承担，
此处再写一条就是同一件事的第二处定义）、不改 `migrations/**`、`migration::VERSION` 保持 **7**、
不改 `schemas/**` 与生成物、**零新增依赖**、**权限面零改动**（复用既有权限名 `session.manage`）。
⇒ 本轮**不产生**任何只能在本机 `EBUSY` 路径（`cargo xtask schema --check`）上验证的改动面。

**门控**：`cargo xtask check --profile full` ⇒ **`EXIT=0`**，计数**现测**：Rust `^test result:` **95**
（`Running` **78** 含 1 行伪目标 + `Doc-tests` **18**）+ **914 passed / 0 failed**；Node TAP 根 **13** /
`# tests` **317** / `# fail` **0**。对照 W106（94 目标 / 905 passed）⇒ **目标 +1、`passed` +9**，
恰为新增 `crates/nai-runtime/tests/memory.rs` 的 **9** 项用例（由 `cargo test --workspace` 自动覆盖
⇒ **无需** `engineering_checks` 登记）；Node 面与 W106 **逐项相同**。
⚠️ **本轮共跑 5 次**（非一次即绿）：① ② 红在宿主 `LNK1104`（**每次点名的链接目标都不同**）、
③ 红在宿主 `DeadlineExceeded`（`nai-runtime --test composition`；**本轮连单跑也红**、失败集合
每次不同 ⇒ 判据改用「**限并发下 95 目标全绿** + 相关文件本轮一行未改」）⇒ **非代码缺陷、未改一行代码**；
④ 绿（`RUST_TEST_THREADS=1`）、⑤ 归档后绿（计数与 ④ **逐项相同**）。
`openspec validate`：变更级 `--strict` 报 `is valid`；归档前 `--specs --strict` **43/0**、
`--all --strict` **44/0**、`--changes` **1/0**；归档后 `--archived` **105/0**、`--all --strict` **43/0**
（归档 `runtime-composition` ⇒ **+2 added**）。

**非空洞注入**：**七**组真改文件 + 真跑 + `sha256` 逐字节还原（基准 = 过完 `cargo fmt --all` 之后的那一份），
**16 红**、每组 ≥1（I1 3 / I2 3 / I3 4 / I4 2 / I5 1 / I6 1 / I7 2）。
其中 **I5／I6** 是新形状（取数入口的**过滤太松**与**判定太多**）、**I7** 把能力开关**答两次且答错**
（只在调用侧换策略，判据仍看得见）。

**明确不做 / 如实披露**：**H03 保持 `pending`**——本轮闭合的是「判定面 → 执行体」，不是验收达标。
**H04（读取面）本轮不接线**：`read_records` 的条目级输入 `revoked` 在 `memory_records` 里
**没有承载列**，写死 `revoked: false` 就是**凭空断言一条判定输入**（W94 的形状）⇒ 登记为**具名开放问题**。
另：`MemoryCandidate` 的 `source`／`claim`／`source_ref`／`written_at_utc_ms`／`publish_ref`
**不落库**（表中无列，§42.2 把它们定为判定输入）⇒ **「这条记录当时是从哪种来源写进来的」在库里查不到**，
如实登记；`Store::memory_records` 是**取数入口**（`ORDER BY record_id`，读回顺序 ≠ 写入顺序），
**不是** §42.3 的读取面。

⚠️ **【W109 勘误：上一段的具名开放问题已闭合；原文是已提交的历史叙述，故保留并在此勘误】**
「H04（读取面）本轮不接线」是 W107 那一轮的**决定**（历史事实，不改）；但其**理由**
「`revoked` 在 `memory_records` 里**没有承载列**」**已不成立**——W109 新增
`0008-memory-revocation.sql` 加上可空的 `revoked_at_ms`（`migration::VERSION` 7 → **8**），
并据此接上了读取面（`Composition::read_memory`）与 §42.4 的**阻断**落点（`Composition::forget_memory`）。
另：本段「`0001-foundation.sql` **九列**」一句自 W109 起应读作「0001 建的九列 + 0008 加的一列
（现**十**列）」；「`Store::memory_records` 是取数入口、不是读取面」两句**不变**。
见 [ADR 0087](adr/0087-memory-read-surface.md)。

见 [W107 报告](reports/2026-10-14-w107-memory-write-gate-wiring.md)、[ADR 0085](adr/0085-memory-write-gate-wiring.md)、
`openspec/changes/archive/2026-10-14-w107-memory-write-gate-wiring/`。

### W108 成因 MUST 付代价：仓库内凭据，或从闭集逐出

**W108 让「成因」这句话本身也要付代价**：W95（workflow step 的 `CI_ONLY_REASONS`）与 W96
（`cargo xtask` 命令面的 `STANDALONE_REASONS`）给「为什么它不在本机门控闭包里」建了闭集，但判据对闭集
**之内**的每一格只做一次 `includes()`——它答「成因**在不在**表里」，**不答**「成因**凭什么成立**」。
两处闭集各有一格（`host-subprocess`）零实例，两处测试只宣布闭集非空 ⇒ **错填的成因与正确的成因在判据
眼里完全一样**。与 W103–W107 **不同型**：那五轮找的是「判定面存在、执行体不存在」，本轮找的是
「**成因存在、凭据不存在**」。

**触发 = ADR 0073 遗留 1 的预言应验**：该 ADR 逐字写「`schema --check` 哪天在本机变得可跑，判据不会有
信号」。2026-10-14 侦察实测 `cargo xtask schema --check` **跑通**（退出码 0），而注册表那条 `reason`
**逐字未变** ⇒ 全部判据**零信号**（**遗忘**的形状）。

**落点**：新建 `scripts/contracts/cause-payment.mjs`（两处成因闭集不同、核验同一套 ⇒ 只写一次）；
`xtask-commands.mjs` 与 `workflow-steps.mjs` 各加一张兑付规格表（每格 ≥1 条 `{file, marker, why}`）、
各加一个**必填** `reasonInput` 参数、两处闭集 **4 → 3**（逐出 `host-subprocess`）。
6 条判据：双向键集（欠付／空规格各报一次）、`marker` 逐字存在于 `file` 内容、`file` 已被 git 跟踪、
`file` 不在 `scripts/contracts/`（防自引）、格非空洞、`why` 非空。**刻意不加第七条**（逐条遍历在册条目
的成因必须有规格）——它被既有断言**蕴含**（**能由结构蕴含的 MUST NOT 再具名一次**）。

**逐出的理由（是决定性的）**：❌ 不能写「实测本机现在能跑所以它不成立」（**引用宿主瞬态** ⇒ 判据不可
复现）；✅ 必须写「它的成因是**宿主/机器事实**，宿主瞬态 MUST NOT 成为判定输入 ⇒ 它**不可能**有凭据
⇒ 一个**永久无法兑付**的空格」。正确理由**不引用任何发生过的瞬态**。两条实例按**不随宿主变化**的事实
重分类：`schema --check` → `requires-compiled-artifact`、step 层 → `compiled-artifact`（依据
`xtask/src/schema.rs::generate()` 硬校验 `libprotoc 3.21.12` + portable 门控「只需 Rust 工具链」）。

**零 Rust 改动、零迁移**：只改 `.mjs`／`.md`／活 spec；`step-config.mjs` **一行不改**
（立证：`git diff --stat` 空输出——它按闭集 `includes()` 分派，收缩自动正确）。

**门控**：`cargo xtask check --profile full` ⇒ **`EXIT=0`**，计数**现测**：Rust `^test result:` **95**
（`Running` **78** 含 1 行伪目标 + `Doc-tests` **18**）+ **914 passed / 0 failed**；Node TAP 根 **13** /
`# tests` **319** / `# fail` **0**。对照 W107（95 / 914、13 / 317）⇒ Rust **逐项相同**（零 Rust 改动）、
Node **+2**（恰为两个既有套件各 +1）⇒ **计数变化逐项对得上**。
⚠️ **非一次即绿**：多轮红在宿主 `LNK1104`（**每次点名的链接目标都不同**：`pipeline-…exe` →
`engine-…exe` → `nai-engine` bin/lib test），并有一次 `rustc` **挂死**（33 分钟零输出、CPU 仅 2.4s）
⇒ 判据 = **逐目标能过**（`--no-run` 预热一次即过）⇒ **环境级瞬态、非代码缺陷**，
处置 = **重试、绝不改代码**（本轮门控共跑 **5** 次：① `rustc` **挂死**（33 分钟零输出、CPU 2.4s）
⇒ 终止后重跑；② LNK1104 `pipeline-…exe`；③ LNK1104 `engine-…exe`；④ LNK1104 `nai-engine` lib test；
⑤ **绿**）。
`openspec validate`：变更级 `--strict` 报 `is valid`；归档前 `--specs --strict` **43/0**、
`--all --strict` **44/0**、`--changes` **1/0**；归档后 `--archived` **106/0**（W107 为 105 ⇒ +1）、
`--all --strict` **43/0**；归档 `engineering-foundation` ⇒ **+1 added / ~1 modified**；归档后**复跑门控**
`EXIT=0`、计数**逐项相同**（95 / 914、13 / 319 / 0）。

**非空洞注入**：**10** 组真改文件 + 真跑 + `sha256sum` 逐字节还原，每组 ≥1 命中
（I1 3 / I2 3 / I3 3 / I4 4 / I5 3 / I6 3 / I7 3 / **I8 3** / I9 3 / I10 4）。
**I8 最强**：删掉门控里那条 `--workspace` 调用 ⇒ 凭据 `marker` 不再存在 ⇒ 红。⚠️ **I2 暴露一处真测试
缺陷**：输入构造在 `ENOENT` 时抛错，把「判据该报的缺陷」伪装成「测试自己坏了」⇒ 修法是让输入构造
**不抛**，由判据具名报告（五个测试文件同步加固）。

**如实披露**：① 判据验「凭据**存在**」而非「凭据与成因**语义**一致」（后者是人的判断）⇒
**判据读 `marker`，人读 `why`**；② **同一执行体在两层成因不同**（`test --suite contracts` 命令层
`requires-compiled-artifact`／step 层 `platform-toolchain`），**如实登记、不改变**；③ 本机这次能跑
`schema --check` **只作侦察见证、MUST NOT 进任何断言输入**（铁律二），本轮**没有**把它接进
`engineering_checks`。

**订正分布**：活文档就地订正（`AGENTS.md`、`scripts/contracts/git-index.mjs`、`openapi-ops.mjs`、
`tests/contracts/schema.test.mjs`、本文件 W100 段两处成因枚举、`KNOWLEDGE.md` §6.2／§6.33）；
ADR 0073／0078 **追加勘误段**（原文保留）；⚠️ **同形不同义、不订正**——本文件与历史报告里各轮段中
关于宿主瞬态的叙述是**那一轮的记录**。

见 [W108 报告](reports/2026-10-14-w108-cause-payment.md)、[ADR 0086](adr/0086-cause-payment.md)、
`openspec/changes/archive/2026-10-14-w108-cause-payment/`。

### W109 §42.3 记忆读取判定与 §42.4 遗忘阻断接上真实存储（H04 runtime 接线）

**W109 闭合 W107 登记的具名开放问题：把 §42.3 的读取判定与 §42.4 的遗忘链接上真实存储。**
改动前（`HEAD`）**现测**：`read_records` 与 `forget` 在生产代码里**都是零调用方**（只有定义与注释），
`memory_records` **无撤销列**（`store.rs` 的注释原文即「carries **no revocation column**」），
`migration::VERSION = 7` ⇒ 三条命题在 runtime 上**不可表达**：已撤销的记忆会不会进上下文、
遗忘后读取侧是否真的先失效、越作用域的记录是被具名拒绝还是被悄悄筛掉。

与 W103／W104／W105／W106／W107 **连续第六轮同型**（判定面存在、执行体不存在），
**不同点**：**前五轮执行体已存在**（只需接上），本轮**连判定的输入都不存在** ⇒ 必须先**造承载物**
⇒ 本轮**必须付一次迁移**（这是与 W107「零迁移」轮的实质差别）。

**落点**：`0008-memory-revocation.sql`（`ALTER TABLE memory_records ADD COLUMN revoked_at_ms INTEGER;`
可空、NULL = 未撤销；MUST NOT 编辑 `0001`——`verify()` 校验每个迁移文件的 SHA-256）；
`Store::memory_scoped`（**只按 `workspace_id` 过滤**，刻意**不**按会话预筛，否则 `out_of_scope`
**失去对象**＝假阴性）+ `Store::block_memory_read`（只置一次、不覆盖）；
`Composition::read_memory`（取数 → 诚实派生 → 判定一次）与 `Composition::forget_memory`
（**先**阻断 → **再**判陈述；`read_side_blocked` **不是**调用方字段）。

⚠️ **`permitted` 刻意不查 `permission_grants`**：取数入口已要求同一条 `session.manage`，
条目级再查一次则二者**恒一致** ⇒ `PermissionDenied` 永不可达＝守卫无对象可守（明令禁止的形状）；
可达性由「`admit_write` 不要求观众记录带授权引用 ⇒ 缺授权引用的观众记录可入库但读不出来」保证。

**门控**：`cargo xtask check --profile full` ⇒ **`EXIT=0`**，计数**现测**：Rust `^test result:` **95**
（`Running` **78** 含 1 行伪目标 + `Doc-tests` **18**）+ **924 passed / 0 failed**；Node TAP 根 **13** /
`# tests` **319** / `# fail` **0**；`error[`／`LNK1104`／`out of memory`／`DeadlineExceeded` 均 **0**。
对照 W108（95 / 914、13 / 319）⇒ Node **逐项相同**、`passed` **+10**（`tests/memory.rs` +9、
`migration.rs` +1，均落在既有目标内 ⇒ **无需** `engineering_checks` 登记）。
⚠️ **归档前共跑 3 次**（非一次即绿；归档后另有 1 次复跑）：① **真回归**——`backup.schema.json` 的 const 升到 8 而
**Node 备份契约样本**仍是 `7` ⇒ 改样本为 8 并把「钉上一个版本必被拒」从 6 改为 **7**
（⇒ 版本号成套是**五**处不是四处，W51 的教训以第五处的形式复现、被门控抓出来）；
② 红在宿主 `DeadlineExceeded`（`nai-runtime --test composition` 的 `prepare_without_profile_is_rejected`，
与 W107 记录的**同一用例同一症状**；相关文件本轮一行未改）⇒ **限并发**（`RUST_TEST_THREADS=1`）重跑即绿，
**未改一行代码**；③ 绿。

**非空洞注入**：**3** 组真改文件 + 真跑 + `sha256` **逐字节**还原，**5 红**、每组 ≥1
（I1 派生写死 `revoked: false` ⇒ 2；I2 取数按 session 预筛 ⇒ 2，实测集合里 `OutOfScope`
**整个消失**；I3 阻断改覆盖写 ⇒ 1，差值 22 ms）。
⚠️ **坑**：注入 **MUST** 用编辑工具做，**MUST NOT** 用 Python 读写往返——Python 会把整文件换行符统一
（原本 LF 新行与 CRLF 旧行**混排**），`sha256` 还原校验随之失效（I2 已改用编辑工具重做一遍）。

**明确不做 / 如实披露**：**H03/H04 保持 `pending`**——本轮闭合的是「判定面 → 执行体」，不是验收达标。
⚠️ **§42.4 只到阻断、未到清除** ⇒ 一条被遗忘的记录**仍在库里**，只是读不出来。
`ApproximateSubstitution` 与 `ReadSideNotBlocked` 经本入口**结构上不可达**，在守卫闭世界里具名登记，
MUST NOT 读作「已覆盖」。另：VERSION 7→8 带出一处**回归**已修——既有 `version_six_upgrade_...`
用 `SQL.iter().take(VERSION-1)`，版本号一升就自动前移、实际改测 v7→v8 而**用例名变成不实陈述**、
0007 那条升级路径失去覆盖且零信号 ⇒ 钉住 `const ASSEMBLY_KIND: usize = 7`。

见 [W109 报告](reports/2026-10-15-w109-memory-read-surface.md)、[ADR 0087](adr/0087-memory-read-surface.md)、
`openspec/changes/archive/2026-10-15-w109-memory-read-surface/`。

### W110（2026-10-15）：记忆读取面与遗忘落点接上控制面（H03/H04 控制面接线）

**缝（现测，非推断）**：`grep -rn "read_memory\|forget_memory\|write_memory" --include=*.rs crates apps
| grep -v /tests/` ⇒ **零命中**。W109 让 `read_records` / `forget` 有了第一处调用方（装配根的两个入口），
但**那个调用方自己仍无调用者** ⇒ 链子最上面一环是空的。与 W103–W109 **连续第七轮同型**，
**不同的一点**：前几轮缺**执行体**，本轮执行体已存在，缺的是**调用方** ⇒ **纯接线轮**：
**零迁移、零契约字段改动、零 schema 改动**（与 W109 必须付一次迁移形成对照）。

**接缝位置由分层决定，不是偏好**：`xtask/src/deps.rs` 禁止 shared 依赖 runtime ⇒
**接缝在 `nai-control-api` 定义、在 `nai-runtime` 实现（`MemoryAdapter`）、由 app 注入**。
⚠️ **签名刻意不带 `now_ms` 与 `MemoryPolicy`**：时间源只在一处（实现端 `utc_ms()`）；
策略由装配点给定、适配器持有——让路由挑策略会让 `viewer_memory_enabled` **答两次**（W89）。

**两个端点**（控制面**一律禁 query**，有既有测试钉它 ⇒ 读取也走 `POST`+body，不是 `GET`）：
`POST /api/v1/memory/read`（权限 `memory.read`）／`POST /api/v1/memory/forget`（权限 `memory.forget`）。
**三态不丢维度**：判定拒绝 ⇒ `422` + **判定自己的**名字（**MUST NOT** 折成 `200`+空 `records`）；
路径故障 ⇒ 按 `ErrorCode` 映射（装配根忙 ⇒ `409` 冲突），**MUST NOT** 把锁竞争记在判定名下；
后端未注入 ⇒ `503 CAPABILITY_NOT_READY`，MUST NOT 以空结果假成功。
**作用域是控制面自己的绑定**，请求里的 `workspace_id`/`session_id` 一律忽略。
**「没给输入」≠「空集」**：`kinds` 缺 ⇒ 全部三类、显式 `[]` ⇒ 空集；缺省一律取**安全方向**。

**门控 `EXIT=0`**：95 目标 / **940 passed** / 0 failed；Node 13 / 319 / 0；故障痕迹全 0。
对照 W109（924）⇒ **+16** = `nai-control-api` **+11**（15→26）+ `tests/memory.rs` **+5**（18→23），
两处都落在**既有目标内** ⇒ 目标数与 Node 根数**均不变** ⇒ 无需 `engineering_checks` 登记。
⚠️ 门控虽**一次即绿**，但**不能据此推断**「无需限并发」——写测试过程中两次实测到宿主
`DeadlineExceeded`（与 W107/W109 **同一用例同一症状**，相关文件一行未改）⇒ 门控**直接**限并发跑。

**注入 3 组共 7 红**，每组 ≥1 且 `sha256` **逐字节**还原：I1 拒绝折成 `200+[]` ⇒ 1；
I2 取数按 session 预筛 ⇒ 3（越作用域**失去对象**）；I3 `impl` 不调 `read_memory` 直接返回空 ⇒ 3（**假契约**）。
⚠️ 接线成立 MUST 由「**调用真的发生了**」证明（`RecordingSurface` 记账并留下路由构造的入参），
恒真桩会让「接线」变成装饰。「装配根忙」用**另一条线程持锁**触发——同线程 `try_lock` 在 Windows 上
是未定义形状，MUST NOT 依赖。

**如实披露**：§42.4 仍**只到阻断、未到清除**（被遗忘的记录**仍在库里**，只是读不出来，端点响应已写明）；
`MemoryPolicy` 本轮**无配置项**（来源是装配点，默认观众记忆关闭）。
**H03/H04 `status` 仍 `pending`**——闭合的是「执行体 → 调用方」，**不是验收达标**。

见 [W110 报告](reports/2026-10-15-w110-memory-control-surface.md)、[ADR 0088](adr/0088-memory-control-surface.md)、
`openspec/changes/archive/2026-10-15-w110-memory-control-surface/`。

### W111（2026-10-15）：清除副本从「字段」变成「动作」（§42.4 清理侧）

**缝（现测，先跑红再设计）**：新增判据 `claiming_fully_erased_must_leave_no_payload_in_the_store`
**立项即红**——请求体给 `purge_state: "complete"` + `claims_fully_erased: true`，系统**接受**，
而 `memory_records.content` 原文**一字未动**。⇒ §42.4 两条同时落空：「清理侧给出完成状态」
的状态是**调用方给的**；「MUST NOT 宣称已完全擦除」被一个**零执行支撑**的宣称穿透。
⚠️ W110 报告如实写着「副本清除未执行」，而端点却允许宣称已清完 ⇒ **交付面自相矛盾**。

**裁定**：**结论不进请求体**（`purge_state`/`claims_fully_erased` 删除，留同名按未知字段拒 `400`，
MUST NOT 静默忽略——那等于把缺陷换位置）；`third_party_retention` **保留**（它是**事实**，
只有调用方知道）。`body_purged` **从存储读**（`Store::memory_body_purged_at`），
新增拒因 `ErasedClaimWithoutPurge`（「已完全擦除」而载荷一次都没清过）。
**判定顺序（Complete → body_purged → 留存）由可达性决定**：反过来排会让
`ErasedClaimWithoutCompletePurge` **不可达**，用例当场红。

**执行体** `Composition::purge_memory`：先阻断 → 再清载荷（`content=''` + `purged_at_ms`，
**只置一次**、**行保留**为 tombstone）→ 再清点副本清单。已撤销的记录**照样能清**。
**副本清单 `COPY_SITES` 是闭世界、当前为空集**（读取面直扫表、零缓存、零远端、零日志留痕），
由**代码派生**的落点集合钉住；空集 MUST 被**清点并报 0**（W92 的 `continue` 陷阱）。
**口径写进形状**：`physical_bytes_erased` **恒 `false`**——置空一列不是介质级擦除。

**顺带兑现一条旧规则**：`version_eight_upgrade_...` 原写 `VERSION - 1`，`VERSION` 升到 9 之后
它**悄悄改测了 v8→v9**、用例名成了不实陈述 ⇒ 已钉死 `const MEMORY_REVOCATION: usize = 8`。
⇒ **「钉住具体版本号、MUST NOT 写 `VERSION - 1`」这条硬规则第二次兑现**（第一次是 W109 的回归）。

**注入 3 组 7 红**，每组 ≥1、`sha256` **逐字节**还原（**用编辑工具**）：I1 只记时刻不清载荷 ⇒ 3；
I2 控制面重新接受结论字段 ⇒ 3；I3 登记一个不存在的清除体 ⇒ 1。
⚠️ I3 的信号：清点**照报** `copy_sites_cleared = 1`（它数清单长度），只有闭世界判据抓住
⇒ **计数正确 ≠ 清单正确**。

**如实披露**：只承诺**逻辑**擦除（`physical_bytes_erased` 恒 `false`）；远端留存清除未做
（属知识链那套 `RemoteRetention`）；介质级擦除**明确不做**。
**H03/H04 `status` 仍 `pending`**——闭合的是「清除侧：字段 → 动作」，**不是验收达标**。

见 [W111 报告](reports/2026-10-15-w111-memory-purge-surface.md)、[ADR 0089](adr/0089-memory-purge-surface.md)、
`openspec/changes/2026-10-15-w111-memory-purge-surface/`。

### W112（2026-10-15）：§42.5 跨会话边界在 memory 面的判定面闭合

**缝（现测，不是推断）**：§42.5 在 memory 面**从未建判据**——只靠设计意图断言「授权/审批/租约/
设备身份不跨场继承」，无守卫。`scope_matches`（`nai-kernel/src/evaluate/memory.rs:619`）按
session / viewer_scoped_id 隔离、`MemoryQuery.scope.session_id` 来自控制面绑定
（`nai-control-api/src/lib.rs:708-712`）、memory 路由鉴权走 `self.access`（绑定 session+device）、
`memory_records` 按 `expires_at_ms` 保留无 session-end 清除——行为都在，但无判据钉死，回归即可
悄悄改坏。

**裁定**：**判定面闭合，零生产代码改动**——只把既有两个机制（runtime `scope_matches`、ControlApi
`self.access`）变成显式可测判据，不引入新执行体。作用域是事实不是参数（请求伪造同名字段被忽略，
3.3 归属既有测试）。场次记忆跨会话保留钉死（2.3）。观众 `authorization_ref` 只查非空不验属于当前
session ⇒ **如实披露为遗留**（决策 4）。跨设备 token 拒与跨 session 同一条 `self.access` 绑定，
不单列测试（决策 5）。

**判据落点**：runtime 新增 2（`a_viewer_record_outside_its_viewer_scope_is_refused_by_name` 跨
viewer_scoped_id ⇒ `OutOfScope`；`session_scoped_memory_survives_session_end_and_stays_out_of_scope_for_others`
场次记忆跨会话保留）；control-api 新增 1（`memory_route_rejects_a_token_issued_by_another_control_surface`
跨场 token ⇒ 401）；2.1／3.3 归属既有测试（显式闭合）。

**测试先跑红 → 纠正（如实）**：2.2 首版用默认写策略（观众记忆关）写入观众记录，写入面以
`ViewerMemoryDisabled` 拒、记录不入库存 ⇒ 越作用域拒绝无可守对象；纠正为用 `open_policy()` 写入
并断言 `Written`。门控前自检还修复了自身误插属性导致 `the_read_back_does_not_cross_scopes` 与
`the_third_party_retention_fact_is_forwarded_verbatim` 被静默取消标记——已实测确认两者恢复运行。

**计数（现测）**：`cargo test` 实测（门控给权威总数）：runtime `memory.rs` +2、control-api `tests.rs`
+1；两条既有测试属性修复后恢复运行（非新增）。

**如实披露**：观众 `authorization_ref` 当场绑定仍遗留；H03/H04 `status` 仍 `pending`——判定面闭合
≠ 验收达标；Pro 跨会话运营（§14.1）未建。

见 [W112 报告](reports/2026-10-15-w112-memory-cross-session-boundary.md)、[ADR 0090](adr/0090-memory-cross-session-boundary.md)、
`openspec/changes/archive/2026-10-15-w112-memory-cross-session-boundary/`。

### W113（2026-10-15）：§24.4 远端留存清除 —— `RemoteGateway::delete` 传输契约判定面闭合

**缝（现测）**：§24.4 删除不变量在 `crates/nai-knowledge-core/src/remote.rs:658-659` 仅以注释钉死
（「receipt ≠ 第三方擦除证明」），零判据：delete 输入边界（空集/>16/含空 id，remote.rs:670-672）
无单测；「回执透传、绝不声称第三方已擦除」无守卫，契约若新增 `erased`/`purged` 变体无人拦。这是
W111 §7.2 遗留清单里**唯一尚存真实候选**（§42.5 已由 W112 完成判定面闭合；介质级擦除已明确不做）。

**裁定**：判定面闭合，零生产代码改动——只补可测判据。
- `crates/nai-knowledge-core/tests/remote.rs` 新增 2：`remote_delete_rejects_malformed_document_ids`
  （空集/>16/含空 id ⇒ `Unauthorized` 不触网）；`remote_delete_receipt_is_passed_through_and_never_claims_erasure`
  （回执原样透传 + 对 `RemoteReceiptStatus` 四态穷尽 match，防新增「擦除证明」变体）。
- 既有 `sync_and_delete_are_gated_single_attempt_and_return_receipts` 归属 W113（钉 `require_remote_delete` /
  `allow_third_party_retention` 门控 + 不触网），不重复造。
- `knowledge-pipeline` spec 新增 Requirement + 2 Scenario。

**计数（现测）**：`remote.rs` `#[tokio::test]` 10 → 12（+2）；门控权威总数见报告 §六。

**如实披露**：`max_retention_seconds`（`RemotePolicy` 字段）声明但未被 `gate` 强制，本地无保留期上限
执行机制（属「远端留存保留期执行」能力，非传输契约判定面，未建）；`tombstone → 远端删除` 本地前置由
存储层 `Store::remote_delete_targets` 负责（knowledge.md:65），`RemoteGateway::delete` 是传输层、假定
tombstone 已存在；registry 无 §24.4 H 条目需改。

见 [W113 报告](reports/2026-10-15-w113-remote-retention-delete-contract.md)、[ADR 0091](adr/0091-remote-retention-delete-contract.md)、
`openspec/changes/archive/2026-10-15-w113-remote-retention-delete-contract/`。

### W114（2026-10-15）：远端网关构造期与输入边界闭世界守卫

**缝（现测）**：W113 闭合了 `RemoteGateway::delete` 传输契约判定面。用户选定「新开 nai 守卫缺口」后重新勘定，
远端网关的**构造期**与**输入边界**仍有四处「已声明、零判据」不变量（remote.rs:67-74 / 518-526 / 571-581 /
639-647）：既有 `gateway()` 只用合法 policy `.unwrap()`、`Mock::client()` 只传合法参数，故这些不变量从未被
任何单测覆盖；`sync_and_delete_are_gated_*` 只钉门控开关，未钉文档形状边界。

**裁定**：判定面闭合，零生产代码改动——只补可测判据。
- `crates/nai-knowledge-core/tests/remote.rs` 新增 4：`remote_gateway_new_rejects_invalid_policy`
  （policy 六类非法变体 ⇒ `Invalid` 不触网）；`remote_knowledge_client_new_rejects_invalid_args`
  （endpoint/timeout/max_retries 五类非法变体 ⇒ `Invalid` 不建 http client）；
  `remote_sync_rejects_malformed_documents_without_network`（文档集空/>16/content>65536 ⇒ `Unauthorized` 且
  仅合法调用触网）；`remote_capabilities_rejects_when_first_allowed_op_not_search_or_answer`
  （首 op 非 Search/Answer ⇒ `Unauthorized` 不触网）。
- 既有 `sync_and_delete_are_gated_single_attempt_and_return_receipts` 归属 W114（钉 `allow_document_upload` /
  `allow_third_party_retention` 门控 + 不触网），不重复造。
- `knowledge-pipeline` spec 新增 4 条 Requirement（各 1 Scenario）。

**计数（现测）**：`remote.rs` `#[tokio::test]` 12 → 16（+4）；门控权威总数见报告 §六。

**如实披露**：`RemoteGateway::new` 不校验 `allowed_operations`（只查身份字段与 `unknown_revision_ttl_ms`）；
`capabilities` 守卫依赖调用方把「检索/问答」放在 `allowed_operations` 首位——是「首操作」约定而非穷举校验，
若未来改为「集合含 Search/Answer 任一即可」属新变更；registry 无 H 条目需改。

见 [W114 报告](reports/2026-10-15-w114-remote-gateway-construction-input-bounds.md)、[ADR 0092](adr/0092-remote-gateway-construction-input-bounds.md)、
`openspec/changes/archive/2026-10-15-w114-remote-gateway-construction-input-bounds/`。

### W115（2026-10-15）：检索证据闭世界守卫（rerank + to_evidence）

**缝（现测）**：W114 闭合了远端网关的**构造期**与**输入边界**判定面。在「先测后设计」节奏下，检索链路进入
「证据」后仍有两处「已声明、零判据」不变量（remote.rs:413-416 / 455-500）：`rerank_evidence` 的空 base
短路（463-468）、rerank 输出重复 id 去重（490-495）、reranker panic ⇒ `Invalid` 映射（476-478），以及
`to_evidence` 空 `evidence_id` 丢弃（413-416）；既有 `rerank_preserves_base_on_budget_expiry_and_drops_unknown_ids`
只钉 reorder / unknown-id drop / budget-expiry partial，`search` 只走合法非空 id，故这四条从未被任何单测覆盖。

**裁定**：判定面闭合，零生产代码改动——只补可测判据。
- `crates/nai-knowledge-core/tests/remote.rs` 新增 4：`rerank_empty_base_returns_empty_without_calling_reranker`
  （panic reranker 探针证明空 base 不调用 reranker）；`rerank_deduplicates_repeated_ids`
  （`base=[a,a,b]` + identity reranker ⇒ 长度 2、顺序 `[a,b]`）；`rerank_reranker_failure_maps_to_invalid`
  （panic reranker ⇒ `RemoteError::Invalid`，不降级）；`search_drops_evidence_with_empty_id`
  （经公共 `search` + Mock，`evidence_id:""` 项被 `filter_map` 丢弃）。
- `knowledge-pipeline` spec 新增 4 条 Requirement（各 1 Scenario）。

**计数（现测）**：`remote.rs` `#[tokio::test]` 16 → 20（+4）；门控权威总数见报告 §六。

**如实披露**：unknown-id drop（W114 既有 `rerank_preserves_base_*` 已钉）与本案重复 id 去重是独立闭世界维度
——前者由 `known: BTreeSet`（remote.rs:469-472）负责、后者由 `seen: BTreeSet`（490-495）负责，W115 只补后者；
空 base 短路路径直接返回 `RetrievalEmpty`（不沿用 `base_status` 入参）；`to_evidence` 保持 `private`，仅经公共
`search` 覆盖；registry 无 H 条目需改。

见 [W115 报告](reports/2026-10-15-w115-retrieval-evidence-closed-world.md)、[ADR 0093](adr/0093-retrieval-evidence-closed-world.md)、
`openspec/changes/archive/2026-10-15-w115-retrieval-evidence-closed-world/`。

### W116（2026-10-15）：RemoteError::status() 闭世界映射守卫

**缝（现测）**：W115 闭合了检索链路进入「证据」后的闭世界守卫。在「先测后设计」节奏下，继续勘定 `RemoteError`
公开契约 `RemoteError::status()`（remote.rs:37-46）的判定面缺口：该函数把 5 个错误变体钉成 `RetrievalStatus`
的映射**整段零判据**——既有 20 个 `#[tokio::test]` / `#[test]` 无一条断言该映射，含两条**非显然坍缩**：
`Invalid → RetrievalUnavailable`（无独立 `RetrievalInvalid`）、`Timeout | Cancelled → RetrievalTimeout`
（两语义并入同态）。回归即可把错误态误映，使上层 `RetrievalStatus` 消费者做出错误的可重试 / 不可重试决策，
而该错误完全无法被现有测试观测到。

**裁定**：判定面闭合，零生产代码改动——只补可测判据。
- `crates/nai-knowledge-core/tests/remote.rs` 新增 4：`remote_error_status_unauthorized_maps_to_retrieval_unauthorized`
  （直读 remote.rs:40 映射）；`remote_error_status_unavailable_maps_to_retrieval_unavailable`
  （直读 remote.rs:41）；`remote_error_status_invalid_maps_to_retrieval_unavailable`
  （**非显然坍缩**，直读 remote.rs:43，注释显式标注）；`remote_error_status_timeout_and_cancelled_map_to_retrieval_timeout`
  （**坍缩**，一条测试内两个 `assert_eq!` 直读 remote.rs:42）。四条均用同步 `#[test]`（`status()` 是纯函数）。
- `knowledge-pipeline` spec 新增 4 条 Requirement（各 1 Scenario）。

**计数（现测）**：`remote.rs` 测试 20 → 24（+4）；门控权威总数见报告 §六。

**如实披露**：`RemoteError::status()` 与 `RetrievalStatus` 消费侧（gateway `parse_reply`）解耦，W116 只钉声明侧
映射正确性；两条坍缩是既有语义，不引入新状态分支；`search` 的 `parse_reply` top_k 截断属独立缝；registry 无 H
条目需改。

见 [W116 报告](reports/2026-10-15-w116-remote-error-status-closed-world.md)、[ADR 0094](adr/0094-remote-error-status-closed-world.md)、
`openspec/changes/archive/2026-10-15-w116-remote-error-status-closed-world/`。

### W117（2026-10-15）：检索结果 top_k 截断闭世界守卫

**缝（现测）**：兑现 W116 明确留待后续的 `parse_reply` `top_k` 独立缝。`parse_reply`（remote.rs:395-411）把远端
证据集转成上层 `Vec<Evidence>`，其截断语义 `reply.evidence.into_iter().filter_map(to_evidence).take(top_k)` 整段
零判据——既有 24 测试无一条断言 `top_k`（grep 零命中）。两处非显然语义：**filter 先于 take**（`top_k` 统计的是
丢弃空 `evidence_id` 后的有效项数，非原始回包项数）、**take 保前 N 不补齐**（`top_k=0` ⇒ 空，`top_k>`有效项数
⇒ 全保留不补齐）。

**裁定**：判定面闭合，零生产代码改动——只补可测判据。
- `crates/nai-knowledge-core/tests/remote.rs` 新增 4（经公共 `gateway.search` + Mock 覆盖私有 `parse_reply`）：
  `search_truncates_evidence_to_top_k_in_order`（5 项 + top_k=2 ⇒ `[e0,e1]`）、`search_applies_top_k_after_dropping_empty_ids`
  （判别性构造 `[e0,"",e1,e2]` + top_k=2 ⇒ `[e0,e1]`，证 filter 先于 take）、`search_top_k_zero_yields_empty_evidence`
  （top_k=0 ⇒ 空集合）、`search_top_k_exceeding_reply_keeps_all_evidence`（top_k=10 > 5 项 ⇒ 全保留不补齐）。
- `knowledge-pipeline` spec 新增 4 条 Requirement（各 1 Scenario）。

**计数（现测）**：`remote.rs` 测试 24 → 28（+4）；门控权威总数见报告 §六。

**如实披露**：`parse_reply` 保持 `private`，仅经公共 `gateway.search` 覆盖；本轮只钉既有截断语义，不改
`search`/`answer` 的入参校验（`top_k` 是否设上界属独立缝）；`gateway.answer` 亦调 `parse_reply`（624），与
`search` 共用同一函数、语义一致；registry 无 H 条目需改。

见 [W117 报告](reports/2026-10-15-w117-retrieval-top-k-closed-world.md)、[ADR 0095](adr/0095-retrieval-top-k-closed-world.md)、
`openspec/changes/archive/2026-10-15-w117-retrieval-top-k-closed-world/`。

### W118（2026-10-15）：parse_reply 的 RemoteStatus → RetrievalStatus 闭世界映射守卫

**缝（现测）**：W117 闭合了 `parse_reply`（remote.rs:395-411）的 `top_k` 截断。该函数还有第二处判定面——其
`RemoteStatus → RetrievalStatus` 的 6 臂映射（remote.rs:396-403）**大部分零判据**：既有测试经 `parse_reply` 只
覆盖 `Complete`/`Empty` 两臂，其余四臂（partial/timeout/unavailable/unauthorized）从未被 body status 触发。
**关键陷阱**：既有断言里的 `RetrievalTimeout`/`RetrievalUnavailable`/`RetrievalUnauthorized` 全部来自 `search`
的 **HTTP 内联错误分支**（remote.rs:317-327），**不是** `parse_reply` 的 body status 映射——两条路径独立，
故换错 `parse_reply` 映射完全不可见。

**裁定**：判定面闭合，零生产代码改动——只补可测判据。
- `crates/nai-knowledge-core/tests/remote.rs` 新增 4（经公共 `gateway.search` + Mock 的 **HTTP 200 body status**
  隔离 body-status 映射，不走内联分支；新增测试内辅助 `status_mock`/`gateway_search_status`）：
  `search_maps_partial_remote_status_to_retrieval_partial`、`search_maps_timeout_remote_status_to_retrieval_timeout`、
  `search_maps_unavailable_remote_status_to_retrieval_unavailable`、`search_maps_unauthorized_remote_status_to_retrieval_unauthorized`。
  与既有 `Complete`/`Empty` 两臂合计 **6/6 臂**全钉。
- `knowledge-pipeline` spec 新增 4 条 Requirement（各 1 Scenario）。

**计数（现测）**：`remote.rs` 测试 28 → 32（+4）；门控权威总数见报告 §六。

**如实披露**：`parse_reply` 保持 `private`，仅经公共 `gateway.search` 覆盖；`gateway.answer` 亦调
`parse_reply`（624）共用；本轮不改 `remote.rs`（不合并内联分支与 body 映射，二者刻意分离）；registry 无 H 条目需改。

见 [W118 报告](reports/2026-10-15-w118-remote-status-mapping-closed-world.md)、[ADR 0096](adr/0096-remote-status-mapping-closed-world.md)、
`openspec/changes/archive/2026-10-15-w118-remote-status-mapping-closed-world/`。

### W119（2026-10-16）：远端出站请求构造闭世界守卫（凭证头 + endpoint 规范化）

**缝（现测）**：从「回包解析」转向**出站请求构造**。`RemoteKnowledgeClient::request()`（remote.rs:100-112）
在每次 POST 前组装 URL 与请求头，两条不变量整段零判据——既有测试经 `Mock::client()` 恒传 `api_key: None`、
且 endpoint 无尾斜杠：**(a) 凭证头**：`api_key=Some` ⇒ MUST 带 `Authorization: Bearer <key>`（从未被观测；
若被静默丢弃，请求以「未认证」身份发出而无信号），`api_key=None` ⇒ MUST 不带该头；
**(b) endpoint 规范化**：`trim_end_matches('/')` 分支从未执行。

**裁定**：判定面闭合，零生产代码改动——只补可测判据。
- `crates/nai-knowledge-core/tests/remote.rs` 新增 4（引入 `ObservedRequest` + **记录型 Mock** 观测出站请求，
  既有 Mock 是「响应型」、看不到请求内容）：`remote_request_sends_bearer_authorization_header_when_api_key_present`
  （断言 `Bearer <key>` **逐字相等**）、`remote_request_omits_authorization_header_when_api_key_absent`、
  `remote_request_normalizes_trailing_slash_in_endpoint`、`remote_request_normalizes_repeated_trailing_slashes_in_endpoint`
  （trim 全部尾随斜杠，非只 trim 一个）。
- `knowledge-pipeline` spec 新增 4 条 Requirement（各 1 Scenario）。

**计数（现测）**：`remote.rs` 测试 32 → 36（+4）；门控权威总数见报告 §六。

**如实披露**：只钉**出站侧事实**（头被发出/不被发出），不断言远端真的接受凭证（无真实远端）；endpoint 尾斜杠
两条钉的是「最终路径为 `/search`」，若下层 reqwest/url 自身折叠 `//` 则其判别力弱于凭证头两条，定位是回归
哨兵+语义记录，不冒充强判别判据；不断言凭证不泄露到日志/盘（独立面）；registry 无 H 条目需改。

见 [W119 报告](reports/2026-10-16-w119-remote-request-construction-closed-world.md)、[ADR 0097](adr/0097-remote-request-construction-closed-world.md)、
`openspec/changes/archive/2026-10-16-w119-remote-request-construction-closed-world/`。

### W120（2026-10-16）：post_json 重试预算与 read_body 读取上限闭世界守卫

**缝（现测）**：继续勘定客户端内部**预算与边界**分支。既有 429 用例只用过 `Retry-After: 0`、且总在预算耗尽前就
成功 ⇒ 三条分支一次都没被执行：① `backoff >= op.remaining()` ⇒ `Unavailable`（移除则硬等到期变 **`Timeout`**）；
② `attempt >= max_retries` ⇒ `Unavailable`（移除则退避 0 时**无限重试**）；③ 5xx 走指数退避、**忽略**
`Retry-After`（若误用 `Retry-After: 100` 会立刻撞上 ① ⇒ 不再重试）；④ `read_body` 的 8 MiB 上限从未被触碰
（移除则无上限缓冲）。

**裁定**：判定面闭合，零生产代码改动——只补可测判据，**每条都用判别性构造**（断言在分支被移除时必然变红）。
- `crates/nai-knowledge-core/tests/remote.rs` 新增 4：`remote_search_returns_unavailable_when_backoff_exceeds_remaining_budget`
  （429+`Retry-After:100`+1s op ⇒ Unavailable 且耗时 <900ms）、`remote_search_returns_unavailable_when_retry_budget_is_exhausted`
  （尝试次数恰为 2）、`remote_search_retries_server_error_with_exponential_backoff_not_retry_after`
  （503 **故意带** `Retry-After:100` ⇒ 仍重试并成功）、`remote_search_rejects_response_body_beyond_the_read_cap`
  （>8 MiB ⇒ `Invalid`；用**合法** `evidence[0].text` 撑大，避免与畸形 JSON 混淆）。尝试次数显式清点。
- `knowledge-pipeline` spec 新增 4 条 Requirement（各 1 Scenario）。

**计数（现测）**：`remote.rs` 测试 36 → 40（+4）；门控权威总数见报告 §六。

**如实披露**：不断言真实网络下的退避时序；不断言 `Retry-After` 语义正确性（只钉本客户端选用哪个退避来源）；
「5xx 忽略 Retry-After」依赖既有设计，若将来有意改动应**先改设计再改判据**；registry 无 H 条目需改。

见 [W120 报告](reports/2026-10-16-w120-remote-retry-budget-closed-world.md)、[ADR 0098](adr/0098-remote-retry-budget-closed-world.md)、
`openspec/changes/archive/2026-10-16-w120-remote-retry-budget-closed-world/`。

### W121（2026-10-16）：Operation 有界预算的运行期终止语义闭世界守卫

**缝（现测）**：`remote.rs` 主线已勘尽，本轮**换 crate**，勘定安全层 `Operation`
（`nai-security/src/lib.rs:30-73`，所有带界操作共用的预算载体）。既有测试只钉了**构造期**
（`CEILING == 30s`、`new(CEILING).is_ok()`、越界被拒）；**运行期终止语义整段零判据**：
① `check()` 先判 cancel 再判 deadline（58-66）——既取消又超期 MUST 报 `Cancelled` 而非
`DeadlineExceeded`（两者上层处置不同）；② `remaining()` 单调不增、超期为 0（70-72）；
③ `stopped()` MUST ≡ `check().is_err()`（67-69）；④ `cancel()` 经 `Arc<AtomicBool>` 跨克隆共享（32/55-57）。

**裁定**：判定面闭合，零生产代码改动——只补运行期守卫；**不重复钉已钉住的构造期**。
- `crates/nai-security/src/lib.rs` tests 模块新增 4：`check_reports_cancellation_before_the_deadline`
  （「同时成立」构造 ⇒ 真正钉住优先序）、`remaining_never_grows_as_time_passes`（断言严格变小）、
  `stopped_is_exactly_check_failure`（三情形逐项核对等价）、
  `cancellation_is_shared_across_cloned_handles`（克隆侧也 stopped）。
- `runtime-composition` spec 新增 4 条 Requirement（各 1 Scenario）。

**计数（现测）**：`nai-security` 单测 5 → 9（+4）；门控权威总数见报告 §六。

**如实披露**：只钉可判事实（优先序/单调/一致/共享），不断言真实墙钟精度；单调性断言含 `sleep`，
属单调而非精确时长，不受正常调度抖动影响；不断言跨进程/重启后的取消语义（仅进程内共享）；
registry 无 H 条目需改。

见 [W121 报告](reports/2026-10-16-w121-operation-budget-closed-world.md)、[ADR 0099](adr/0099-operation-budget-closed-world.md)、
`openspec/changes/archive/2026-10-16-w121-operation-budget-closed-world/`。

### W122（2026-10-16）：`tested` 的证据可核验（registry 状态回填第一批）

**转向**：W113–W121 是判定面守卫轮，`tests/registry.yaml` 自 W112 起未动（`git log W113..HEAD -- tests/registry.yaml`
为空）⇒ 判据密度上升但**验收状态零推进**。本轮起**从改 registry 状态入手**推进 R1。

**立项判据（实测）**：`admission-registry` 声明「`tested` 仅可用于已有归档实测证据的项目，且证据 MUST 指向真实报告
与测试计数」，但 `registry.test.mjs` 中 `grep evidence` **只命中三处 `landing` 内容锚点（W93）** ⇒
`acceptance[].evidence` **零判据**，可写空/写不存在路径/指向**未跟踪**文件而门控全绿。

**裁定**：①**A13 升 `tested`**（命题为静态结构事实；`tests/platform/platform-matrix.test.mjs` 22 项经
`engineering_checks` 在 portable+full 门控**实跑**，实测 TAP `1..22 / # pass 22`）；②**A03 维持 `implemented`**
（结构守卫确已实跑通过，但剩余缺口是**外部真值**，本仓无从提供证据 ⇒ 按 spec 不升）；③其余 13 条缺口见报告 §三分类。
- `tests/registry.test.mjs` 新增 4（52→56）：三方向一起判（非空/在 `reports/`/是仓库成员）+ 闭世界覆盖与非空洞下限
  + 两条注入反例。**判定顺序先形状 → 再仓库成员 → 最后磁盘**（反序则随本机磁盘状态变化，违铁律二）。
- `admission-registry` spec 新增 3 条 Requirement（各 1 Scenario）。

**实测教训**：首跑 11/11 假阳性 `not-tracked` —— registry 的 `evidence` 相对 **`docs/`**，`.git/index` 成员集相对
**仓库根**；判据须先落 `docs/` 再判归属。基准靠推测写会得到恒假阳性或恒真的守卫。

**语义不变量**：`MET_STATUSES = ['implemented','tested']` ⇒ 升级**不改变** met/unmet 归类，对账守卫零影响。
状态分布：`implemented` 28→27、`tested` 10→11；其余不变。

见 [W122 报告](reports/2026-10-16-w122-tested-evidence-verifiable.md)、[ADR 0100](adr/0100-tested-evidence-verifiable.md)、
`openspec/changes/archive/2026-10-16-w122-tested-evidence-verifiable/`。

### W123（2026-10-16）：装配根接上真实会话，回答升级激活门（R10 接线）

**缝（现测）**：R10 缺口 =「真实会话注册表（装配根）未接线」。实测 `SessionGate` 只有 `nai-upgrade-core` 的
trait 与 `RehearsalSessions`（内存计数），`nai-runtime`/`apps/engine` **零命中**。

**裁定（用户定 A）**：`active()` = **在播**（`Running`/`Draining`）。**不取「一切未停止」**——本装配 `prepare` 后会话即
`Created`，那会让激活永久 defer ⇒ 门恒挡＝死门。**不可观测 ⇒ fail closed**：会话锁 busy 时 MUST 返回错误、
MUST NOT 返回 0（返回 0 等于谎称「无人活跃」，会让版本切换在开播中发生）。

**改动**：`Composition` 实现 `ActiveSessionGate`（读**真实** `Session`）；新增 `nai-runtime → nai-upgrade-core`
依赖（`runtime→shared` 合法）；`tests/composition.rs` 新增 2 条（真实 lifecycle 双向 + 握手造竞争 ⇒ Conflict）
⇒ 12→14 全绿。

**registry 判定**：**R10 维持 `implemented`** —— 本轮接的是「能答 gate」，运行时**仍无升级激活调用点**
（无 `UpgradeTransaction` 使用处）⇒ 按 ADR 0100「守卫通过 ≠ 本项达标」，不升 `tested`。

见 [W123 报告](reports/2026-10-16-w123-runtime-session-gate.md)、[ADR 0101](adr/0101-runtime-session-gate.md)、
`openspec/changes/archive/2026-10-16-w123-runtime-session-gate/`。

### W124（2026-10-16）：有界存储维护的零覆盖上限补齐（R08 补覆盖）

**缝（现测）**：R08 此前只有一句「WAL/配额逻辑部分覆盖」，无载体。实测零覆盖：`MAX_PAYLOAD_BYTES` **0 引用**、
快照 mutable journal 规则 **0**、`MAX_BYTES` **0**（而遥测缓冲有 9 处 ⇒ 是部分覆盖而非整项未测）。

**改动**：`MAX_PAYLOAD_BYTES` 改 `pub(crate)`（判据**引用**上限而非复制字面量）；`tests.rs` +2 条判别性判据
（载荷 `cap/2` 过 / `cap+overhead` 具名 `RESOURCE_EXHAUSTED`；快照三 sidecar 各拒一次 `CONFLICT`
**并带对照**：删 sidecar 后同一快照必须能恢复）⇒ 55→57 全绿。

**registry**：**R08 维持 `implemented`**（256MiB / publication / knowledge 的上限仍零覆盖）。

见 [W124 报告](reports/2026-10-16-w124-storage-bounds-carriers.md)、[ADR 0102](adr/0102-storage-bounds-carriers.md)、
`openspec/changes/archive/2026-10-16-w124-storage-bounds-carriers/`。

### W125（2026-10-16）：R08「存储维护有界」的口径与名册（快照/发布族覆盖）

**缝（现测）**：ADR 0102 把 R08 的缺口写成 4 项常量。按「具名拒绝（或具名丢弃计数）」普查
`crates/nai-storage`，约束**单次写入或单份快照/备份可占用资源**的上限实为 **19** 项，
而本轮前**只有 2 项有载体** ⇒ 其余 17 项可被抬高或删除而**零测试变红**。逐项点名既不全、也没给口径
（D03 的原始存储边界是「登记的不可变文件**数量/大小/路径受限**」）。

**改动**：`knowledge`/`publication`/`snapshot` 的 6 个上限常量改 `pub(crate)`；`publication` 的**合并拒绝**
拆成 `snapshot chunk count bound` / `snapshot chunk byte bound`（合并时一条计数夹具会替字节上限背书）；
`tests.rs` 修掉唯一一处复制字面量并 **+6 条判据**（名册幅度 1 + 边界 5）⇒ **57→63** 全绿。

**要点**：幅度判据管「上限悄悄变大」、边界判据管「闸门还在不在、边界在哪一侧」——夹具从常量派生
⇒ 抬高常量**不会**让边界判据变红，缺一条就有一类漂移无人看守；发布上限按**所选文档合计**判定
（逐文档测试会判成通过）；快照读回两道闸门给出**不同**具名拒绝 ⇒ 拒绝可归因；`MAX_ARTIFACT`
**写入/读回**两侧同值同界；**稀疏夹具**（`set_len` 造逻辑长度，实测 0.39s）使「256MiB 级夹具代价过高」
的推迟理由作废。**注入验证**：三条独立注入各自命中对应判据，幅度判据与 artifact 写入判据保持绿。

**registry**：`R08` **维持 `implemented`**（名册 19 项：已覆盖 8、**剩余 11 项具名列出**）。下一轮从剩余 11 项
（`store`/`budget`/`knowledge` 的调用与批上限，夹具轻）入手收敛 → 届时才谈 `tested`。

见 [W125 报告](reports/2026-10-16-w125-storage-bound-roster.md)、[ADR 0103](adr/0103-storage-bound-roster.md)、
`openspec/changes/archive/2026-10-16-w125-storage-bound-roster/`。

### W126（2026-10-16）：R09 的下载阶段——续传、重问预算与哈希闸门

**缝（现测）**：R09 自 W15 起记「真实下载器（断流/重试/校验失败）未实现」。核实后更细：本 crate 的**每个入口
都只接收字节**（`verify_package(&[PackageFile])`、`install_offline(&[OfflineArtifact])`、
`prepare(Vec<PackageFile>)`），**没有一处决定「向哪一段要、短读要不要重问、何时放弃」**
⇒ 断流只能表现为「字节没到」，而「字节没到」与「下载失败」**在类型上无法区分**。
架构上也不能把 HTTP 客户端塞进来：`shared` 层、`lib.rs` 与 `offline.rs` 把「无网络依赖」写成**刻意**性质。

**改动**：新增 `src/download.rs`——`PackageFetcher`（传输）与 `ResumeLedger`（本地已持久化多少）两条接缝，
加上 `download_package` 编排。**短读是值**（可重问、被清点），**`Err` 是终局**（不重问）；
**偏移每次从台账读回**、append 后**回读确认**、哈希闸门的输入**读自台账**；
**完整但哈希不符 ⇒ 拒绝并先丢弃**持久化字节（否则下一次会从坏文件末尾续传，而那里永久不会被重取）。
哈希助手提为单一来源（`verify.rs::sha256_hex`），下载路径**引用**而非复制摘要。

**判据**：新增 `tests/download.rs` **20** 条，其中 **2** 条走**真实 loopback TCP/HTTP/1.1**
（测试内自写最小 peer 与 client，**零新增依赖**）：断言 peer 记账收到的 `Range` 偏移 == `[0, 1024]`
（断流后续传）与 `[0, 1, 2]`（预算耗尽且进度真实）。⇒ 该 crate **99 passed**（8 目标 + `Doc-tests`）。

**注入验证**：**10** 条独立注入，逐条可归因（M3 实测「抬高/挪动上界 ⇒ 边界判据变红、幅度判据不变」的成对分工）。
**自查抓到两处**：①初稿只有入口取消判据 ⇒ 循环内的停止守卫**未被覆盖**（按纪律即装饰），补两条判别性判据
（其一用「取到窗口就 cancel」的传输构造，不依赖墙钟）；②`bound_declared` 之后那条 `checkpoint`
与入口那条在同一直线路径、可观测差异为空 ⇒ 属「同一件事两处定义」，删除。

**registry**：`R09` **维持 `implemented`**（下载编排与故障语义已落判定面，真实分发端点/安装器/磁盘与 GPU 度量
仍是外部注入点）。下一轮按审计路径 A 续 `R10`（运行时升级激活调用点）。

见 [W126 报告](reports/2026-10-16-w126-download-resume-and-budget.md)、[ADR 0104](adr/0104-download-resume-and-budget.md)、
`openspec/changes/archive/2026-10-16-w126-download-resume-and-budget/`。

### W128（2026-10-16）：装配根驱动升级事务（R10 调用点收口）

**缝（现测）**：R10 的 W123 段逐字记「运行时仍无升级激活调用点」。本轮前
`grep -rn "UpgradeTransaction" crates apps xtask` 只命中 `nai-upgrade-core` 的定义与其自己的测试
⇒ 核心有 `activate`、装配根有 `SessionGate`（W123），**没有一处把两者接起来**。

**前置障碍（决定了第一步）**：`Prepared` 在核心之外**无法字面构造**（字段全 `pub` 但无构造器，且
`PreflightReport::checks` 私有）⇒ 调用点判据只能通过一次**真的** `prepare` 得到它；而 `nai-runtime` 的
dev-dependencies **够不到另一个 crate 的 `tests/`** ⇒ 先把散在 `tests/{plan,gates,upgrade}.rs` 三处的 demo
夹具提为 `nai-upgrade-core/src/rehearsal.rs` 的 `RehearsalPackage`/`demo_manifest`/`demo_facts`/`DEMO_CONTENT`
（纯增加、无新依赖、三个测试文件用例数**逐项不变**、core 全量 99 passed）。

**改动**：`crates/nai-runtime/src/upgrade.rs` 的 `Composition::stage_upgrade` / `activate_staged`（二者皆 `&self`
——不可变借用使「缓存活跃计数」在类型层面不可能）+ `UpgradeActivation`；`lib.rs` 导出与
`From<UpgradeError> for RuntimeError`。**暂存不问门、激活先问门**（门只答一次，由装配根自己持有的真实会话回答）；
**推迟是值不是错误**（`Deferred{active}`），被门控的包保持 `prepared` 并在静默边界**复用而不重暂存**；
门不可观测 ⇒ 原样上抛 `Conflict`；运行后的终局**原样**携带核心 `Outcome`（成因码 + 导出计数）。

**判据**：新增测试目标 `crates/nai-runtime/tests/upgrade.rs` **5** 条 ⇒ nai-runtime 91 → **96**
（Rust 侧目标 78 → **79**）；`nai-upgrade-core` **99** 不变。4 组注入逐条可归因（4／3／1／1 条红；I2 与 I3 的
红色集合**不相交**）；一处断言（「包被复用未二次暂存」）**按构造**成立、无注入可令其单独变红，已在测试注释如实标明。

**registry**：`R10` **维持 `implemented`** —— ①降档侧 `downgrade`/`require_rollback_compatible` 在核心之外
**恰 0 个调用点**（现测）；②真实安装器与真实分发端点仍是外部注入点（第④环真值缺口）；③ADR 0100 的 `tested`
门槛（`A03` 判例）。另如实登记：`apps/engine/src` 对 `upgrade` **0 命中**（引擎侧入口未建，本轮**不**建——
真实安装器不存在时它只能是演练路径，而「演练不得表示生产就绪」是本仓硬规矩）。

见 [W128 报告](reports/2026-10-16-w128-runtime-upgrade-call-site.md)、[ADR 0106](adr/0106-runtime-upgrade-call-site.md)、
`openspec/changes/archive/2026-10-16-w128-runtime-upgrade-call-site/`。

### W129（2026-10-16）：存储上限名册的行为覆盖（R08 收口，**升 `tested`**）

**缝（现测）**：W125 的 registry 段逐字记「仍不升 `tested`：名册 19 项**剩余 11 项零覆盖**」并具名列出。
「零覆盖」的判据是：11 条拒绝名逐条全仓 `grep`，命中数**均为 1**（只有定义处）⇒ 这些闸门可被删掉、
改成恒真、或把边界挪一格而**零测试变红**。W125 的幅度判据管「上限是不是它自称的那个数」，
**不**管「闸门还在不在、边界在哪一侧」。

**改动**：提取 **12 个具名常量**（11 项 = 12 条件，⑥ 是两条件一条目）；三条同名 `65536`（配置文本／事实编码／
候选编码）是**不同的对象** ⇒ 三个常量。**拆一处合并拒绝**——`store.rs` 候选路径的
`dependencies > 32 || encode > 65536` 配一个名 ⇒ 拆出 `candidate payload limit`（本轮**唯一**语义变化，
`ErrorCode` 不变）。两处 SQL 读窗口从上限**派生**（`LIMIT 上限 + 1`：撤销 4097 / artifact 513），
那个 `+1` 就是「后面还有」的检测机制本身。名册 8 → **20 常量（19 项）**。

**判据**：新增 `crates/nai-storage/src/tests/storage_bounds.rs` **8** 条（各一对夹具：**恰在界上必须过 /
越界必须具名拒绝**，夹具**从常量派生** ⇒ 抬高常量**不会**让它变红），+ 1 条**名册闭世界**判据
（文件层／元素层三分是划分／反方向；谓词按「顶格」而非可见性筛——否则私有的 `MAX_DIMENSION` 从后门溜走，
首跑该守卫即抓到它自己的作者）⇒ `nai-storage` 63 → **72**（全量 72 passed / 0 failed）。
**注入验证 8 组 / 17 条**真跑，逐条可归因，随后**逐字节还原**（`sha256sum -c` 7/7 OK）；
**R1 对照**（只动比较符/窗口、不动常量值）把名册幅度判据留绿 ⇒ 幅度钉与行为钉分工成立；
**R5**（⑥ 重合并）让**载荷**夹具拿到**依赖**拒绝名 ⇒ 拆名是承重的。

**registry**：`R08` **升 `tested`**（`implemented → tested`）——名册 **19/19** 同时有幅度钉 + 行为钉 + 闭世界成立；
D03 验收原文的「数量/大小/路径受限」由本名册承载，WAL/事务/备份由 D03 的 12 项存储测试承载；
审计对本项只列「名册 11 项零覆盖」一条，现已清空 ⇒ 无剩余缺口（对照 R10：剩余缺口是外部真值 ⇒ 不升）。
**如实披露**：⑨ `MAX_LEDGER_ENTRY_BYTES` **今天从被认可的路径走不到**（`nai-budget-core` 把字符串限在
256 字符、`units` 限在 32 键 × 64 字符 ⇒ 最大合法条目仅几 KB）——具名登记、设计不上手改，并配一条**会过期**
的可达性断言；本名册普查域**限于 `crates/nai-storage`**。

另**具名登记一处前轮文档缺口**（MUST NOT 顺手修）：`development-plan.md` 的小节 W108–W126 与 W128 都有，
**唯独 W127 缺**（`docs/reports/2026-10-16-w127-rebuild-in-one-entry.md` 是完整报告，但本文件无对应小节）。

见 [W129 报告](reports/2026-10-16-w129-storage-bound-roster-coverage.md)、[ADR 0107](adr/0107-storage-bound-behavior-coverage.md)、
`openspec/changes/2026-10-16-w129-storage-bound-roster-coverage/`。

### W130（2026-10-17）：S07 诊断面扫描（日志 / 诊断包 / 崩溃转储）

**缝（现测）**：registry `S07`（「无明文密钥」）的口径含**四面**，W36 只建了**仓库面**，其 notes 末句逐字写着
「日志/诊断包/崩溃转储的扫描仍未建，保持 implemented 不升级」。现测：全仓**无** `tracing`/`log` 依赖；
`REDACTED` 的唯一落点是 `Secret` 的手工 `Debug`（**已有**测试覆盖，不是缺口）；`diagnostic_refs` 无消费者；
仓库内**无任何代码写 `.log`**。唯一真实存在的诊断产物是 **CI 门控日志**：`.github/workflows/foundation.yml`
用 `tee` 写它，`scripts/ci-diagnose.mjs` 把其中的行发成**匿名可读的 check-run annotation**——泄漏面真实，
而**失败那一次**恰恰信息量最大（libtest 会转储失败测试的 stdout）。

**改动**：`xtask/src/secrets.rs` 新增**产物域**（仓库域**一字未改**，只加一处具名弱点注释）——
登记表 `ARTIFACTS {dir, producer, source(include_str!), marker}`（**产生者的名册**，只登记**有真实产生者**
的目录）、闭世界台账 `ArtifactLedger`（四桶各自独立累加）、`scan_tree`（缺目录是**值**；非 UTF-8
**有损解码后照样扫**；不跟随符号链接）、`check_artifacts`。CI：`tee` 目标改到仓库内约定目录
`.nai-diagnostics/`，新增 **`if: always()`** 的 `cargo xtask check --secrets` 步。门控登记：W95 成因闭集
+`ci-produced-artifact` 并配两条凭据（指向**消费者**与扫描器的 `producer:` 字段，刻意不指 workflow 的 `tee` 行，
以免两个在册条目互为证据）；W100 条件形状表 +`always`，**新增 R6**。

**判据**：新增 9 条 `--lib` 用例（二进制不丢 / 空集报 0 / 缺目录是值 / 闭世界可失败 / 递归 / 符号链接（`cfg(unix)`）/
登记凭据双向核验 4 断言）+ node **F10** ⇒ `nai-xtask --lib` **52 → 60**。**注入验证 11 条**真跑
（A1–A6 / B1、B1b / B2–B4），逐条可归因，随后**逐字节还原**（四文件 `sha256sum` 全部等于基线）；
**B1 只触发 R6**（R1/R2 未误报）、**B1b 同时触发 R6 + R3** ⇒ 两条规则各自独立触发；node 六文件 **110/110**。

**registry**：`S07` **保持 `implemented`**（不升 `tested`）——四面里**两面**（仓库、日志）已有真实产生者与判据，
**两面**（诊断包、崩溃转储）在仓库内**无产生者** ⇒ 在本仓库**建不了**（登记空目录不是覆盖，是**发通行证**）。
按 ADR 0100 §6 与 `admission-registry` 的 Honest backfill，剩下的缺口仍在 ⇒ MUST NOT 升。
**具名登记三处**（MUST NOT 顺手修）：①仓库域 `check` 的 `else { continue; }`（非 UTF-8/读失败静默跳过）——
只加注释；②`always`/R6 是**规则**（写规格），而新增成因取值/兑付格/`ARTIFACTS` 一行是**数据** ⇒
W95/W108 的规格不重复写（同一件事两处定义）；③**规格校验不在本机门控里，且归档前没有信号**——`openspec validate` 不在 `check --profile full` 的步骤集合里
（`engineering_checks` 只登记 `tests/contracts/*.test.mjs`），而 `validate <change> --strict` 对 **MODIFIED
的正文长度豁免**（`validator.js` 第 255–258 行逐字 `MODIFIED is left alone`）⇒ 超长的 MODIFIED 正文**只在
归档之后**才被看见；CI **有**两步规格校验（`.github/workflows/foundation.yml:93` 的 `pnpm spec:validate`
= `--all --strict`、第 94 行的 `validate --archived`），故 CI 迟到但会红。

**门控**：共跑 **4 次**——r1 红在 `crates/nai-runtime/tests/composition.rs`（`StorageError{DeadlineExceeded,
"operation stopped"}`）、r2 绿、r3 红在 `apps/engine/tests/pipeline.rs`（`run.status` 为 `None`、该文件
39.95s）、r4 绿。四条替代判据：错误类同族且全在 bring-up／子进程、失败集合**跨目标漂移**（composition 重跑
3 次里 run3 换用例；pipeline 重跑 **3/3 全绿** 22–25s）、相关文件 `git status` 为空（`apps/` 亦为空）、
重复跑全绿 ⇒ 判为**宿主瞬态**（composition 那条 W84 起已登记）。⚠️ 限并发（`RUST_TEST_THREADS=1`）
**只是减轻不是消除**（r3 正是在该旋钮下红的）⇒ 结论不以「限并发后全绿」为依据，处置**不是**代码修正。
最终绿（r4，6m41s）：Rust **1045 passed / 0 failed**、**79** 目标 + **18** `Doc-tests`、Node **13 套件 324/0**，
与 W129（1037 / 79 / 323）逐项吻合。门控在**全部改动定稿后**重跑，故日志与提交字节对应。
⚠️ **归档后 `validate --all --strict` 首跑红**：两条 Requirement 正文越过 500 字符上限（**604** / **838**）——
根因是把两条行为塞进一条正文、且 `always` 规则跨两规格各声明一遍 ⇒ **就地重分 MODIFIED + ADDED 重新归档**
（两条 validate 回到 **43/0** 与 **128/0**）。

见 [W130 报告](reports/2026-10-17-w130-diagnostic-artifact-secret-scan.md)、[ADR 0108](adr/0108-diagnostic-artifact-secret-scan.md)、
`openspec/changes/archive/2026-10-17-w130-diagnostic-artifact-secret-scan/`。

### W131（2026-10-17）：S10 子句一「`local_only` 不外发」

**缝（现测）**：registry `S10` notes 逐字写「**`local_only`/凭证边界已实现**；长期画像未建」，但字面
`local_only` 在 `crates/`、`apps/`、`xtask/`、`scripts/`、`tests/` 里**零命中**——唯一出现它的地方就是
registry 这一行自己 ⇒ **可判事实的不实陈述，没有实现体**。基线里 `local_only` 出现 4 次（INV-17 行 89 /
§13.2 / §281 / §563），口径一致。三条子句逐条现测：①**零落点**；②画像默认关闭**已建且真执行**
（`MemoryPolicy` 六项在 `admit_write` 里执行，`evaluate/memory.rs` 行 189–222）；
③撤销与删除按期限清除**已建**（`ForgetTrigger::Ttl` + `revoke_knowledge` + `purge_memory_body`）
⇒ 本轮范围**只有子句一**。

**改动**：承载物 `migrations/sqlite/0010-document-local-only.sql`
（`documents.local_only INTEGER NOT NULL DEFAULT 0`）+ 版本号成套**六处**同步（`migration::VERSION` 9→10、
`SQL` 数组、`backup.schema.json` const、Rust 契约样本断言、`schema.test.mjs` 样本含「上一版 MUST 被拒」+1、
TS 生成物）；`ImportedDocument.local_only` **必填无默认**。判定面 `crates/nai-knowledge-core/src/egress.rs`
（`plan_egress`：两桶闭世界 + 具名扣留 + 判定单元 `(document_id, revision)` + 空集报 0）。
执行体 `Store::remote_egress_targets`（域＝活动快照 ∩ 未撤销 ∩ `kb_scope`，标记**从存储读出**，
非 0 的存疑取值按**被标记**读）。

**判据**：判定面 4 条 + 执行体 8 条 + 迁移 1 条。`nai-knowledge-core` **55/55**、
`nai-storage --lib` **81/81**、`schema.test.mjs` **30/30**、`registry.test.mjs` **56/56**。
**注入验证 13 条**真跑：**12 条真红**且红的断言层／用例逐条可归因（注入 1 vs 2 红的**断言层**不同
⇒ 具名扣留与闭世界是两条独立判据；注入 8 vs 9 红的**用例**不同 ⇒ 两条域判据互不顶替）；
5 个被注入文件全部 `sha256sum -c` 逐字节还原。

**刻意不做（三条，理由写进 ADR 0109）**：①判定面**不带 policy 参数**——「上传是否被允许」是
`sync` 的 `allow_document_upload`，同一开关答两次会漂移（W88/PD-31）；②**不引入新的条数上限**——
规模由 `MAX_SNAPSHOT_DOCUMENTS` 界定，再造一个数是第二处定义且**永不🔥**（装饰不是判据）；
③不动 `sync` 的入参。

**registry**：`S10` **保持 `implemented`**（不升 `tested`）——四环里①判定面②执行体已建并有测试覆盖，
但③调用方**未闭合**（`RemoteGateway::sync` 不消费这份清单、其入参仍由调用方给），④真实产生者**无**
（`sync` 零生产调用点）⇒ **没有任何代码路径会真的执行「按这份清单外发」**，与 ADR 0108 的 `S07` 同口径。
notes 就地 1:1 订正了那句不实陈述；**长期画像未建**（原有缺口，未变）。

**具名登记三处**（MUST NOT 顺手修）：①`sync` 不消费这份清单 ⇒ 「外发一定经过这份清单」**没有**
结构性保证，只有「存在这样一份清单」；②老行一律读到 `0`，其含义是「**从未被标记**」而**不是**
「已核实可外发」（后者是没有人做过的核对）；③**TS 生成物内容漂移本机无判据**——注入把
`backup.ts` 的 `db_schema_version` 改回 9，`schema.test.mjs` **30/30 全绿**（那份判据只断言
「文件存在与清单对齐」，不比内容），只有 CI 的 `cargo xtask schema --check` 能抓（本机缺 protoc 3.21.12），
与 W129 已登记的同名缺口是**同一处**。

**一处判据退化（本轮修掉）**：域里 `JOIN knowledge_active_snapshots` 这一句**最初没有任何既有用例能走到
它那一层**（既有两次发布的用例里修订都变了，旧快照行被 `s.revision=d.current_revision` 天然挡掉）。
这是 W127 第二种成因「注入不变红 ≠ 注入坏了」的**另一个方向**：不是被更早的闸门短路，而是**判据根本
没有覆盖那一层**。处置是**补能走到那一层的输入**（两次发布且修订未变 / 两个 `kb_scope`），不是改判据。

**门控**：共跑 **4 次**——r1–r3 红，每次红在 `apps/engine` 内**不同**的链接目标
（`pipeline` → `engine` → `nai_engine` bin）且**全在链接期**（`test result` 计数为 0，一条测试都没跑），
日志刷满 `error deleting lock file … 拒绝访问 (os error 5)`；r4 绿（**7m51s**）。
四条替代判据：错误类同族且全在 bring-up／失败集合**跨目标漂移**／`apps/` `git status` 为空／
逐目标单独跑全绿（`pipeline` 13/13、`engine` 2/2）；另核实 E 盘剩 48.3GB 且目录可写 ⇒ **排除磁盘满**，
判为**宿主瞬态，未改任何代码**。处置＝**有界重试预热**把 workspace 测试目标链接齐（第 6 次成功），
随后门控一次即绿。⚠️ 再次印证：**限并发只是减轻不是消除**（r1–r3 全在 `CARGO_BUILD_JOBS=1` 下红）。
最终计数：Rust **1058 passed / 0 failed**（W130 为 1045 ⇒ **+13** == 4 判定面 + 8 执行体 + 1 迁移）、
`Running` **81**（80 目标 + 1 包装行）+ `Doc-tests` **18** ⇒ **98** 条 `test result`、Node **13 套件 324/0**、
错误类 **0**；前端门控 7 步全过。

**CI 首跑两平台都 failure，定位后判为既有基线**：ubuntu 红在步骤 9 `cargo xtask schema --check`
（exit 101，**本机无 protoc 无法复现**，windows 同步 success；W130 时两平台都 success）；
windows 红在步骤 10 门控，经 W130 的匿名 annotation 通道读到失败行
（`storage_bounds::the_managed_artifact_count_bound_...` 报 `DeadlineExceeded / "operation stopped"`，
即 `Operation` 的 5s 期限超时）。**本机以 CI 同款默认并行度复现**：带本轮 8 条用例 3 次里 2 次红、
红的用例每次不同；**摘掉本轮 8 条后仍 3 次全红** ⇒ **与本轮改动无关**，是既有基线；
`RUST_TEST_THREADS=4` 下 3 次全绿 ⇒ 给 CI 门控步加 `env: RUST_TEST_THREADS: "4"`（环境适配，
未动任何期限常量与断言），改后 `workflow.test.mjs` 14/0、`step-config.test.mjs` 16/0 仍绿。
⚠️ **根因具名登记不修**：一批期限敏感断言在 CPU 争抢下会误报（W84 同族）。
**第二次观测**（限并发后）：ubuntu **success**（457s，且 `schema --check` = success ⇒ 上一轮 ubuntu 的
exit 101 是**环境瞬态**）；windows **cancelled**（1210s）——但门控步 **success**，是 `timeout-minutes: 20`
**不够用**被砍（W130 实测 windows 全跑完 15m43s，限并发后必然超出）⇒ 超时提到 **35**（预算调整，
未动期限常量/断言/步骤集合；`workflow.test.mjs` 14/0、`step-config.test.mjs` 16/0 仍绿）。

见 [W131 报告](reports/2026-10-17-w131-local-only-egress.md)、[ADR 0109](adr/0109-local-only-egress.md)、
`openspec/changes/2026-10-17-w131-local-only-egress/`。

### W132（2026-10-17）：H17 的 runtime 接线——把「层失败」送到界面

**缝**：`tests/registry.yaml` 的 `H17` notes 写「W66 已落判定面……**仍未接线**」。开工前现测：
`evaluate_degradation` 与 `assert_no_free_form` 在 `crates/`、`apps/` 里**只被测试引用**（生产零调用点）。
更关键：`DegradeVerdict::visible` 是**恒为 `true` 的构造常量** ⇒ 「无静默降级」钉在判定面**恒绿、是装饰**；
真正会坏的是判定到界面的 **transport**。本轮交付这段 transport。

**改动**：①呈现层承载物 `DegradationNotice` + `render_degradation_notices`（kernel：一条判定 ⇒ 一条通知、
不去重不合并、字段照抄、六层说明互异）；②承载物 `DecisionKind::Degradation`（判 **critical**——telemetry
写失败会落遥测缓冲 ⇒ 悄悄消失的降级正是静默降级）+ 迁移 `0011-decision-log-degradation-kind.sql`
（逐列重建、逐字复制含四个哈希列）+ 版本号成套**六处** 10→11；③接线 `crates/nai-runtime/src/degradation.rs`：
`record_degradation` 入参是**事实**不是判定结果，在生产路径上**真调用**两个判定，判定先于写入、违规零落盘；
`read_degradation_view` **只从链上解码**（不可解析 ⇒ 具名失败不静默跳过、空链报 `0`、域＝`degradation`）。

**判据**：kernel **29/29**（**24+5**）、runtime **9/9**（新文件）、`nai-storage --lib` **82/82**（81+1 迁移，
`RUST_TEST_THREADS=4`）、`schema.test.mjs` **30/30**、`registry.test.mjs` **56/56**。

**刻意不做**：不扩展 `CapabilityView` 契约——`CapabilityDescriptor` 描述**插件能力**，把 harness 层失败
映射进去要编造 `capability_id`/`plugin_id` 且 `PluginState` 无对应取值，那是在说「一个插件失败了」
而事实是「某一层失败了」；不实陈述比缺口更贵。另需 protoc 3.21.12（本机无）。

**registry**：`H17` notes 就地订正，**`status` 仍 `pending`**——四环里 ①②已建且有覆盖，
**③调用方（呈现层渲染）与 ④真实产生者（真实界面）未接线**；与 H15/H01/H02 接线轮惯例一致。

**具名登记（三处，本轮不修）**：①真实界面仍未接线（需契约扩展 + 壳体 IPC）；②关键种类的清单是**手写的**
（`tests/decision_log.rs` 逐字列四个 `DecisionKind`），本轮新增第五个 critical 种类而它**没有变红**——
它不声明闭世界，故无信号；③`required_str` 在 `assembly.rs` 与 `degradation.rs` 各有一份（合并要改
`assembly.rs` 的 10 处调用点，属范围外）。另：期限敏感断言在 CPU 争抢下误报（W84 同族，根因未修）。

**判据退化与方法论落点**：**K4 再实证 ADR 0109 的第二个方向**——写「首选级」而非「回退后的级」的坏实现
让 kernel 29/29 与 runtime 既有 8 条**全绿**（它们全用 `all_available()`，两种写法在该输入下构造性相等），
**只有本轮新补的回退用例红** ⇒ 处置是**补能走到那一层的输入**，MUST NOT 改判据。
**R2 首跑假绿**给出**第三种成因**：`cfg!(test)` 在**生产 lib** 里恒 false ⇒ 注入自身没改行为 ⇒
「注入后全绿」MUST 先怀疑注入，MUST NOT 直接记作「判据无判别力」。

**门控**：`check --profile full` **绿**（`EXIT=0`，12m24s；Rust **1073/0**、Node **324/0**、错误类 0、
前端 7 步）。**CI**：run `39004921781`（`head_sha` 回读一致）**两平台 success**，18m32s。

见 [W132 报告](reports/2026-10-17-w132-degradation-visible.md)、[ADR 0110](adr/0110-degradation-visible.md)、
`openspec/changes/archive/2026-10-17-w132-degradation-visible/`。

### W133（2026-10-17）：H01/H02 的缺失生产者——把「装配」从测试里的手工构造变成一段真实路径

**缝**：开工前现测 `grep -rn AssemblyPlan` 排除测试后只有定义与消费两处——**生产代码里没有任何一行
构造计划**，`record_assembly` 的入参从未被生产过。判定面（W69）与执行体（W104/W106）都已建，两端之间是空的。

**改动**：新建 `crates/nai-kernel/src/assemble.rs` 的 `plan_assembly`——只施加 §41.1 的顺序、只输出被
提供的段（绝不补空切片）、段内从尾部裁剪并记录被裁项与原因；1–3 段任何预算都不裁；未定义段名具名拒。
零业务常量（复用 `SEGMENT_ORDER`/`Segment::uncroppable`，上限全来自调用方）。判定面与执行体**零改动**。

**判据**：kernel 新目标 `tests/assemble.rs` **10/10**、runtime `tests/assembly.rs` **27 → 29**；
九组注入全部真红（3/2/1/1/1/1/1/1/4），三文件 sha256 逐字节还原。registry `H01`/`H02` **仍 `pending`**——
闭合的是「②执行体获得真实入参」，④真实产生者与 §41.2 初值标定未接线。**H03/H04 本轮未纳入**：
缺的是模型侧候选产生者，与 H01/H02 不同型，硬凑会逼出不实陈述。

**门控**：`check --profile full` **绿**（`EXIT=0`，289s；Rust **1085/0**（+12）、Node **324/0**、错误类 0、
前端全通过；首跑 `LNK1104` 为宿主瞬态，单跑 `demo` 19/19 已排除代码缺陷）。**CI**：run `39008291018`
**两平台 success**（ubuntu 7m / windows 21m，无非 success 且非 skipped 步骤）。

见 [W133 报告](reports/2026-10-17-w133-assembler.md)、`openspec/changes/2026-10-17-w133-assembler/`。

### W134（2026-10-17）：CI 上同一批测试被跑两遍——把「重复」补成一条可判的缺陷

**缝**：起点是「CI 太慢」（windows 腿 21–29 分钟）。先量，结论不是慢，而是**同一件事做两遍**——
`foundation.yml` 在 `check --profile full`（内含 `cargo test --workspace --exclude <harness>`）之后
又跑 7 条 `test --suite …` 步，包集**全部**是那次全量运行的子集。本机暖缓存、只计执行：这 7 条合计
**517 秒**（storage 125 / kernel 108 / scheduler 89 / session 77 / hosts 43 / knowledge 40 / provider 35）。

**为什么四层判据都没看见**：W95 步集闭世界／W97 覆盖闭包（管「漏」不管「重」）／W100 执行配置／
W101 目标绑定——四条都正确，四条都对「两个目标覆盖的是不是同一批测试」沉默 ⇒ **重复是共同盲区**。

**改动**：删 7 条重复步（workflow 与名册两侧现测 22 → 15）；新增 `scripts/contracts/step-overlap.mjs`
+ `tests/contracts/step-overlap.test.mjs`——两个判定步的覆盖互相包含（含相等）即具名报错，包集从
dispatch 臂与门控区域**算**出来；覆盖类别闭集 `gate`/`suite`/`non-test-target`，域外具名失败。
`suite` 类里「体是 `["test", …]`」与「体交给别的函数」（`contracts` 的 C++ 夹具）分开，后者返回
`null` 而非空集（空集会让包含关系对空集恒真）。

**判据**：新判据 **12/12**（对**未改动**的 workflow 先跑 ⇒ **9 通过 / 1 红**，红的那条正是 7 条重复）；
注入 **D1–D6 全真红**（1/1/1/7/2/1），三文件 sha256 逐字节还原。**五套既有判据的夹具锚点重勘**：
它们把被删步名当 `replace` 锚点 ⇒ 删步后注入变**静默 no-op**、「注入后应红」的用例反过来全红；
改锚到单行 `- name:` 的幸存步，并给三处补「锚点 MUST 命中」的现测断言。

**门控**：`check --profile full` **绿**（`EXIT=0`，6m48s；Rust **1085/0**——本轮零 Rust 测试变动、
与 W133 逐项吻合；Node **336/0**（+12 = 新判据 12 条）、14 套件（+1）；错误类 0；前端全通过）。
前两次门控红均为 `LNK1104`（`nai-runtime` → `nai-control-api` **跨目标漂移**），判据四条核实为
宿主瞬态，处置 = 串行预构建（13m31s，`LNK1104` 0）后再跑，未改代码与断言。

**刻意不做**：不拆 job、不把平台无关判定从 windows 撤掉——`step-config.mjs` 的 R3 明文禁止
「非平台相关 `ci-only` 判定被平台条件收窄」（那等于让它静默跳过另一个平台），要改得先改模型与
`tier-payment` 的 `ci` 面，属另一轮；不加编译缓存（`target/` 18G，超配额，且缓存不是「少做一遍」）。

**CI 首推红（已修，修复后两平台全绿）**：run `39016233527` 两平台 `failure`，170 秒早退在 gate 步，annotation 指向
`the reachability closed world must hold for the real repository`——新增的 `step-overlap.test.mjs`
**没有**登记进 `TEST_REGISTRATION_SITES`，而那条判据的扫描集来自 `.git/index` 的**已跟踪路径**
⇒ 门控跑时该文件还没 `git add`、**未跟踪 ⇒ 不在扫描集** ⇒ **本机全绿、CI 必红**。
修法两处缺一不可：站点表加 `xtask-engineering-step-overlap` + `registry.test.mjs` 的逐字清单 15 → 16。
**「未跟踪 ≠ 未登记」：以已跟踪集合为输入的闭世界断言，对本轮新文件是构造性盲的。**
修复提交 `4c2eb46` → run `39016724564` **两平台 `success`**（`head_sha` 回读等于推送 SHA；472 秒；
各 20 步，非 `success` 且非 `skipped` 的步 **0**，`skipped` 只有 Linux 专属两步与 `if: failure()` 的诊断步）。

见 [W134 报告](reports/2026-10-17-w134-ci-step-coverage.md)、`openspec/changes/w134-ci-step-coverage/`。

### W135（2026-10-17）：「未跟踪」不等于「未登记」——补提交集的另一半

**缝**：W134 收口时 CI 抓到的东西本机永远看不见（run `39016233527` 两平台红，annotation 指向
`the reachability closed world must hold for the real repository`）。W134 修的是**实例**，类还开着：
提交集 = 索引集 ∪ 补集，而 W84 的闭世界**只读索引**（`resolveSite` 刻意不用 `readdir`，W74/W75：
未跟踪 ⇒ 尚未承诺为仓库内容 ⇒ 不能充当覆盖证据）。那条理由对**覆盖**成立、对**提交**不成立——
§5 的暂存命令是 `git add -A`，它会把补集收进提交 ⇒ 未登记的测试文件提交前对判据**结构性不可见**，
提交后立刻可见 ⇒ 本机绿、CI 一 checkout 就红，且红在一条与该文件无关的断言上。
现测补集：未跟踪且未被忽略的条目**全部**来自当时未进 `.gitignore` 的 `target-check/`（12G 构建 scratch），其中 test-like **0** 条；该目录已于 W143 进 `.gitignore` ⇒ 本机与 CI 的补集都是 0（此处不再记计数：它是**工作区状态**，记下来只会再次过期）。

**改动**：新增 `readUntrackedPaths`（`git-index.mjs`，该模块**唯一**派生进程处，例外与代价写在原地）
+ `pendingTestFiles` / `pendingRegistrationErrors`（`test-reachability.mjs`）；`present ∩ tracked ≠ ∅`
具名失败（补集必须是补集）；接线到 `engineering_checks`、站点表（`xtask-pending-registration`）与
registry 的真实仓库用例（56 → 57 条）。**刻意不替换** `resolveSite` 的输入——换成工作区会让
**未跟踪的伪造消费者**重新进入覆盖集，那正是 W74 F2 要修的东西；本轮是正交加法，不是替换。

**判据**：`tests/contracts/pending-registration.test.mjs` **11 条**；注入 **I1–I8** 全真红，
其中 **I1 不打补丁**——工作区放一个未登记未跟踪的探针文件，新判据红、**旧闭世界 F0 依旧全绿**（盲区现场复现）。
**I3 抓出一个真空洞**：清扫谓词惰性时真实仓库用例与 F0 同时绿 ⇒ 补「清扫不惰性」前提（合成输入）后 4 红。
**现场证据**：本轮的测试文件诞生时自己就是未跟踪未登记的新文件，判据**先抓住了它自己**，错误文本逐字点名并给修法。

**门控**：`check --profile full` **绿**（`EXIT=0`，143s；Rust **1085/0**、Node **348/0**、15 套件、
错误类 0、前端全通过）。三次里前两次红、**成因不同**：①`LNK1104`（宿主瞬态，`tasklist` 无残留）；
②**真实缺陷**——`secrets::tests::the_workspace_itself_is_clean` 报 5 处 `openai-style`，全部来自新站点 id
`xtask-` + `engineering-pending-registration`（`sk-` 后恰好 32 字符 = `min_len: 32`）⇒ id 改短为
`xtask-pending-registration`，单跑该用例 46.20s 通过，**判据未改**（命名避让，不加豁免）。

见 [W135 报告](reports/2026-10-17-w135-pending-registration.md)、
`openspec/changes/archive/2026-10-17-w135-pending-registration/`。
**首推红（已修）**：run `39021305527` 两平台 `failure`，161 秒早退，annotation 两次都给出
`the untracked scan returned nothing — an empty input makes the pending judge vacuous`——
`assert.ok(scanned > 0)` 的输入是**补集大小**，而那是**工作区状态**（当时本机多出的条目全来自未进 `.gitignore` 的 `target-check/`，CI 干净 checkout 是 0 条；该目录已于 W143 进 `.gitignore`）⇒ 前提在 CI 上恒假。删掉该断言，反空洞改由**合成输入**前提承担
（活规格里那条 Scenario 同步就地订正）。**连续第二轮「本机绿 / CI 红」**：W134 是判据的**输入**少了新文件，
本轮是判据的**前提**用了工作区状态。

**修复后的收口观测**：修复提交 `971391d` → run `39022105815` **两平台 `success`**
（windows-latest 697s / ubuntu-24.04 361s，run 全程 705s）。逐平台 **20 步**里「非 `success` 且非 `skipped`」
为 **0**；`skipped` 只有第 8 步（Linux C++ protobuf，windows 侧）、第 11 步（失败时才跑的诊断注释，两平台）、
第 14 步（三语言契约套件，windows 侧）——与既有形状一致，不是本轮引入。

### W136（2026-10-17）：B07 的执行体——「讲品循环」从一次判定变成会跑的东西

**缝**：`B07` 自 W68 起登记 `pending`，notes 自己写着「交付的是**判定面**」。开工前现测四环：
判定面已有（`evaluate_pitch` 判一整份 plan 的快照，19 项测试），而 `nai-runtime` 对
`selling`/`PitchRunner` **0 命中**、`Composition` 无相关方法、`apps/engine` 的 `Script` 无讲品概念
⇒ 缺的正是第②③环。判定面的**形状**说明了原因：它判的是整条时间线的快照，而循环是**一次进一段**的，
每一步要问「现在能进这一段吗」——快照判定没有「上一次进入是什么时候」这个状态。

**顺带修掉一条弱判据**：冷却原先只比较**相邻且同段**的一对（`windows(2)` + 同段），于是
`selling@0 → spec@600 → selling@900`（冷却 1000ms）被判**合规**——它一对相邻同段都没有，而卖点
在 300ms 后就回来了。规格写的是「同一段落的**重复进入**」⇒ 读数改成该段自己的上次进入。

**改动**：kernel 新增 `PitchHistory`（最后一次 + 每段最后一次 + 计数）与 `evaluate_transition`，
`evaluate_pitch` 的 row 3 **逐条重放**它（同一件事只定义一处）；runtime 新增 `pitch.rs` 的
`PitchRunner`（`start` 先整份判定、`enter` **fail closed**、`pause`/`resume` 过 §5.7 检查点）与
`ResumeRecheck`（五面 × 三态，`Unavailable` 是**拒绝**）；`Composition` 加五个调用方方法。
拒绝分四族四码：`INVALID_ARGUMENT` / `CONFLICT` / `EVIDENCE_EXPIRED` / `CAPABILITY_NOT_READY`。

**判据**：kernel `tests/selling.rs` **19 → 25**、runtime `tests/pitch.rs` 新增 **12** 条；
注入 **I1–I7** 七组逐组真红，五个文件 `sha256sum -c` 逐字节还原。I1 顺带证明一件事：
把冷却两侧同时退回弱读数时，`the_incremental_transition_agrees…`（增量与批次一致）**仍然绿**
⇒ 「一致性」不是充分判据，**判别性样本（旧实现放行的那一种输入）不可省**。

**门控**：首跑 **88s** 红在 clippy（`collapsible_if` 5 处，**真缺陷**）；随后 **31 次**红在 `LNK1104`
且**失败目标两两不同**（逐目标单跑全绿、目录可写、无残留进程，并伴随
`error deleting lock file for incremental compilation session directory … 拒绝访问 (os error 5)`
⇒ 宿主持有增量会话目录，非代码）⇒ `CARGO_INCREMENTAL=0` + `CARGO_BUILD_JOBS=1`（**预链接与门控都带**）
后一次绿：**6m05s**、`EXIT=0`、`LNK1104` 0，Rust **1103 / 0**、Node **348 / 0**（15 套件）、前端 6 步全通过。
CI run **218**（`39032204063`）**两平台 success**（ubuntu 19/20 步、windows 17/20 步，跳过项全是平台专属
或「仅失败时执行」的步骤，**bad 0**）⇒ 本机的增量关闭是**环境适配**，未在 CI 侧复现、也没放宽判据。

**结果**：`B07` `pending → implemented`（**不升 `tested`**：`apps/engine` 0 命中，§5.7 五面重校验、
TTS 时长与播放采样、段落内容与话术三类真实产生者不在仓库内）。见
[W136 报告](reports/2026-10-17-w136-selling-loop-executor.md)、`docs/adr/0111-selling-loop-executor.md`、
`openspec/changes/archive/2026-10-17-w136-pitch-executor/`。

### W137（2026-10-17）：O05 的成本来源——把「升级成本显示」接上控制面

**缝**：`O05` 自 W15/W49 起 `pending`，notes 自己写着「控制面尚未暴露 `nai-upgrade-core` 的 plan 与
成本来源」。开工前现测四环：① 模型**已有**（`CostEstimate`，四分量 `Known`/`Unknown`）；② 控制面对
`/upgrades/plan` **0 命中**（契约声明了三条 upgrade 操作，均未标 `implemented-loopback`）；③ 呈现口径
已有 19 项覆盖但 `control.ts` **没有**升级方法；④ 包清单来自厂商包。⇒ 缺的形状是**②与③之间少一条线**，
而①的答案本来就在仓库里，所以这一轮是**接线**而不是造模型。

**在缝上还量到两件事（都不是推测）**：① 契约给 `/upgrades/plan` 复用了 `*jobResponses`（202 + `job_id`），
但 plan 不下载不暂存 ⇒ 没有可轮询状态，铸 `job_id` 是**伪造可观测面**；② 请求体上限是命令口径的
**4096**，而清单允许到 **65536** ⇒ 一个合法清单会变成静默 413。修 ②时又量到第三件：拒绝后**直接断开**会
带着未读数据给对端 **RST**，`413` 于是**不可观测**——「拒绝了」成了只有服务端知道的状态 ⇒ 改成
**有界排空**（`body_limit × 4`，超了放弃排空）。

**改动**：契约 `/upgrades/plan` 改 200 + `UpgradePlanView`（plan 是同步纯读），新增五个 schema，
清单结构**不重述**（真相仍在 `schemas/config/upgrade-package.schema.json`）；生成物本机再生。
控制面新增依赖 `nai-upgrade-core`（shared→shared），执行体 `upgrade_plan` 做四件事：`plan_schema` 校验 →
`UpgradePackage::parse` → `CostEstimate::from_package` → 四分量搬运；三道**表示性**闸门（币种非三字母
大写码 / 金额超 `2^53-1` / 清单不合规）各自具名拒绝且**不**产出成本面，方向取拒绝而非放宽既有呈现判据。
桌面 `parseUpgradePlan` 只认三键、成本一律交给 `parseCostEstimate`；`COST_DECLARED_BASIS_NOTE` 把
「未验签」与金额一同呈现。

**判据**：控制面 **9** 条（含「响应必须满足它自己声明的 schema」，`additionalProperties:false` ⇒ 多一个
`total` 也会红）、`tests/ui/upgrade-plan.test.mjs` **10** 条；注入 **I1–I9** 九组逐组真红（未知当 0、
去币种闸门、去金额上界、权限降为 read、体上限退回 4096、清单失败当成功、跳过体 schema、信封不判多余键、
成本透传不解析），四个文件 `sha256sum -c` 逐字节还原。

**顺带解除的前提**：W136 结尾装好的 `protoc 3.21.12` 让 `cargo xtask schema --check` 第一次在本机跑绿，
契约类改动从「只能手工同步生成物 + 靠 CI 兜底」变成普通轮次——本轮就是第一个受益者。

**勘误（本文件 4 处，只追加不改原文）**：W129 小节「只有 CI 的 `cargo xtask schema --check` 能抓（本机缺
protoc 3.21.12）」、W130 小节「exit 101，**本机无 protoc 无法复现**」、W130 小节末「另需 protoc 3.21.12
（本机无）」，以及更早一处「该再生的校验入口 `cargo xtask schema --check` 在宿主机**跑不了**（`EBUSY`）——
**CI-only** ⇒ 本机验不了的改动不满足可自主推进」——这四句的前提**自 W137 起都不成立**：本机现可跑
`schema --check`（`EXIT=0`，33 能力 / 112 消息 / 10 源，no drift），本轮就是第一个在本机改动契约并
自行复核的轮次。`docs/knowledge.md` 里同族的两句同样已过期，勘误段追加在该文件末尾（合计 **6** 处）。

**门控**：`cargo xtask check --profile full` **`GATE_EXIT=0`**（`CARGO_INCREMENTAL=0` + `CARGO_BUILD_JOBS=1`
+ 机外 `protoc 21.12`）：Rust 101 个目标 / **1112 通过 / 0 失败**；Node 13 个非前端套件 **291** + 前端
`test:ui` **62** + `apps/desktop → test` **5** = **358 通过 / 0 失败**；日志 4061 行内 `LNK1104` 与
`^(error|failures:|thread … panicked)` 均零命中。本轮 `LNK1104` 共 7 次（目标 **6 个互不相同**、报错指向的
exe 在盘上不存在），是有界重试（20×8s）过的，**未改代码、未放宽判据**。

**结果**：`O05` **保持 `pending`**——本轮补的是**来源**，`apps/desktop` 里没有真实渲染的升级面板
（`tests/ui` 不带 DOM），「显示」这个动词还没有主语；§30.1 第 4 条也因此从「与 O05 同一缺失前置」收窄为
**只缺 journal/执行状态**那一半。见 [W137 报告](reports/2026-10-17-w137-upgrade-plan-cost-source.md)、
`docs/adr/0112-upgrade-plan-cost-source.md`、`openspec/changes/archive/2026-10-17-w137-upgrade-plan-cost/`。

### W138（2026-10-17）：O02 的另一半——作业状态接上真实 journal

**起点**是 W137 结尾那句收窄：「§30.1 第 4 条现在只缺 journal/执行状态那一半」。去补那半时现测出三件事：
`upgrade_journal`（五态机 + `Store` 即 `UpgradeJournal` 的生产实现）**是真的**；
`impl UpgradeHost for` 全仓只有 `rehearsal.rs:153` 的 `RehearsalHost`（「holds no bytes and touches no disk」）
⇒ **执行者不存在**；而 `/jobs/{id}` 在控制面**零分支**、execute/rollback 也零分支 ⇒ **「先 202 再轮询」两头都是空的**。

**否决两个省事的做法**：① 让 execute 铸 `job_id` 并写一条 `prepared` 记录再 202——`Prepared` 之后一步都推不动，
那条记录会永远停在 `prepared`，而读数会让「准备好了」看起来像「正在升级」；② 新增第三个
`x-implementation-status` 值——`operationErrors` 的判据是「不在已实现表里 ⇒ MUST 没有该标记」，
加值必须先放宽这条闭世界，而既有表达已经够用。

**改动**：契约新增 `JobView`（`additionalProperties:false`，`step` 五值闭集且注明含顺序）与
`ErrorCode NOT_FOUND = 17`——16 个码里**没有**「所命名的对象不存在」这一格，于是「该 id 不命名任何事务」
与「作业面未接入」只能共用一个响应；`/jobs/{id}` 改 200/404/503 并标 `implemented-loopback`，
execute/rollback 增 503 声明但**仍不**标已实现。控制面加 `JobBackend`（照 `ApprovalBackend` 同形，
读装配根**同一把** store 锁）、`jobs_get` 三态、`upgrade_refusal` 具名拒绝；`UpgradeStep::ALL` 供
「契约值域 == 枚举」判据取用。

**顺带补上一个既有缺口（本轮勘定撞上的）**：引擎 `CONTROL_PERMISSIONS` 用满 8 条且**不含** `runtime.upgrade`
⇒ W137 那个标了 `implemented-loopback` 的 `plan` 对**唯一签发出去的令牌**恒 403。控制面用例自造 `Access`，
所以一直全绿。同一次改动把 `Access` 的条数上限从裸 `8` 改成从 `PERMISSION_VOCABULARY` 派生，并在**构造时**
拒绝表外权限名——拼错的授权（`runtime.reed`）原先会被接受，然后那条路由永远 403，**没有任何信号**。

**判据**：控制面 39 → **49**（+10）、`tests/ui/upgrade-job.test.mjs` **9** 条；注入 **I1–I7** 七组逐组真红，
其中两组特别值得记：**I4** 把拒绝消息缩成非空但无锚点的 `unavailable` 仍被判红（证明「只判非空」不够）；
**I7** 只**调换**契约枚举里两个值的顺序（集合完全相同）也被判红（证明「顺序也钉住」是判别性的）。
**I6**（删掉权限行）多条同红——权限是入口闸门，这是如实记录，不是判据重叠。

**门控**：`GATE_EXIT=0`（`CARGO_INCREMENTAL=0` + `CARGO_BUILD_JOBS=1` + 机外 `protoc 21.12`）：
Rust 101 个目标 / **1122 通过 / 0 失败**；Node 13 个非前端套件 **291** + desktop **5** + `test:ui` **71**
= **367 通过 / 0 失败**；日志 4126 行内 `LNK1104` 与 `^(error|failures:)` 零命中。
过程中 clippy 真红一次（`if_same_then_else`，两条 `runtime.upgrade` 分支合并不足）——**改代码**；
`LNK1104` 8 次、目标 6 个互不相同 ⇒ 宿主瞬态，**有界重试、未改代码**。

**结果**：`O02` **保持 `pending`**。journal 现在有**读者**但没有**写入方**（全仓无 `UpgradeTransaction` 调用点），
故「正在升级」不可看、「能否回滚」仍不可呈现——§30.1 第 4 条从「只缺 journal/执行状态」再收窄为
**读者已有、写者仍缺**。「装好了仪表盘而发动机不在」不是能开，MUST NOT 记作作业语义已跑通。
另 12 条复用 `*jobResponses` 的路由同样铸 `job_id` 而无状态来源，具名登记未修。
见 [W138 报告](reports/2026-10-17-w138-upgrade-job-state.md)、`docs/adr/0113-upgrade-job-state.md`、
`openspec/changes/archive/2026-10-17-w138-upgrade-job-state/`。

**CI**：推送 `bb2abba`，运行 `39048529222`，回读 `head_sha` 与推送 SHA 一致，
`foundation (ubuntu-24.04)` 与 `foundation (windows-latest)` 两平台均 `completed / success`
（各 20 步，API 口径）；非 success 项全部是 `skipped` 且逐条核到原因（Linux C++ protobuf 步在 Windows 不跑、
门控通过时「发布失败摘要为 annotation」不执行）。

### W139（2026-10-18）：勘定——utterance × frame-slot × mix-queue 的因果链该建在哪一层

**纯勘定轮，不改代码**。量出六条结论：① 身份宽度从 4 递减到 0（混流层是 0、`MediaGate` 队列元素是裸
`String`）；② epoch 在生产路径上消失（只在 `#[cfg(test)]` 夹具里）；③ 今天唯一有父键的是 SQL 那一行
`utterances`（`FK→sessions`）；④ 同一件未遂的事写了三遍且三遍都不报告（`arm`/`poll` 的 `queue.clear()`、
`AudioMixer::takeover` 报计数不报清单）；⑤ SQL 已有 6 条级联 `SET status=12 … NOT IN(11..15)`，
终态口径三处打架，分歧点在 11；⑥ **三层在任何一条进程路径里都不共存**（`AudioMixer::new` 的 11 处
全在 tests）。

于是答案不是「挑一层」，而是**只有 `MediaGate` 那一层有生产装配者**。
落点 **(e)**：新建 lineage registry，挂在 `MediaGate` 所在的 `(session, epoch)` 作用域。
见 [W139 报告](reports/2026-10-18-w139-causal-chain-appraisal.md)。

### W140（2026-10-18）：媒体因果链——把「清队列」改成点名并报告

按 W139 落点 (e) 动手。`crates/nai-media-core/src/lineage.rs`（新，零新增依赖）：`LineageId` 三元组、
`FacetKind` 五值闭集、`NodeState` 四值且终态由**一处**派生、`LineageRegistry`、`LineageReport`
（`count()` 由 `manifest.len()` 派生）。`MediaGate` 的 `arm`/`poll` 从 `queue.clear()` 改为
**取消并点名**；`enqueue` 登记 `PendingGate` 子节点，`consume` 释放它并在两视图不一致时**拒绝**。

三条判据形状（先写死再实现）：清点 vs 计数成对、终态含显式 `cancelled`/`recycled` 两格且一处派生、
宽限 `recycle_at_ms` 是**值**不是 `sleep`。判据 7 条（`tests/lineage.rs`）+ 接线 4 条（`tests/gate.rs`），
注入 4 组全部真红，还原后 `sha256sum -c` 逐字节 `OK`。

**诚实边界**：`FacetKind` 五值里只有 `UtteranceRow` 与 `PendingGate` 有登记者；
`enqueue`/`consume` 在生产路径上**没有调用者**；registry 88 条里没有对应条目，故**不**标任何条目为 `tested`。
见 [W140 报告](reports/2026-10-18-w140-media-causal-lineage.md)、`docs/adr/0114-media-causal-lineage.md`、
`openspec/changes/archive/2026-10-18-w140-media-causal-lineage/`。

**CI**：推送 `a75074a`，运行 `39082021461`，回读 `head_sha` 与推送 SHA 一致，
`foundation (ubuntu-24.04)` 与 `foundation (windows-latest)` 两平台均 `completed / success`
（各 20 步，API 口径）；非 success 项全部是 `skipped`（门控通过时的失败摘要步、Windows 侧两个 Linux-only 步）。

### W141（2026-10-18）：utterance 取值域——一处声明、白名单化可用性

承接 W139 第 5 结论与 N1（`utterances.status` 是裸整数且三套口径互相矛盾，W139 明确记为「独立一轮」）。
`crates/nai-storage/src/utterance_status.rs`（新，零新增依赖）：四个有写入者的具名取值
（`1` 待批准 / `6` 已批准 / `12` 已失效 / `14` 已拒绝）+ 三条带（待批准带 `1..=5`、不可用带 `12..=15`、
级联保护带 `11..=15`）+ `StatusClass` 五值闭世界（`classify()` 全域覆盖）+
`usable()` 白名单。生产源码里 6 + 3 + 3 + 9 + 3 处 status 裸字面量全部改为派生。

**分歧点 11 不裁定**：它留在 `ProtectedOnly`（只受级联保护、不是终态也不是活跃），
并具名登记为「语义未定、本仓零写入者」。本轮既**不合并**（保留两个集合）也**不放宽**（不把 11 加进可用集），
而是把差异归因到一处声明。

判据新增 8 条（`src/tests/status_domain.rs` 5 + 模块内 3），`nai-storage` 82 → 90。
注入 4 组全部真红；**首跑暴露一处盲区**（`usable_values()` 扫的区间太窄 ⇒ `usable()` 退化时
行为判据不红）⇒ 修派生链为扫全域后复测 4 条红。还原后 `sha256sum -c` 3/3 逐字节 OK。

**行为只变一处**：`11`、`7..=10`、`16..`、`0`、负数由「可用」变「不可用」；
已写入的取值判定完全不变，故既有用例全绿。

**诚实边界**：11 的语义仍未裁定；数据库层面**仍无** CHECK 约束（本轮只锁住代码一侧）；
`tests/registry.yaml` 88 条里没有对应条目 ⇒ **不**标任何条目为 `tested`。

见 [W141 报告](reports/2026-10-18-w141-utterance-status-domain.md)、`docs/adr/0115-utterance-status-domain.md`、
`openspec/changes/archive/2026-10-18-w141-utterance-status-domain/`。

**CI**：推送 `7d9839b`，运行 `39092207440`，回读 `head_sha` 与推送 SHA 一致，
`foundation (ubuntu-24.04)` 与 `foundation (windows-latest)` 两平台均 `completed / success`
（各 20 步，API 口径）；非 success 项全部是 `skipped`（门控通过时的失败摘要步、Windows 侧两个 Linux-only 步）。

### W142（2026-10-18）：utterance 取值域下沉到 schema（N1）

**起点**是 W141 报告 §八 的 N1：那一轮只锁住代码一侧，`migrations/sqlite/0001-foundation.sql` 里
这一列仍是 `status INTEGER NOT NULL DEFAULT 1`，直连数据库写 `7` / `0` / `-1` / `16` 照样成功，
而读侧会把它归成 `StatusClass::Unassigned` —— **数据损坏被当成一个合法状态**。

**决定一：CHECK 的域 = `classify` 不肯命名的那一批**（`1..=5` ∪ `6` ∪ `11` ∪ `12..=15`）。
于是 `0`、`7..=10`、`16..`、负数在存储里**不可表示**。否决了「只拒明显越界」（那等于把
`7..=10` 留在库里，而它们正是 W141 白名单化排除的那批）与「用两条 BETWEEN」（会放过带内新增值，
且无法与派生结果逐字比对）。

**决定二：整表重建必须在外键生效下完成**。`Store::open` 在 `migrate` **之前**打开
`foreign_keys`，而 `PRAGMA foreign_keys` 在事务内是 no-op（实测仍是 `1`）⇒ 迁移关不掉强制。
实测三条变体：无 defer ⇒ `DROP TABLE` 报 `FOREIGN KEY constraint failed`；
`defer ON` 但缺 `OFF` ⇒ 行插回来了、`foreign_key_check` 为空，但 `COMMIT` 仍报同一条错
（延迟违规是**计数**不是重新求值）；两者都在才成功。**这两个坑只在有数据的库上现形**。

**决定三：把 W141 那条判据的前提改掉，不是关掉它**。域外取值已写不进存储 ⇒ 原来
`[7,8,9,10,16,0,-1]` 那批样本无法构造。处置是拆两处：「域内但不可用」（`11`/`12`/`13`/`14`/`15`）
仍在 `status_domain.rs` 走真实 `Store::approve`；域外拒绝搬到 `status_schema.rs`，
判定位置从**调用时**前移到**写入时**（更早的闸门）。

**判据新增 4 条**（`status_schema.rs` 3 + `migration.rs` 升级用例 1），`nai-storage` 90 → **94**。
期望值从 `classify` **派生**、读的是**存储里的建表语句**（不是迁移文件文本）—— 绑死两个方向：
改域不写迁移 ⇒ 红；改列表不改域 ⇒ 红。注入 4 组全部真红：I1 列表放宽 ⇒ 3 条；
I2 缺 `defer ON` ⇒ 1 条；I3 缺 `defer OFF` ⇒ 1 条（**与 I2 同一条用例、同形消息，
不能区分缺哪一份，归因靠两次独立注入**）；I4 `PENDING_BAND_HI` 5→7 ⇒ 3 条。
还原后 `sha256sum -c` 4/4 逐字节 OK。

**诚实边界**：`Unassigned` 仍留在 Rust（全域函数的完备性），升级后只是**造不出**未分类的数据；
`11` 的语义仍未裁定；迁移只在本机 SQLite 上实测（不是两套实现互证），证据是「一条真实子行」
级别的，**不是**生产库规模；`registry.yaml` 88 条仍无对应条目 ⇒ **不**标任何条目。
W141 那句「数据库层面**仍无** CHECK 约束」由本轮解除，ADR 0115 已追加勘误段。

见 [W142 报告](reports/2026-10-18-w142-utterance-status-check.md)、`docs/adr/0116-utterance-status-check.md`、
`openspec/changes/archive/2026-10-18-w142-utterance-status-check/`。

**门控**：`GATE_EXIT=0`，102 条 `test result` / **1145 通过 / 0 失败**（85 目标 + 18 Doc-tests；
Node 15 套 367 通过；前端 7 步全过）。中途 `LNK1104` 两次门控 + 五次预热各自折在**不同**目标上
⇒ 判据取「逐目标能过」（单包 9+9 全过）⇒ 非代码缺陷。**两条新操作事实**：
`cargo test --keep-going` 不存在（只有 `--no-fail-fast`，那只管跑测试），收敛构建要用
`cargo build --workspace --tests --keep-going`（一次即绿）；且单包预构建**不能**替代 workspace
预构建（同一测试目标在不同 feature 合并下哈希不同）。

**CI**：推送 `b3ccab4`，运行 `39098953192`，回读 `head_sha` 与推送 SHA 完整 40 位一致，
`foundation (ubuntu-24.04)` 与 `foundation (windows-latest)` 两平台均 `completed / success`
（各 20 步，API 口径）；非 success 项全部是 `skipped`（门控通过时的失败摘要步、Windows 侧两个
Linux-only 步）。

### W143（2026-10-18）：三条「没有判定面」的尾巴（N4/N5/N6）

**起点**是 W141 报告 §八剩下的三条。它们的共同形态不是「改哪一行」，而是「**该不该被守**」——
既没有守卫在看，也没人说清不守的代价。

**N4（判据补缺）**：写入面有四个取值，裸字面量只钉了 `12`（撤销级联、重建保留）与 `14`（拒绝），
`1`（待批准）与 `6`（已批准）一条都没有 —— 而这两个恰是**活着**的两个。新增
`record_candidate_stores_one_and_approve_writes_six`：两条断言都走生产路径、都从存储读回、
都不引用常量。**为什么这里允许裸字面量**：它钉的是「落盘的数据是几」，不是「常量写成几」——
`utterances.status` 是数据契约（`DEFAULT 1`、`0012` 的 CHECK、既有库里的历史行），
常量改了而数据没迁，只有这里会红。两次注入（`1→2`、`6→5`）各自**只**令该用例红，
`left/right` 分别指向两条断言 ⇒ 具判别性。顺手把三处复写的样本前置收成
`seed_candidate` / `set_status` / `stored_status`。`nai-storage` 94 → **95**。

**N5（构建缓存进忽略集）**：`target-check/`（12G、W112 起的第二份 `CARGO_TARGET_DIR`）一直未忽略
⇒ 24,797 条补集里的 24,796 条来自它，既是两次暂存事故的源头，也让「未跟踪也要登记」这条判据
在本机与 CI 上形状不同。加 `/target-check/` 后复测补集 **0**。**具名代价**：那 24,796 条退出
凭据扫描域。接受它的理由不是「无害」，是：CI 上从不存在它（变动只让两边**一致**）、
它与 `/target/` 同类、需要被扫的产物应当**进仓库**（`/.nai-diagnostics/` 是先例）。
三处复述旧前提的表述分流订正：`pending-registration.test.mjs` 与 `development-plan.md` 就地改；
W135 报告追加勘误段；归档的 W135 变更**不改**（冻结快照）。订正时另抓到一处本来就不对的笔误：
那段注释说配对物是 `scanned > 0`，而它在 W135 同轮就被删掉了。

**N6（Why 段上限的裁定）**：三路互证 —— ①1414 字符 Why 的探针变更下 `validate --all --strict`
仍 `44 passed / 0 failed`（它根本不读 `proposal.md`）；②`validateChange()` 的**唯一**调用点是
`archive.js:1153`，包在 `if (!json)` 里、上游注释写明 non-blocking（此前记作「无调用方」，本轮订正）；
③存量 139 目录 / 137 可解析 / **32 份超 1000** / 最长 2611。**裁定：不设门控** —— 执行点在依赖里
且它自己选择不阻塞；它守的是阅读性而非行为（给不出「只有它错时才红」的样本）；存量证明它从未
被当作硬约束。代价是四条事实进 ADR 与本报告，本轮变更的 Why 段实测 **638** 字符（样本，不是判据）。

见 [W143 报告](reports/2026-10-18-w143-boundary-closeout.md)、`docs/adr/0117-repository-boundary-ignores-and-why-limit.md`、
`openspec/changes/archive/2026-10-18-w143-boundary-closeout/`。

**诚实边界**：不设门控就是**没有人检查**，那行提示 MUST NOT 被引用成「已通过」；扫描域真的变小了
（判据输入面的收窄，不是零代价）；2 份归档 proposal 结构性缺段（缺 Why / 缺 What Changes）至今
无人修，且不会被任何判据检查；`13`/`15` 两个幽灵值仍是「有分类、无写入者」。

**门控**：`GATE_EXIT=0`，102 条 `test result` / **1146 通过 / 0 失败**（含 18 Doc-tests；W142 是
1145，+1 即本轮新增那条），Node 367 通过，前端 7 步全过。首跑红在既有的间歇 `LNK1104`
（`memory-<hash>.exe` **不存在**、无残留进程 ⇒ 与 W136/W142 同型）⇒ 串行预构建一次全绿后复跑即过，
**未改代码、未放宽判据**。两条 validate：43/0（active）与 **140/0**（`--archived`）。
`openspec archive` 没有打出 Why 超长提示 —— 本轮变更的 Why 实测 **638** 字符（样本，不是判据）。

**CI**：推送 `769ee2d`，运行 **`39104837949`**，回读 `head_sha` 与推送 SHA 完整 40 位一致，
两平台均 `completed / success`（各 20 步，API 口径；`skipped` 只有 ubuntu 的第 11 步与 windows 的
第 8/11/14 步，与 W130 起的形状逐条一致）。

### W144（2026-10-18）：作业面闭世界 —— 15 条「铸了 `job_id` 却没有状态来源」的声明

**起点**是 W138 报告 §五第 1 条，经 W143 §八第 5 条转交。事实形状：`control.yaml` 有 **15** 个操作
声明 `202 + JobAccepted`，而唯一读作业状态的 `GET /jobs/{id}` 只读 `upgrade_journal` 一张表
（契约自己写着「only upgrade jobs have a journal today」）⇒ 其余 14 条铸了一个**指不到任何状态**
的 id。`JobAccepted` 在生产侧**零生产者**，15 条路由在路由表里**零分支**，全部落兜底 404。

**计数订正**：W138 写「12 条」，清单里列 13 个端点（其中 4 种写法在契约里根本不存在），
而它自己记的 `grep -c` 是 15。本轮用解析器口径定案 **15**（`remote-knowledge.yaml` 为 0）。
「12」是一次靠记忆汇总的产物，`grep -c` 反过来是对的。W138 报告不就地改（已发布），
订正落在 W144 报告 §一 与 ADR 0118。

**收口方式不是实现 15 套状态机**（那是 15 次迁移，且每条的状态形状至今没人设计过），
而是让「声明了 202 却没有状态来源」**不可能再静默**：每条 MUST 在册（`JOB_SURFACES`），
在册项 MUST **恰有其一** —— `kind`（真能被轮询）或具名的 `blockedBy`（今天不铸 id 的理由）。
判据形状不是新造的：契约早为共享 id 空间留了 `JobView.kind` 判别键，判据只是让它两个方向都成立。

**两类 `blockedBy` MUST 分开**：13 条 `no_handler`（零分支 ⇒ 兜底 404）与 2 条
`refuses_without_installer`（有分支 `:628/630` → `upgrade_refusal`，`:1121` 写着
`no job id is minted`）。混同会让「做不到」与「没有这条」在客户端不可区分（ADR 0113 同一条纪律）。
每个取值带一个**源码锚点**。`kind` 的锚点取 `"kind": "upgrade"` 而不是裸的 `"upgrade"`——
同一个文件里 `upgrade_refusal` 的类别名也是它，只锚那个词会让「reader 不再报这个 kind」永远不红；
用例里有一条断言专门钉住这个选择（裸词 >1 次、带判别键恰好 1 次）。

**判据分两层**：`jobSurfaceErrors`（契约侧，吃解析后的文档对象）与 `jobSourceErrors`
（仓库侧，吃 `.git/index` 路径集 + 源码文本，`readSource` 由调用方注入、模块不做 I/O）。
合成样本 MUST NOT 从真实文档克隆：实测 14 条共用 `&jobResponses` 别名 ⇒ YAML 展开后是**同一个对象**，
而 `structuredClone` **保留共享引用** ⇒ 改一处等于改 14 处。三条变异（删一条登记 / 把
`upgrades/execute` 标成 `kind` / 清空 `JobView.kind.enum`）各自产生**恰好一条**具名错误。

见 [W144 报告](reports/2026-10-18-w144-job-surface-closed-world.md)、`docs/adr/0118-job-surface-closed-world.md`、
`openspec/changes/archive/2026-10-18-w144-job-surface-closed-world/`。

**诚实边界**：`blockedBy` 的取值本身仍是声明，锚点只证明「那句源码还在」，不证明「这条路由真的
没有分支」；`JobAccepted` 仍然零生产者（被**登记**，不是被消除）；今天没有一条在册项带 `kind`，
所以「`kind` ⇔ 已实现」的**正面路径尚无真实样本**，第一次真正接上作业状态时才会第一次生效；
`remote-knowledge.yaml` 的作业面显式登记为 `{}`（「看过，没有」与「忘了」是两件事）。

**门控**：`GATE_EXIT=0`，102 条 `test result` / **1146 通过 / 0 失败**（含 18 Doc-tests；本轮未加
Rust 用例，与 W143 持平），Node **371** 通过（+4），前端 7 步全过。首跑红两次都不是代码缺陷：
一次是我自己的探针被 `readdir` 扫到又被删掉（TOCTOU，`ENOENT`），一次是既有的间歇 `LNK1104`
（串行预构建一次全绿后复跑即过）。**未改代码、未放宽判据。**
`openspec validate --all --strict`：**44/0**（W143 是 43）。

**CI**：推送 `a01962f`，运行 **`39109328945`**，回读 `head_sha` 与推送 SHA 完整 40 位一致，
两平台均 `completed / success`（各 20 步，API 口径；`skipped` 只有 ubuntu 的第 11 步与 windows 的
第 8/11/14 步，与 W130 起的形状逐条一致）。

### W145（2026-10-18）：`blockedBy` 的取值由路由器自己作证

**起点**是 W144 报告 §五第 1 条（经 §八第 2 条转交）：「`blockedBy` 的取值本身仍是声明。
锚点只证明『那句源码还在』，不证明『这条路由真的没有分支』。」本轮先把它**量**清楚：

| 事实 | 实测 |
| --- | --- |
| 在册项 | 15（13 × `no_handler`、2 × `refuses_without_installer`） |
| 路径字面量出现在 `crates/nai-control-api/src/tests.rs` 的在册项 | **1**，且那条用例的意图是「拒绝」，不是「分类」 |
| 路由器权限条件 / 路由形状 | 10 / 13（其中只有 2 条是作业面在册项） |

⇒ **13 条 `no_handler` 从未被任何执行面判据碰过**，而这 13 条恰恰是「这条路由不存在」的全体。

**收口是两件事**：① 15 条分类挪进 `tests/job-surface.json`，契约侧（`JSON.parse`）与执行侧
（`include_str!` + `serde_json`）读**同一份字节**；② `crates/nai-control-api/src/tests.rs` 新增
`the_router_treats_every_registered_job_surface_as_declared`，逐条把 `(method, path)` 打进**真实
路由器**，判「分类 ⇔ 响应」。

**为什么不解析源码**（ADR 0119 决定 1）：`path == "..."` 只是条件文本，它是否被执行正是「有没有
分支」这个问题本身；链子有权限链与派发链**两处**，靠 `starts_with`/`ends_with` 拼路径（
`upgrades/{id}/rollback` 没有完整字面量），拼接规则本身是一条没人验证过的判定；而行为探针红时
直接给出「期望 404 得到 503」和响应体。一条真实请求就是「接线真的发生了」的证据。

**三类形状**：`no_handler` ⇒ 404 `CAPABILITY_ABSENT` 且无 `job_id`；`refuses_without_installer`
⇒ 503 `CAPABILITY_NOT_READY` + `category=upgrade` 且无 `job_id`；**未定期望的类别 ⇒ 硬失败**
（今天打在 `kind` 上）。第三条是有意的：`kind` 的正面样本数 = 0，写一条「不得答 404」的宽松期望
只会是一条永远绿的空期望。配套：`{id}` 之外的路径参数具名失败（否则探针会去打一条客户端永远
不会发的路径）；权限给足（分类说的是**能力**那一层，MUST NOT 先被 403 挡在门口）。

**单一枢纽需要一条判据**：两侧各读一份数据是本轮新引入的坏法。`JOB_REGISTRY` 因此记下执行侧
**逐字嵌入的那一句**（`include_str!("../../../tests/job-surface.json")`），`jobSourceErrors` 多三条：
登记表 MUST 被跟踪、消费者 MUST 被跟踪、消费者 MUST 逐字包含那句锚点。配套：
`jobSurfaceErrors(documents, surfaces)` 的 `surfaces` **去掉默认值**——有默认值时「没给登记表」会
静默变成「用仓库里那份」。

**注入六次，全部逐字节还原**：I1 把 `upgrades/execute` 翻成 `no_handler`（期望 404 得 503，红）；
I2 把 `knowledge/import` 翻成 `refuses_without_installer`（期望 503 得 404，红）；I3 未定期望的类别
`deferred`（硬失败）；I4 把真有分支的 `/upgrades/plan` 登记成 `no_handler`（期望 404 得 400，
**证明分支能被看见**）；J1 执行侧改指 `job-surface-alt.json`；J2 登记表路径改指未跟踪文件。

见 [W145 报告](reports/2026-10-18-w145-blockedby-behavioural-proof.md)、
`docs/adr/0119-blockedby-proved-by-router.md`、
`openspec/changes/archive/2026-10-18-w145-blockedby-behavioural-proof/`。

**诚实边界**：`kind` 那一半仍无真实样本（探针对它硬失败，不是通过）；探针证明的是「今天的路由器
这样处理」，将来注入安装器后 `upgrades/execute` 若开始铸 id 会先红（那是设计意图：该条目应改成
`kind`）；`no_handler` 的兜底**措辞**仍由 JS 侧锚点单独守（执行侧只钉 `CAPABILITY_ABSENT`）；
`JobAccepted` 仍然零生产者。符号迁移的账：`JOB_SURFACES` 在 W144 的 ADR/报告/归档变更里继续存在
（历史记录不就地改），活规格两处已 1:1 订正，代码里已无该符号。

**门控**：`cargo xtask check --profile full` → GATE_EXIT=0：clippy 无告警；Rust **1147 passed / 0 failed**
（102 条 `test result:` 行）；Node **372 passed / 0 failed**（15 组，其中 `schema.test.mjs` 35/35）；
`validate --all --strict` **43 / 0**（归档后）、`--archived` **142 / 0**。首次 EXIT=1 是链接期
`LNK1104`，同参数重跑即绿（目标文件当时不存在、无残留进程占用、两轮之间零字节改动）⇒ 判为环境瞬态，
未改代码。

**CI**：提交 `b078105` → run **`39114038861`** `completed / success`，`head_sha` 完整 40 位一致；
两平台各 20 条步骤记录（编号跳 16→30；跳过的步**有**记录，空号成因未确立，见 W150 §七），仅 `11`（失败摘要注解）
与 Linux-only 的 `8`/`14` 被跳过，与 W144 逐条相同。回填提交 `2e3d049` → run **`39114817313`**：
ubuntu success / **windows failure**，红在第 10 步，两条 `composition.rs` 用例同时撞
`DeadlineExceeded`（`BRINGUP_OPERATION = 30s` 到期）；该提交 Rust 零变更、同码目标提交 windows 绿、
本机整文件 14 passed / 1.39s ⇒ 判为宿主瞬态，**未改代码、未放宽判据、未抬常量**；登记提交
`c1ac7da` 两平台 `success`，同一对用例未复现。细节在报告 §七 末段与 §八 第 5 条。

### W146（2026-10-18）：作业状态的第三端 —— 谁写这行、谁推进它

承接 W145 §八第 1 条。W144／W145 两轮收的都是 **202 那一侧**；`kind: upgrade` 的另一半
（「这个 id 能被 `GET /jobs/{id}` 轮询」）此前只有两个锚点作保：`UpgradeRecord` 在、
`"kind": "upgrade"` 在被打印。**没有一个判据问过谁写那一行。**

**勘定（三个数字）**：`INSERT INTO upgrade_journal` 在已跟踪 `.rs`+`.sql` 里**恰 1 处**
（`upgrade.rs:134`）；`impl UpgradeHost for` **恰 1 处**，是演习替身 `RehearsalHost`；
`stage_upgrade`／`activate_staged` 的调用点**全部在 `nai-runtime/tests/upgrade.rs`，生产零调用点**。
读面**是接上的**（`apps/engine/src/lib.rs:338` 真的 `with_jobs`）⇒ `/jobs/{id}` 的 404 可达、
**200 不可达**。这与「`JobAccepted` 零生产者」不是两处缺口，是**同一个缺席**：平台安装器。

**本轮不实现安装器**（真值缺口不在仓库内），只把三件事变成可判的：
① `JOB_KINDS[upgrade].writer`（文件 + 锚点 + **逐字写入语句**），语句在跟踪树里 MUST 恰一处且在
声明的文件里（0 ⇒ 永远收不到行；≥2 ⇒ 有旁路）；② `JOB_HOSTS` 名册与 `impl UpgradeHost for`
集**双向相等**，`production` MUST 是布尔（MUST NOT 由名字推断）；③ **成对**：声称 `kind` 的作业面
⇔ 生产安装器，两侧任一单独变动即红——今天两侧都 0，规则的判别力由合成世界的反例证明。

**注入五次全部逐字节还原**：I1 第二处写入点 ⇒ `appears 2 times`；**I2 写入函数改名 ⇒ 首轮
没红**（`pub fn record_upgrade` 是前缀形态，改名后仍是子串）⇒ 改锚点为 `record_upgrade(&mut self`
后复测红，并把这次结论用结构断言留在用例里；I3 名册键错位 ⇒ 双向各一条；I4 `production: true`
⇒ `no job surface claims a kind`；I5 登记表一条改成 `kind` ⇒ `declares no production host`。

**诚实边界**：「执行入口零生产调用点」是**勘定结论不是判据**（源码扫描会被注释/同文件调用搅乱，
造一条会被自己文本搅乱的判据比不造更糟）；`job_view_json` 的 `kind` 仍是硬编码字面量；成对规则
今天空转。判据函数入参改**具名对象**（六项全必需）——按错位参数判出来的绿比没有判据更坏。

见 [W146 报告](reports/2026-10-18-w146-job-state-writer.md)、
`docs/adr/0120-job-state-writer.md`、
`openspec/changes/archive/2026-10-18-w146-job-state-writer/`。

**门控**：`cargo xtask check --profile full` → GATE_EXIT=0（**第 5 次尝试**）：clippy 无告警；
Rust **1147 / 0**（102 条 `test result` 行，与 W145 持平）；Node **374 / 0**（15 组，+2）；
`validate --all --strict` **43 / 0**（归档后）、`--archived` **143 / 0**。前四次全是链接期
`LNK1104` 且**目标每次不同**（`pipeline-*` → `engine-*` → `nai_engine-*`）；串行预构建虽 `EXIT=0`
（`LNK1104` 0 次）却在门控内部被作废 ⇒ 判为环境瞬态，**未改代码、未放宽判据**（已登记，见报告 §八第 5 条）。
**W147 订正**：当时「预构建被 clippy 作废」的归因经三组实测**否证**（clippy 不判脏 rustc 产物）；
真正原因是 `cargo build --all-targets` 与 `cargo test` 的**单元集不对齐**（`--tests` 只类型检查、
不产 test harness），所以那一轮等于没有预构建。预构建处方已改为与门控两个测试步同批的两条
`--no-run` 并写进 [工程指南](engineering.md)，对账判据在 `tests/contracts/gate-coverage.test.mjs`，
勘误细节见 W146 报告 §九。

**CI**：提交 `ecada66` → run **`39119935777`** `completed / success`，`head_sha` 完整 40 位一致；
两平台各 20 条步骤记录（编号 `1–16` 后跳 `30–33`），skipped 仅 `11` 与 Linux-only 的 `8`/`14`，
与 W145 逐条相同。本机那四次的链接期 `LNK1104` **在 CI 上没有复现**（windows 一次过）。





### W147（2026-10-18）：预构建处方必须与门控测试步同批单元

承接 W146 §八第 5 条。那条登记说「预构建再跑门控只在不带 clippy 的回路里有效」，成因是
「clippy 与 rustc 产物指纹不同 ⇒ 预构建在门控内部被作废」。本轮**先实测再动手**，结果否证它。

**三组实测**（`CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1`，数 `Compiling` 行）：M 组
`build --all-targets` → `clippy` → `build` = **8 → 0 → 0**；A 组改一个 `.rs` 后
`build -p nai-xtask --lib` → `clippy` → `build` = **1 → 1 → 0** ⇒ **clippy 不判脏 rustc 产物**。
B 组 `build --all-targets` → `test --workspace --exclude nai-xtask --no-run` →
`build --all-targets` = **1 → 7 → 7**（同批 7 个包，不含 xtask，`LNK1104` 0 次）⇒ 真因是
**单元集不对齐**：`--all-targets` 里的 `--tests` 只类型检查、**不产 test harness**，而
`cargo test` 要链接测试二进制——W146 那四次 `LNK1104` 的目标正在这一批里。

**处置（不修宿主、不改门控）**：处方改为与门控两个测试步同批的两条 `--no-run`，写进
[工程指南](engineering.md) 的 `gate-prebuild` 标记块（活文档）；判据 `prebuildRecipeErrors()` 做
**双向一一对应**（文档每条 == 某条门控测试步 + 恰好一个 `--no-run`，门控每条 MUST 有且只有一条
对应），旗标按**集合**比、顺序不比，门控自己带 `--no-run` 亦具名失败。为拿到不降维的取值，
把既有的 `coveragesOf` 拆出 `testCommandsOf` 并**改建在它上面**（同一份解析，不写第二套）。

**用例 24 → 31**；五条文件级注入逐条真跑并逐字节还原（I1 文档漏 `--no-run` ⇒ 25/27/31；
I2 文档改 `--exclude` 的值 ⇒ 25/31；I3 门控 `--workspace` → `-p` ⇒ 25/28/31 + 既有 1/9/11/15/23；
I4 删标记块 ⇒ 25/26/27/28/30/31；I5 文档多一条命令 ⇒ 25/27/28/31；I6 门控加 `--no-run` ⇒ 29）。
**判别性**：I1/I2/I4/I5 在既有 24 条用例上**零信号**——`coverageErrors` 把命令降维成包集合，
`--no-run`/`--lib` 在那一层根本不存在。

**订正三处错误记载**：W146 报告追加 §九勘误（已发布记录不就地改）；本文件 W146 段就地订正；
`.workbuddy/memory/2026-10-18.md` 那条「预构建被 clippy 作废」就地订正。ADR 0121 同时**撤回**
「让 clippy 与 test 共用产物」这个方向：实测表明它修的是不存在的成因，且会撞上 `xtask-commands`
的逐字凭据与 24 条签名清单。

**诚实边界**：`LNK1104` 的宿主成因**未判**（候选面收窄到「注册杀软里只有 McAfee 在跑」，无因果证据）；
不拆 `CARGO_TARGET_DIR`（治的是链接时被占用，与本轮问题不同）；不验处方是否真跑过。

见 [W147 报告](reports/2026-10-18-w147-prebuild-recipe.md)、
[ADR 0121](adr/0121-prebuild-recipe-unit-set.md)、`openspec/changes/w147-prebuild-recipe/`。

**门控**：`cargo xtask check --profile full` → **第 2 次 `EXIT=0`**。按处方两条 `--no-run` 预构建后
（7 + 1 个 `Compiling`）门控内部 **`Compiling` 0 / `LNK1104` 0** —— 即门控没编译任何东西，验证的正是
预构建那批单元；Rust **1147 / 0**（102 行）、Node **381 / 0**（15 组，+7）；
`validate --all --strict` **44/0**（归档前）／**43/0**（归档后）、`--archived` **144/0**。
首次 `EXIT=1` 红在 registry 的待登记检查：注入备份目录里有一份 `*.test.mjs` 副本
⇒ 与代码无关，删掉即绿（但这条也说明注入备份的目录名 MUST NOT 像测试文件）。

**⚠️ 顺序错误（本轮记一笔）**：归档后 `--archived` 当时是 `143 / 1`（两条闭环任务未勾），我把
「回填后会绿」当前提**先提交推送** ⇒ CI 第 16 步正是 `--archived`，两平台必红。闭环任务勾完 =
`144 / 0`。教训：`--archived` 在 CI 执行面里，它 MUST 在**推送前**绿，不是回填后才绿。

**CI**：提交 `f1c5093`（12 文件 / +825 −8）→ run **`39123291976`** `completed / failure`，
`head_sha` 完整 40 位一致；两平台各 20 条步骤记录（编号 `1–16` 后跳 `30–33`），**红在同一处**：
第 16 步 `openspec validate --archived`（成因即上一条），其余关键步全 success —— 特别是第 10 步
`check --profile full` 在**干净 checkout** 上全绿。回填提交（docs-only）后再观测一次，结果记在
当日记忆。

### W148（2026-10-18）：预构建处方的补集 —— 块外不得有第二份

承接 W147 §八第 2、3 条。W147 的判定面只覆盖**标记块内**，本轮补另一半。

**两条先量成数字**。§八第 3 条：对 `testCommandsOf` 注入两种过滤形状（每次跑完逐字节还原，基线
`41dcd8ba…566b`）——黑名单 `--exclude` ⇒ **25 / 6**，白名单 `--locked` ⇒ **31 / 0 零信号**。
成因是**夹具是一致性样本**：每条 `["test", …]` 夹具都带 `--locked`，白名单在它们身上是恒等变换。
故第 3 条的正确措辞是「判据对『只保留含某旗标』零信号」，落点是**判别性样本**而不是再加判据。
§八第 2 条：全部 971 份已跟踪 `.md` 里，围栏内处方共 7 条 —— 2 条在 `engineering.md` 标记块、
**5 条在两段历史里**（`docs/adr/0121` 2 条、`docs/reports/` 3 条）；活文档域内 50 份 / 2096 行围栏
内容里只有那 2 条 ⇒ 域内为绿，可以立判据。

**判据**（`scripts/contracts/gate-coverage.mjs`）：`isLiveDocument` 是**域的唯一出处**
（`.md` && 根目录或 `docs/` 下 && 不在 `docs/adr/`、`docs/reports/` 两段历史）；`fencedLines`
按长度/字符/信息串三条件判围栏闭合，**不配对即抛**；`prebuildPrescription` 只认带 `--no-run` 的
`cargo` 命令（不带的是门控那一步本身，活文档里到处都有）；`strayPrebuildErrors` 用**多重集**做补集，
配额先由承载块的文档消费 ⇒ 被点名的是副本而不是块本身。补集**接进** `prebuildRecipeErrors` 的末尾，
不新增第二处调用点。

**只判围栏内、不判散文**：围栏里的是可复制执行的，散文里的是用来说明的——`engineering.md` L34–36
那条 `cargo build --workspace --all-targets` 反例正是后者；判散文就得为它开豁免名单，而豁免名单
是判据退化的入口。代价如实登记：散文里写错的处方判据看不见。

**用例 31 → 34**（无新增测试文件 ⇒ 站点与逐字清单不变）。注入六组：W1 白名单过滤 ⇒ **33 / 1**，
红的正是新样本 `#34`（W147 时同一注入是 31/31 全绿）；W2 按 `--lib` 过滤 ⇒ 26 / 8；S1 `runtime.md`
追加围栏副本 ⇒ 红并点名 `docs/runtime.md:343`；**S2 同一条命令写成散文 ⇒ 34 / 0**（与 S1 成对，
区别只在围栏内外）；S3 围栏不配对 ⇒ 红并点名行号；W4 把历史纳入域 ⇒ 30 / 4 ⇒ 排除是承重的。

**诚实边界**：散文域外；未跟踪活文档域外（`.git/index` 是路径集来源，与 W135 的待登记判据**不互相
替代**）；`openspec/`（637 份 md、围栏内处方实测 0）未纳入；围栏解析不追求 CommonMark 完备。
W147 §八第 1 条（`LNK1104` 宿主成因）仍未判，需动宿主配置。

**收口**：门控 `full` **第 1 次 `EXIT=0`**（Compiling 0 / LNK1104 0 / Rust 1147-0 / Node 384-0，
比 W147 的 381 正好 +3）；`validate --all --strict` 44 前 / 43 后、`--archived` **145 / 0**（推送前绿）；
提交 `1d1af86` → run `39128537142` 两平台 **success**，W147 红过的第 16 步
（`openspec validate --archived`）这次全绿。W147 的教训在这里被**执行**了一次。

见 [W148 报告](reports/2026-10-18-w148-prebuild-complement.md)、
[ADR 0122](adr/0122-prebuild-complement-closed-world.md)、
`openspec/changes/archive/2026-10-18-w148-prebuild-complement/`。

### W149（2026-10-18）：归档记录的结构判据 —— 判全部归档、归一化只到大小写、例外进自清理台账

承接 W143 §八第 1 条（悬了 5 轮）。它一直没被接手，因为「修」是改已发布的历史记录、「不修」是
让未来任何「全量 proposal 可解析」判据都得先开例外。本轮把它量成数字，并证实现有门控**零信号**：

**语料**（`openspec/changes/archive/` 实测，共 **145** 个变更目录、每个都有 `proposal.md`）：
143 份有 `## Why` + `## What Changes`；缺 `What Changes` 的 **1** 份（`2026-10-09-engine-assembly`
写的是 `## What`）；两段都缺的 **1** 份（`2026-10-10-w31-golden-set-payload` 全中文标题）；
段存在但正文为空的 **0** 份。标题变体实测：`Why` 只有一种写法，`What Changes` 138 / `What changes` 5
⇒ 归一化只需大小写不敏感，`s` 可选是为了不把 5 份正常文档判红。

**零信号的证明**：`openspec validate --archived` 对上面两份都是 `✓`（**145 / 0**）。它判「能不能解析」，
不判「有没有把话说完」；而 `archive.js` 的 `validateChange()` 是 non-blocking（ADR 0117）⇒ 新归档
缺 Why 只在归档那一刻打一行警告，之后没人再问。本轮补的就是这一段。

**判据**（`scripts/contracts/archived-proposal.mjs`，纯函数可注入）：每份归档 proposal MUST 有
`## Why` 与 `## What Changes` 且**正文非空**；归一化只到大小写与 `Changes` 的 `s`（`## What` 与
`## 为什么` **不**接受，边界两侧都有断言）；域 = 归档目录下**任意**已跟踪文件 → 变更名，因此
「目录在、proposal 不在」一等公民失败。例外进台账（`{change, missing, sinceBaseline, reason}`），
三项纪律：**具名 / 相称 / 自清理**。⚠️ 第一版忘了让例外**抑制**它盖住的报错，真实语料直接红 3 条
——例外不抑制就不是例外，只是把红字旁边加了一行注释。

**3 条用例 + 四组注入**（逐次 sha256 还原，基线 `316d5cfd…92a8`）：W1 关台账查询 ⇒ 2 红；
W2 归一化放宽成 `## What` ⇒ **3 红 / 0 绿**；W3 去掉空段判据 ⇒ **只红 `#2`**；W4 域只认
`proposal.md` ⇒ **只红 `#3`**。后两组各只红一条，是「只有它错时才红」的样本。

**接线**：`engineering_checks` 多一步（纯静态，不需 protoc）+ `TEST_REGISTRATION_SITES` 一条
`tier: portable` 站点。既有七层判据在新增站点后全绿（pending-registration 11/0、tier-payment 22/0、
gate-coverage 34/0、step-config 16/0、step-target 16/0、step-overlap 12/0、workflow-triggers 15/0）。

见 [W149 报告](reports/2026-10-18-w149-archived-proposal.md)、
[ADR 0123](adr/0123-archived-proposal-structure.md)、
`openspec/changes/archive/2026-10-18-w149-archived-proposal/`。

**收口**：门控 `full` **第 3 次 `EXIT=0`**（第 1 次红在站点表的逐字清单 + 新文件未进索引，
第 2 次红在 `LNK1104` 宿主瞬态——两次都不是代码缺陷，处置分别是补登记/`git add` 与单独链接一次）；
Compiling 0 / LNK1104 0 / Rust 1147-0 / Node **387-0（16 组，+3 用例 +1 组）**；
`validate --all --strict` 44 前 / **43** 后、`--archived` **146 / 0**（推送前绿）。
提交 `c838982` → run `39132041750` 两平台 **success**（20 条记录/平台，`1–16` 跳 `30–33`，
第 10、16 步均 success；完成态 3 次查询同结论，约 12 分 18 秒）。

### W150（2026-10-18）：归档增量与主规格的对账 —— 顺序重放、两方向具名、不判先存性

接手 ADR 0123 残余第 1 条。先量那条残余：归档 `tasks.md` **146/146** 齐备、`specs/` **146/146**
齐备、`specs/` 里没有 `spec.md` 的 **0** ⇒ 这一半今天**零信号**，照抄立项只会写出一条必然全绿、
没有真实失效模式的判据。于是转向同一份登记里更硬的一格：**「归档了」与「合入了」之间**。

**语料**（实测）：178 份归档 delta、**539** 条 delta Requirement、主能力 **43**、主规格 **497** 条；
段标记只有 `ADDED Requirements` 164 / `MODIFIED Requirements` 34 / `REMOVED` **0**，非标记标题只有
`Purpose` 53；按标记计数 `ADDED 497 / MODIFIED 42 / REMOVED 0`；两方向零例外（delta 缺 **0**、
主规格无出处 **0**）；逐能力 **43/43 相等**；空 delta / 段外 Requirement / 重名 / 头部异常均 **0**；
主规格与 delta **都不含代码围栏** ⇒ 不需要围栏解析（与 W148 正相反，那里必须解析）。

**零信号的证明**：把 `local-autonomy` 一条 `### Requirement:` 手工改名（等价于「归档了但没合入」），
`validate --all --strict` 仍 **43 / 0**、`validate --archived` 仍 **146 / 0**。探针后
`sha256sum -c` 逐字节还原（`0538cdf9…f438`）。

**判据**（`scripts/contracts/spec-merge.mjs`，纯函数可注入）：按归档目录名（日期前缀）**顺序重放**
`ADDED` / `MODIFIED` / `REMOVED`，逐能力与主规格比对；**两方向各自具名**——`delta − 主规格` 是
「归档了但没合入」、`主规格 − delta` 是「没有归档出处」，`REMOVED` 的另一方向单独措辞（「删了却没删」，
它有出处，只是出处说删掉）；段标记是**闭世界**，放不进段里的 Requirement 具名失败而非静默跳过；
能力整体缺席只报**一条**；读不到 `spec.md` 的能力报一条后**跳过比对**（拿残缺集去比会把「不知道」
写成「没有」）。三处是量完决定**不写**：不写成 `deepEqual(重放, 主规格)`（把两种失败压成一句）、
不判 `MODIFIED`/`REMOVED` 的先存性（实测 2 条合法反例：`w02-w03-admission-hardening`、
`engine-broker-frame-delivery` 改的是各自 delta 之前就存在的 Requirement）、不判 Requirement 正文
（两次合法手改主规格 `971391d` / `a8a9a64` 都只动正文、没动名字）。

**5 条用例 + 五组注入**（逐次 sha256 还原，基线 `c8109b2c…b4cd`）：W1 集合并集 ⇒ **2 红**（`#2` `#3`）；
W2 去掉 `delta ⇒ 主规格` ⇒ **2 红**（`#3` `#4`）；W3 去掉 `主规格 ⇒ delta` ⇒ **2 红**（`#3` `#4`）；
W4 放宽段标记闭世界 ⇒ **只红 `#4`**；W5 `REMOVED` 走通用措辞 ⇒ **只红 `#3`**。
真实语料：`changesChecked 146 / deltasChecked 178 / capabilitiesCompared 43 / requirementsReplayed 497`，
`errors []`；非空洞的关键一项是「重放出的 497」与「主规格数出的 497」相等——两个数字独立算出。

**接线**：`engineering_checks` 多一步（纯静态，不需 protoc）+ `TEST_REGISTRATION_SITES` 增加
`xtask-spec-merge`（`tier: portable`）+ 逐字清单「十八个」→「十九个」。

**闭环**：本机门控 `EXIT=0`，Rust **1147-0**（102 个测试二进制）、Node **392-0（17 组）**，
`Compiling` / `LNK1104` / `error[` 均 **0**；归档后 `--all --strict` **43/0**、`--archived` **147/0**。
提交 `9a831d7` 的 CI run **39137459252** 两平台（`ubuntu-24.04` / `windows-latest`）**success**，
`--archived` 那一步在两边都绿；回填提交 `c473dda` 的 run **39139125558** 也是 **success**
（`head_sha` 回读一致，9 文件 / `+135 −3`）。
一处订正：CI `steps` 里被 `if` 跳过的步**是有记录的**（`conclusion: skipped`），
旧表述「未触发不生成记录」不成立；「不能按数量断言」这条结论不变。

见 [W150 报告](reports/2026-10-18-w150-spec-merge.md)、
[ADR 0124](adr/0124-spec-merge-reconciliation.md)、
`openspec/changes/archive/2026-10-18-w150-spec-merge-reconciliation/`。

### W151（2026-10-18）：文档内部指针的可达性 —— 判「能不能走到」，处置分「订正」与「降级」

先量 ADR 0124 残余第 1 条（归档 `tasks.md` 段结构）：147 份齐备，但 **39 份没有 `## ` 段**
（任务平铺）、段标题 **375 种**（**311 种只出现一次**）、**52 个段内 0 条任务** ⇒ 「结构」在
这份语料里**没有统一形状**，能写的只剩「非空 + 全勾选」，而后者已被 `validate --archived` 覆盖
⇒ 不立项（残余继续留在 ADR 0124，不擅自删——那是 ADR 级动作）。

转向同族有**现成红**的一格：`docs/` 328 份已跟踪 markdown、**831** 条链接、**794** 条相对，
其中 **36 处走不到**（32 断链 + 4 通配），跨 **25** 份文件、全是已发布记录；而仓内**没有任何
判据解析 markdown 链接** ⇒ 现有门控零信号。类型分布：缺 `../` 15、多一层 `docs/` 4、基线文件名
缺 `../` 5、目录深度 2、兄弟文档写成子目录 2、日期笔误 2、ADR 文件名笔误 1、通配 4、
指向**从未存在**的文件 8。

**判据**（`scripts/contracts/doc-links.mjs`，纯函数可注入）：相对链接的落点 MUST 在 `.git/index`
里（域与 W75 同源）；**目录算存在**（6 条早期报告指向归档目录，判它等于要求正确记录改写法）；
**通配直接失败且措辞不同**（`0051-*.md` 是「没说清」，不是「说错了」）；越界 / 非法 `%` MUST
分类失败、MUST NOT 静默跳过；外部 / 协议相对 / 纯锚点在域外。三条空集守卫（文档集空、索引空、
在域内链接为 0）各自具名失败。

**处置分两类**：可复原的 28 处**就地订正 URL**（差分只含 URL 字符串，决策正文一字未动）；
不可复原的 8 处**降级为纯文本 + 该记录末尾追加勘误段**——`0027-trace-id-single-definition.md`
的编号与任何 trace 相关 ADR 都不对应，`git log --follow` 证明 ADR 0027 自创建起就是部署生命周期
⇒ **MUST NOT 猜一个编号**；`0015-decision-log-criticality.md` 则指得回来（ADR 0019 决策 5），
就地订正。6 份 ADR 各带一段同源勘误：读者可能从任意一份进来。

**9 条用例 + 六组注入**（逐次 `sha256sum -c` 还原，基线 `81e17f52…a898`）：I1 关掉目录豁免 ⇒
**2 红**；I2 放行通配 ⇒ **只红 1 条**（真实语料已无通配 ⇒ 判别性样本）；I3 少看一份文档 ⇒ 只红 1 条；
I4 外部链接入域 ⇒ 3 红；I5 去掉零链接守卫 ⇒ 只红 1 条；I6 越界不判 ⇒ 2 红。
接线：`engineering_checks` 加一步（纯静态）+ 站点 `xtask-doc-links`（`portable`）+
逐字清单「十九个」→「二十个」。

**闭环**：本机门控 `EXIT=0`，Rust **1147-0**（102 个测试二进制）、Node **401-0（18 组，+9 用例 +1 组）**，
`LNK1104` / `error[` 均 **0**；归档后 `--all --strict` **43/0**、`--archived` **148/0**。
提交 `b98ddd4`（37 文件 / `+950 −38`）的 CI run **39142112811** 两平台 **success**
（`head_sha` 回读一致；`steps` 各 20 条、被跳过 1 / 3 条、非 success 且非 skipped **0 / 0**），
第 10 步（新增用例的承载步）与第 16 步（`--archived`）两边都绿。
一处如实披露：预构建那步报 `exit code 1104`（`LNK1104` 打不开 `nai_xtask-…exe`），
紧接着门控 `EXIT=0`、102 条 `test result: ok` ⇒ 判宿主瞬态、**不改代码**，根因仍未判。

见 [W151 报告](reports/2026-10-18-w151-doc-links.md)、
[ADR 0125](adr/0125-doc-link-reachability.md)、
`openspec/changes/archive/2026-10-18-w151-doc-link-reachability/`。

### W152（2026-10-19）：指针的域扩到全仓 —— 扩域顺手量出判据自己的缺陷

W151 把域定在 `docs/`，那是当轮的选择（那里有 36 处现成的红）。本轮先量再扩：全仓 **991** 份
已跟踪 `*.md`、**963** 条链接、**925** 条相对 ⇒ `docs/` 仍 **0** 错（W151 修复的第一次外部复核），
`openspec/` 有 **3** 处真断链（全在归档变更文档，都是层级写错、目标文件都在 `docs/adr/`），
根目录 113 条与其余 10 份的 9 条都干净。

**扩域量出的第二件事**：判据把「代码段里的链接形状」当成断链。`docs/` 正好零样本，`openspec/`
有 **4** 条——两份规格（归档 delta 与主规格）各自在反引号里举了两个坏例子，用来说明「这样写是坏的」。
判它等于要求作者不能举例；而这个缺陷只有扩域才看得见，**域就是结论的边界**。

判据新增 `maskCode`（围栏块 + 行内代码遮蔽，只把字符换成空格、行号不变；不写成「跳过含反引号的
行」，因为链接与反引号可同处一行）与 `documentPathsOf`（文档域的唯一定义）；域扩到全仓，
`DOCS_ROOT` 删除。3 处断链按 ADR 0125 的第一类处置**就地订正 URL**，正文一字未动。用例 **9 → 11**。

**四组注入**（逐次 `sha256sum -c` 还原，基线 `ba59fae0…8b84` / `2f4cc5a6…b5e1`）：关掉代码段豁免
红 **2**（真实语料 4 条 + 代码段用例）｜域缩回 `docs/` 红 **1**，且红在「域必须越过 docs/」这条
**域断言**上（错误集恰好空——只断言「零错误」的用例会全绿）｜只遮围栏红 **3**｜只遮行内红 **2**
且**不**红真实语料 ⇒ 围栏豁免今天没有真实样本，如实登记进 ADR 0126 残余。

规格用 `REMOVED` + `ADDED` 表达改名（项目的 spec-merge 判据只认三个标记，没有 `RENAMED`；
`MODIFIED` 要求名字不变。旧标题「under docs/」扩域后就是不实陈述，改正文不改名等于留一句谎）。

门控：`EXIT=0`，Rust **1147-0**（**102** 个测试二进制）、Node **403-0（18 组，+2 用例）**，
`LNK1104` / `error[` **0 / 0**，`Compiling` **0** 次；归档后 `--all --strict` **43/0**、`--archived` **149/0**
（−1 / +1，与预期一致）。提交 `3a0793d`（13 文件 / `+542 −68`）的 CI run **39174814251** 两平台
`success`（`head_sha` 回读一致；`steps` 各 20 条、被跳过 1 / 3、非 success 且非 skipped **0 / 0**），
第 10 步与第 16 步两边都绿——第 16 步这次不只是纪律：本轮真的改了主规格。
一处踩坑：归档后第一次跑门控，`spec-merge` 报了两条自相矛盾的错，根因是归档目录**还没 `git add`**
（判据域来自 `.git/index`）⇒ 归档后 MUST 立刻暂存；另一处是轮询脚本把代理端口写死，端口换了就空转。

见 [W152 报告](reports/2026-10-19-w152-doc-domain.md)、
[ADR 0126](adr/0126-doc-domain-and-code-spans.md)、
`openspec/changes/archive/2026-10-19-w152-doc-domain/`。

### W153（2026-10-19）：指针的域收口 —— 域是「markdown 认为是链接的东西」

ADR 0125 的残余 1/2 与 ADR 0126 的残余 2/3 是同一句话：「锚点与引用式链接在域外，理由是全仓 0 条
样本」。它们的形状比「还没写」更糟——判据对它们完全无感：谁写下 `[x]: url`，那条指针不论指向哪里，
既不绿也不红，直接不存在。

本轮先量（tracked **1460** / 文档 **996**，代码段内外分层）：内联链接外 **962**（相对 **924**）/ 内
**12**；定义行 **0 / 0**；锚点 **0 / 0 / 0**（纯 / 带文件 / HTML）；而**「`[x][y]` 形态」有 6 处**。
第一版探测器只量「label 命中本文件定义」，输出 0/0，看着像「这两类根本没人用」——补量第四行才看见
6 处。**报告大量零时先怀疑自己的入参**，这是「报出大量错误时先怀疑入参」的镜像。

6 处逐个读完：**不是断链，是引注写法与引用式语法撞车**。标签活在同一份文档的资料清单里（写成
`- [S2] …`，不是 `[S2]: url`；V2.3 是 `- **[S1] …**`），V3.2 第 1032 行自己就写 `（[S1]、[S4]–[S16]）`。
按 CommonMark，`[S2][S3]` 在 `S3` 无定义时**退化成字面文本**，渲染出来正是作者写下的四个字 ⇒
**无读者可见的缺陷**。此前「目标从未存在」的取证是错的，错在前提：假定清单必须由定义行构成。

判据的域因此收口成一条原则：**域 = 「markdown 认为是链接的东西」，不是「看起来像链接的东西」**。
定义行**进域**（URL 走与内联链接同一套判定，抽出 `targetErrorOf` 供两处共用）；引用式使用 label
有本文件定义才算指针、无定义**只数不判**（计进 `undefinedReferences`）；**带 `#` 碎片的指针由
「静默跳过」改为「拒绝」**（碎片怎么生成由渲染器定，无从校准；跳过等于把看不了的算进绿里，
带文件名的仍照判文件部分）；shortcut `[label]` 仍在域外。**这一条推翻了我自己提案里的假设**
（「无定义的引用式使用 = 笔误」）：实测 6/6 不是笔误，假设倒了就改规则，MUST NOT 为保住规则去改记录。

**零份文档被改**——这与 W151/W152 的形态不同：那两轮先量出一批红再修，本轮量出来的 6 处**不是红**，
唯一产出是判据本身。用例 **11 → 16**；**8 条注入**（逐次 `sha256` 还原，基线 `e916ef99…`（判据）/ `09749257…`（用例），基线失败
0 条）：I3（无定义用法改回失败）打红的是**真实语料**用例，证明这条真实断言对本规则有牙；I6 多红的
第三条跑完补进预期（成因同一）。**诚实的空白**：定义行与锚点今天仍是 0 条真实样本，这两条规则的
全部证据是合成样本 + 注入。

**门控**：`EXIT=0`，Rust **1147-0**（**102** 二进制，与上轮逐字同）、Node **408-0（18 组，+5 用例）**、
`LNK1104` / `error[` **0 / 0**、`Compiling` **7**（上轮 0，成因未确立 ⇒ 只记现象）。归档后
`--all --strict` **43/0**、`--archived` **150/0**。提交 `af1da15`（11 文件 / `+898 −54`）的 run
**39183786232** 两平台 `success`（`head_sha` 回读一致；`steps` 各 20、被跳过 1 / 3、
非 success 且非 skipped **0 / 0**）。
一处踩坑：**归档有两半**——只 `git add` 新目录，旧目录就成了「索引里有、磁盘上没有」，判据读文件时
直接 `ENOENT`；处置是再 `git add -A -- openspec/changes`。

见 [W153 报告](reports/2026-10-19-w153-reference-and-fragment.md)、
[ADR 0127](adr/0127-domains-of-markdown-pointers.md)、
`openspec/changes/archive/2026-10-19-w153-reference-and-fragment/`。

### W154（2026-10-19）：「不是指针」≠「不需要有人认领」—— 未定义引用式的具名台账

W153 决策 2 把「无定义的引用式使用」判成「退化成字面文本，**不是指针**，只数不判」。前半条正确，
后半条在这条支路上留了两个洞：**只有数没有名单**（要拿「是哪 6 条」，写规则的人得另写探针；手工
grep 第一次只找到 4 处），**没有上限**（用例只钉「非负整数」，一处 `[安装文档][install]` 的笔误让
计数 6 变 7 而全绿）。⇒ ADR 0127 立项的理由是「判据对它们完全无感」，这个洞把同一件事原样留了下来。

本轮先核 W153 那句「6 处的标签都活在同文件资料清单里」。结论**成立**，但量它的过程错了两遍：
第一次靠另写探针才拿到 6 条具名清单；第二次量清单**量成 0**——扫描器要求方括号里只有 `[Sn]`，
而 V3.5 写成 `- [S1 标题](url)`（标签 + 标题的 markdown 链接），一条都不命中，差点记成「该文件没有
清单」。按前导标签重量：V3.2 **2 条 / 引用 5 个**（S1/S4/S16 无条目）、V2.3 **16 / 16**、
V3.5 **15 / 13**（清单多出 S12/S15）。**报告 0 同样是入参信号**，这是本仓第二次。

判据收口成一条：**「不是指针」不等于「不需要有人认领」**。每处未定义引用式使用 MUST 在
`tests/undefined-references.yaml` 里具名认领，否则失败；认领**不是豁免**——两态各付一条**能被机械
否证**的声称、方向相反：`citation` 要同文件资料清单有作证条目，`missing_bibliography` 要求同文件
一条清单都没有且必填 `closure`。双向核对（实际有台账无 ⇒ 红；台账有实际无或条数变 ⇒ 红），
且**形状先核、核不过不登记**——先登记再报错会让一条 `state: typo` 顺手换来一次免责。
计数由清单派生（`undefinedReferenceList` → `undefinedReferences`），**一处定义**。
不作证给近似标签：边界是「标签 + 空格」，`S30` MUST NOT 给 `S3` 作证。

**零份文档被改**：6 处仍是引注。新登记一条残余：**V3.2 的清单本身不全**（2 条 vs 引用 5 个编号），
`S1`/`S4`/`S16` 三处引注无出处，且因为是 shortcut 而在域外 ⇒ 判据够不到。
用例 **16 → 22**；**9 条注入**逐条「只有它错时才红」，逐字节还原（`c72aea90…` / `a948f4f4…`）；
I9 的注入点在**用例侧**（「真实语料确实传了台账」本身也要被验证）。
**诚实的空白**：`missing_bibliography` 今天 **0** 条真实样本 ⇒ 这一支全部证据是合成样本 + 注入。

见 [W154 报告](reports/2026-10-19-w154-undefined-reference-ledger.md)、
[ADR 0128](adr/0128-undefined-reference-claims.md)、
`openspec/changes/archive/2026-10-19-w154-undefined-reference-ledger/`。

## 任务依赖与状态

| ID | 任务 | 依赖 | 状态 | 完成证据 |
|---|---|---|---|---|
| D01 | 工程与 ADR | V3.5 | 已实现；portable 实测通过；Windows 未实测 | [报告](reports/2026-10-07-d01-engineering-foundation.md)、workspace/锁文件、9 项测试 |
| D02 | 契约与生成 | D01 | 已实现；Linux/WSL 契约实测通过；Windows 未实测 | [报告](reports/2026-10-07-d02-versioned-contracts.md)、27 能力、三语言生成/互通 |
| D03 | 存储和密钥 | D02 | 已实现；Linux/WSL 16 项实测通过；Windows 原生凭据 Blocked | [报告](reports/2026-10-07-d03-storage-and-credentials.md)、34 表、WAL 恢复、Windows 交叉检查 |
| D04 | 内核注册与绑定 | D02 | 已实现；Linux/WSL 21 项实测通过；Windows 未实测 | [报告](reports/2026-10-07-d04-kernel-registration-and-binding.md)、闭包/视图/冻结/降级 |
| D05 | 宿主与 IPC | D02/D04 | 已实现；Linux/WSL 23 项实测通过；Windows 原生边界 Blocked | [报告](reports/2026-10-07-d05-plugin-hosts-and-ipc.md)、帧/握手/ACL/生命周期/加载守卫 |
| D06 | 会话/租约/取消 | D03–D05 | portable 机制已实现；14 项新增实测通过；Windows 设备 Blocked | [报告](reports/2026-10-07-d06-session-leases-and-cancellation.md)、epoch/任务取消/命令去重/媒体门控/CAS；实际音轨待 D11 |
| D07 | 调度与预算 | D06 | 已实现；19 项新增 Rust 实测通过；真实 Provider 账单待 D08 | [报告](reports/2026-10-07-d07-scheduling-and-budgets.md)、有界队列/公平/债务/TTL/共享配额/持久派发 claim |
| D08 | API Provider | D02/D03/D07 | 传输/adapter 已实现；11 项新增实测通过；真实付费生成 Blocked（账户无余额） | [报告](reports/2026-10-07-d08-api-provider.md)、HTTP/SSE/二进制流/重试/取消/usage 接线；真实端点错误映射验证 |
| D09 | 知识完整链路 | D03/D08 | 已实现；发布/冻结/远端门控实测通过；真实远端 Blocked | [完整报告](reports/2026-10-08-d09-knowledge.md)、knowledge suite 55 项；已归档 |
| D10 | 智能体/守门 | D06–D09 | 已实现；评估内核实测通过；实际守门插件与真实平台未接入 | [报告](reports/2026-10-08-d10-agent-and-guard.md)、decision/四阶段 guard/skill/memory/show、178 项 Rust；已归档 |
| D11 | 媒体基础与 2D | D05/D06 | 媒体时序内核已实现；32 项媒体测试通过；Windows 设备 Blocked | [报告](reports/2026-10-08-d11-media-basics.md)、样本时轴/时钟/缓冲/录制/ACK、199 项 Rust；已归档 |
| D12 | 写实模型管线 | D11 + 完整合法模型 | 前置完整性检查已实现/实测；推理/导出未开始；真实 G0–G3 Blocked | [报告](reports/2026-10-08-d12-model-admission.md)、6 项新增测试；不等于写实管线完成 |
| D13 | 平台与网关 | D05/D06 + 官方资料/条件 | 准入逻辑已实现/实测；SDK/网关未开始；真实平台认证 Blocked | [报告](reports/2026-10-08-d13-platform-ingress.md)、8 项新增 Rust 测试、平台 epoch/代次三语言互通 |
| D14 | 控制 API 与桌面 | D06/D10/D11 | 本机状态/撤权、审批与候选工作台、演示包预检、原生 Tauri 壳与私有继承控制已实现实测；启动后配置向导/设备/Windows 验收未完成 | [报告](reports/2026-10-19-r1-native-engine-ipc.md)、`native_control` 5 项 + 壳 4 项 + 原生 UI 6 项、真实 engine 端到端；不等于 D14 整体完成 |
| D15 | 验收注册表与基线切换 | D01–D14 + ADR 0015 | registry.yaml + D→映射已实现/实测；决策日志/值守租约下一轮 | [本轮报告](reports/2026-10-08-d15-admission-registry.md)、`cargo xtask check --registry`、44 项验收回填 |
| D16 | （V3.5 遗留：Pro 资源与团队） | D07/D14 | 未开始 | 后续按 V3.11 R3 切片推进 |
| D17 | 升级器（V3.5 遗留 → V3.7 W15） | D03–D05/D14 | 已实现（R05/R09/R10；真实安装器/签名链未接，不标 tested） | [报告](reports/2026-10-10-w15-upgrade-core.md)、[ADR 0026](adr/0026-upgrade-core-boundary.md) |
| D18 | （V3.5 遗留：远程渲染与扩展宿主） | 对应契约/profile | 未开始 | 后续按 V3.11 R2/R3 推进 |
| D19 | （V3.5 遗留：安装与完整认证） | 前述目标能力 | 未开始 | 后续按 V3.11 R1–R3 与 registry 验收推进 |

D 表是 V3.5 追溯；开发按切片发布线（Slice-0/R1/R2/R3/实验，基线版本经 ADR 0042 升为 V3.7、ADR 0047 升为 V3.8、ADR 0048 升为 V3.9、ADR 0049 升为 V3.10、ADR 0065 升为 V3.11）与
`tests/registry.yaml` 验收推进，不再新增 D 编号。旧 T/E/U 仅追溯，不再新增。
任务顺序不缩减 Standard/Pro 功能目标。D12/D13 外部条件未满足时，继续独立任务；
对应真实认证保留 Blocked，不用演练结果替代。

## V3.11 切片工作项进展

| 工作项 | 目标 | 验收 | 状态 |
|---|---|---|---|
| W00 | 工程基线、xtask、契约管线、ADR 模板 | A04 | 已实现/实测（D01–D02 范围） |
| W01 | 契约 v1 冻结与三语言生成 | 生成无 diff | 已实现/实测（D02；provisional 状态待补） |
| W02 | 内核骨架与会话租约 | S03；值守租约 | 值守与控制撤权门控已实测；定时驱动/独立媒体接线待runtime |
| W03 | 存储与决策日志 | R04、R07 | 哈希链及原子有序冲刷/critical优先已实测；R07 桩 Provider 回放已在真实引擎链路实测（见 W10 行）；`PlaybackAck` 条目已进入哈希链（演练替身），真实设备播放 ACK 生产端仍待 |
| W04 | 宿主与 IPC | S11、A06 | 已实现/实测（D05）；wasm/remote 只留契约；W39 补齐 S11 的「模糊」一半（随机输入测试 8 项、实现零改动） |
| W05 | output-keeper | R01、R03、S12 | 看门狗演练进程已实现/实测：强杀源约10ms撤权、停止续租578ms到期、partial卡读250ms期限、keeper重启需更高epoch floor；帧槽位所有权与tmpfs-file传输见W06行；引擎broker授权keeper只读FD单帧消费与待机见W10行；正式窗口/音轨/媒体协调和P0设备独立通道未开始 | [报告](reports/2026-10-09-engine-broker-frame-delivery.md) |
| W06 | 2D render-worker | A01 | 2D软件像素生产核心与帧槽位所有权/tmpfs-file传输已实现/实测；引擎经broker声明spawn pid并继承写FD完成真实单帧见W10行；独立worker/keeper装配、protected handle broker与Windows帧率未完成 | [报告](reports/2026-10-09-w05-w06-frame-slots.md) |
| W07 | Provider 核心与适配器 | A02 前置 | 已实现/实测（D08）；新增 `TextGenerator` 接缝与 rehearsal-only 确定性桩（W10 A1），以及 `SpeechSynthesizer` 接缝与 rehearsal-only 语音桩（W10 A2）；真实付费生成与真实 TTS Blocked |
| W08 | 默认智能体、守门与手工平台 | S01–S04 | 已实现/实测（D10/D13） |
| W09 | 最小桌面控制台 | S02、R01、O02 | loopback 控制与审批 API 子切片已实现/实测；W38 补上桌面审批面板与 UI 层 `tests/ui`（15 项）；真实候选来源、证据详情、完整预检与生产 root 接线未开始；O02 保持 pending |
| W10 | 集成与故障注入 | R01–R03、R07、A01 | 引擎真实装配：控制面+监督+broker/keeper单帧投递、强杀撤权、预热期halt不提交已实测；手工事件链路（归一化/检索→决策→守门→生成→决策日志哈希链，同事件同桩重放一致，守门缺失/陈旧epoch/注入失败不外发）以真实 engine 进程实测，见 [报告](reports/2026-10-09-engine-manual-event-pipeline.md)；链路终点已延到「语音合成→真实RGBA帧→双水位提交→播放完成ACK」（仅完整完成落 `PlaybackAck`，演练软件替身非设备），见 [报告](reports/2026-10-10-engine-text-to-playback-ack.md)；真实 TTS、设备/硬件播放ACK与正式IPC未做 | [报告](reports/2026-10-10-engine-text-to-playback-ack.md) |

W11 及之后（R1 工作项）在对应切片启动时建任务卡；本表不预建未到切片的目录或空占位。

## D01 首轮交付范围

1. 创建 Rust workspace 与前端 workspace；按 ADR 0001 命名。
2. 锁定 Rust、Node、pnpm 及 OpenSpec，生成真实锁文件；契约生成工具组合由 D02 选定并验证。
3. 明确 portable 默认构建与 Windows 原生构建边界；不引入 GPU/SDK 作为普通 CI 前置依赖。
4. 建立 `nai-xtask` 与 `cargo xtask check-deps`，基于真实 metadata 检查依赖方向。
5. 建立与已实现内容匹配的 CI；未实现的任务命令不得用空成功占位。
6. 运行 fmt、编译、依赖检查及已有前端类型检查，记录命令与结果。

## D02 契约准备重点

- 唯一消息源使用 Protobuf；配置/插件/模型清单使用 JSON Schema；HTTP 使用 OpenAPI。
- 覆盖信封、错误、能力目录及子能力、事件、候选、审批、知识、媒体、会话状态。
- epoch/时间与大整数在 TS 侧采用字符串或明确安全转换。
- IPC 长度先验、64KiB 初始控制载荷限制、未知字段与版本兼容须可测试。
- 生成器与运行时版本统一锁定；重新生成无 diff 后才进入消费者实现。

## 认证追踪规则

- T01–T16：业务、故障、媒体、平台、成本与移动链路。
- E01–E10：同内核、扩展、隔离、资源及存储维护。
- U01–U12：安装升级、恢复、回滚与部署迁移。
- 写实 G0–G3：来源/授权、正确性、实时性、操作与稳定性。

T/E/U 与 G0–G3 当前全部尚未执行，D01–D04 工程/契约/存储/内核检查不替代产品认证。后续按实际 profile 建立逐项矩阵，包含版本、环境、输入集、
日志、结果与外部阻塞。NotApplicable 只用于 profile 未启用能力，不能掩盖未完成目标。

2026-10-20逐供应商探针收尾：OpenSpec 43 specs / 166 archives校验通过；详见reports/2026-10-20-r1-provider-probe.md。单项真实API已实测，付费全链与硬件完成ACK未认证，registry状态不升级。

2026-10-20 r1-provider-database已完成归档：43 specs / 167 archives校验通过；完整full EXIT=0（1235 Rust、463 Node），Windows壳18+6、实际安装/卸载与5文件哈希保留通过。用户两家配置和Key密文已实际保存本机工程版数据库，无新增付费调用；产品认证状态不变。

2026-10-20 用户实装修复：清理无卸载登记但残留旧文件的D:/nai Engineering后，已实际重装React修复包；安装目录SHELL_UI_READY通过，6个用户配置/数据库文件哈希不变，Key保留，无API调用。本次为安装环境修复，未变更业务代码或执行全量测试。

2026-10-20 r1-windowless-host实装完成：操作者确认退出后已更新D:/nai Engineering，安装版GUI子系统2与真实界面挂载通过，6个用户配置/数据库文件哈希不变，已重新打开新版；无付费API调用。

2026-10-23 RF04采用交接：用户报告LLM界面连接/响应测试成功；新增候选采用后的原场次编排入口，重读校验、只改未保存草稿，仍须保存与复核发布。2项定向测试、前端检查/构建通过；真实业务生成到新发布的人工验收尚缺，未调用付费API、未激活桌面更新。见[交接报告](reports/2026-10-23-v43-adopted-track-handoff.md)。

2026-10-23 RF04工程闭环补证：真实Windows进程通过采用→保存场次→复核发布→新旧快照预演隔离测试，桌面壳已更新并重新打开。浏览器自动访问受策略拒绝，本轮UI点击与真实付费业务验收未做。见[验收报告](reports/2026-10-23-v43-adoption-republish-proof.md)。

2026-10-23 RF05前置：TTS有界HTTP合成内部接缝、PCM16 WAV独立校验、取消/超时丢弃和字符费用估算已实现，Windows/WSL各6项定向测试与相关clippy通过。没有真实API调用或桌面更新；持久预算任务、音频产物及UI试听尚未实现，RF05主卡/M3和ACC不升级。见[报告](reports/2026-10-23-v43-tts-bounded-transport.md)。

2026-10-23 RF05语音测试任务：已增加固定短句TestTts/读取/取消、原子预算/outbox、模型与权限复检及重启unknown不重发；设置列表提供测试合成与费用确认，结果仅元数据且不试听。WSL存储63项、契约175消息/26夹具与前端检查通过；Windows交付补记见[报告](reports/2026-10-23-v43-tts-test-task.md)。真实TTS/音质与设备、受保护音频产物/试听仍未验收，RF05/M3/ACC不升级。

RF05本轮Windows交付已完成：存储62项、TTS真实进程3项、host4项等定向检查与桌面壳烟测通过，独立新工作台已更新；不含付费Provider认证或试听设备验证。详见[报告](reports/2026-10-23-v43-tts-test-task.md)。

2026-10-23 RF05音频产物：新增2份有界RAM缓存、短期授权/撤销描述符、任务/PCM哈希与StopFence复检；设置页可释放音频，重测前释放上一份。Windows/WSL缓存各4项、真实Windows TTS集成3项、29夹具三语言和前端边界/构建/壳烟测通过。没有真实付费或设备播放；独立媒体通道及试听/停止尚未实现，RF05/M3/ACC不升级。见[报告](reports/2026-10-23-v43-tts-audio-artifact.md)。
# 2026-10-28 私有形象草稿原子选择

现有工作区对象事务对形象草稿实现单一选择、旧记录同步取消选择及审计、素材身份不可改和同一草稿撤权不可直接撤回；页面原型改为一次选择请求。目标测试及相邻草稿回归 3 项通过；这是私有草稿状态，不是许可或公共播出权威，界面入口和完整闭环仍未实现。详见 [报告](reports/2026-10-28-avatar-draft-atomic-selection.md)。

# 2026-10-28 形象备份清单比对

新增数据库摘要与形象包/许可摘要组成的备份清单契约，生成 280 条 protobuf 且无漂移；隔离集合比对拒绝缺失、重复、错配、错误数据库身份和取消。2 项定向测试及 TS 编译通过。该比对尚未实际读取备份文件或接入复制、迁移与恢复，见 [报告](reports/2026-10-28-avatar-backup-manifest.md)。

# 2026-10-28 形象备份引用清单原型

新增有界只读引用清单原型，扫描对象版本及候选绑定/撤权账本，去重并拒绝摘要冲突或缺失源对象；隔离 SQLite 定向测试通过。清单尚未接到数据库一致快照或素材复制、清单签收及恢复 journal，不是生产备份，见 [报告](reports/2026-10-28-avatar-backup-inventory.md)。

# 2026-10-28 隔离形象包备份原语

新增内部形象包隔离复制：句柄相对读取、大小和摘要复检，目标重新准入并重建预览；Windows 形象定向 15 项通过。尚未与数据库快照、完整引用清单或迁移 journal 集成，不能作为生产迁移备份；见 [报告](reports/2026-10-28-avatar-package-backup.md)。

# 2026-10-28 形象迁移备份准备与清理界面验证

从既有模型备份中提取可复用的 SQLite 一致快照函数，保留原取消和完整性检查；备份定向 4 项通过。Windows 用测试解析器绕过不可读 WSL 链接，工作区清理 UI 测试 6 项通过；同名伪造形象表拒绝测试通过。生产迁移、素材备份和恢复 journal 尚未实现，见 [报告](reports/2026-10-28-avatar-migration-preparation.md)。

# 2026-10-28 形象表工作区清理保护

工作区清理识别精确完整的候选形象表：空表不阻塞；存在绑定或撤权记录时明确阻止清理；半套或不同表结构拒绝。Windows 清理定向 9 项通过；素材引用清理和生产迁移仍未实现。界面错误文案已补，UI 测试受 Windows 依赖链接缺失影响未运行通过，见 [报告](reports/2026-10-28-avatar-purge-guard.md)。

# 2026-10-28 形象权利备份与清理验证

隔离 SQLite 备份验证已覆盖撤权账本持久化和备份后新事实保留；实际工作区清理测试确认未接入的形象新表使清理拒绝且工作区保留。5 项相关定向测试通过。生产迁移、清理支持与恢复 journal 尚未实现，见 [报告](reports/2026-10-28-avatar-backup-purge.md)。

# 2026-10-28 形象绑定事务与契约加固

形象绑定隔离原型由函数持有事务，覆盖审计失败回滚与双连接并发竞争；新增绑定身份、变更与状态消息，生成 278 条 protobuf 且无漂移。存储定向 3 项与 TS 契约编译通过。尚未接入生产迁移、工作区清理、鉴权、IPC 或媒体撤权，见 [报告](reports/2026-10-28-avatar-binding-contract.md)。

# 2026-10-28 形象绑定事务内核

已建立隔离 SQLite 形象绑定和撤权事务原型，覆盖 CAS、撤权记录、审计失败回滚及取消；尚未安装生产数据库、接入角色权限、许可权威、媒体撤权或 IPC。相关验收保持未完成，见 [报告](reports/2026-10-28-avatar-authority-transaction.md)。

# 2026-10-28 形象包复检与权威边界

已安装形象包的预览与重复安装复核改为目录句柄相对读取及逐文件大小限制，Windows 14 项形象定向测试通过，包含安装目录被 junction 替换的拒绝。已在规格设计中明确选择、撤权、CAS、审计、P0 与恢复边界；这些后端事务和 IPC 尚未实现，见 [报告](reports/2026-10-28-avatar-installed-recheck.md)。

# 2026-10-28 形象准入与预览缓存接线

内部原生目录选择准入后把实际生成的 PNG 放入有界预览槽并只返回身份元数据；13 项 Windows 形象定向测试通过。候选入口仍未注册，工作区和许可复检、独立二进制传输和实际用户工作流尚未完成，见 [报告](reports/2026-10-28-avatar-preview-admission.md)。

# 2026-10-28 私有形象预览缓存增量

新增内部单槽、有界 PNG 预览缓存；读取须匹配工作区、素材包及许可摘要，替换/清除拒绝后续旧身份读取。该组件尚未与准入、权利撤销或二进制协议接线，不能撤回已经交出的字节，也不授予播放许可；事务性选择、权利复检与公共渲染仍未完成。见 [报告](reports/2026-10-28-avatar-preview-slot.md)。

# 2026-10-28 原生形象目录选择增量

Windows 原生文件夹选择器已接至内部安全准入路径；取消不创建包，控制返回只包含身份摘要等元数据。入口尚未注册或授权给页面，预览通道、工作区权威绑定及公共输出仍未完成。形象模块 11 项定向测试和 OpenSpec 校验通过；真实对话框交互尚未验收。详见 [报告](reports/2026-10-28-avatar-native-picker.md)。

# 2026-10-28 形象目录准入增量

形象内部准入现在持有同一个目录句柄读取清单、配置、许可文件和清单声明素材，再交给已有完整性校验和不可变安装。Windows 形象模块定向 10 项通过，包含越界路径、损坏素材和并发 junction 替换。尚未接入原生目录选择、独立预览传输与可信许可权威，用户界面及公共播出未闭环；见 [报告](reports/2026-10-28-avatar-directory-admission.md)。

# 2026-10-28 形象素材安全读取增量

桌面形象读取原型在 Windows 使用受限根目录句柄、逐级 no-follow 和有界读取；本机静态 junction 与并发替换对抗测试通过，形象模块共 9 项通过。该读取函数尚未接到原生目录选择或独立素材通道，许可仍不是可信复检，不能作为播出准备通过；详见 [报告](reports/2026-10-28-avatar-handle-reader.md)。

# 2026-10-28 实时形象契约基线复核

修正旧协议测试对已退役 `ControlCommand` 的依赖，并确认它仍被拒绝；当前 `nai-contracts` 定向测试 12 项通过，新增形象状态编解码边界检查。使用 E 盘锁定 Node/pnpm 补全 Windows OpenSpec 入口，规格严格校验及 TypeScript 编译通过。详见 [基线报告](reports/2026-10-28-character-contract-baseline.md)。安全目录句柄、独立素材通道、可信许可复检及公共渲染尚未接通，相关任务不得视为闭环。

# 2026-10-28 实时形象契约增量

实时形象的身份、渲染能力、动作请求与执行状态 protobuf 草案已生成 Rust、TS、C++，生成一致性检查通过；这只是元数据契约，不授予输出许可，也没有接入渲染器。素材安全导入、权利复检、动作调度、跨语言实测和 Windows/OBS 验收尚未完成，OpenSpec 任务保持未勾选。定向验证的失败与环境限制见 [报告](reports/2026-10-28-realtime-character-contract.md)。


# 2026-10-28 自定义形象私有管理接线

已接通原生文件夹选择、有界素材准入、独立二进制预览以及工作区形象草稿列表、选择和撤销；私有选择在既有存储事务中保证单选。隔离 Windows 实机验证导入后即时展示、重启恢复、预览、选择及撤销；桌面形象定向 17 项和真实 IPC 单选测试通过，运行版认证冒烟通过。独立运行版桌面壳与引擎已更新，原程序备份于 target-windows。详见 [报告](reports/2026-10-28-avatar-private-management.md)。

目前仅支持约定的二维形象包目录，用户声明不等于可信许可；素材安装与草稿保存不是同一事务，撤销仅限制该草稿，公共输出仍使用内置形象。可信许可与身份、公共渲染、撤权停播、合法素材和 OBS 原生整链验收仍未完成；164 ACC 不变，OpenSpec 保持进行中。

# 2026-10-28 直播首页形象选择状态

直播首页区分当前公共画面实际使用的内置形象与工作区保存的私有形象选择；读取中、失败、未连接分别提示，切换工作区时忽略旧请求结果。前端类型检查与生产构建通过。此显示不授予播放权，也不接入自定义公共渲染；独立运行版桌面壳已更新并通过认证启动冒烟，尚未做原生界面交互验收。详见 [报告](reports/2026-10-28-avatar-home-status.md)。


# 2026-10-28 形象备份快照清单一致性

隔离备份原型现从同一次 SQLite 快照枚举形象引用，避免快照完成后读取已变化的在线数据库。Windows 存储定向 3 项通过，覆盖快照后源库变化、引用文件缺失与取消。尚未接入生产迁移；素材复制与核验、持久清单、迁移日志及恢复仍待完成，不授予播放权。详见 [报告](reports/2026-10-28-avatar-snapshot-inventory.md)。

# 2026-10-28 形象备份素材副本复检

隔离复制原型增加预期许可摘要校验，并在复制后重新读取目标包验证素材及许可身份；错误许可或源素材篡改拒绝。Windows 定向测试 1 项通过；目标隔离、持久清单、备份日志与生产迁移接线仍未完成。见 [报告](reports/2026-10-28-avatar-backup-copy-check.md)。

# 2026-10-28 模型迁移备份形象缺失保护

模型迁移备份当前不包含形象包。源码新增保护：检测到数据库形象历史或权利引用时拒绝新建或复用现有模型迁移备份，避免不完整备份被当作可恢复；无形象引用的已有流程保留。Windows 存储定向 6 项通过。该限制在完整备份闭环前会阻止相关迁移；尚未更新运行版。详见 [报告](reports/2026-10-28-avatar-migration-backup-guard.md)。

# 2026-10-28 迁移备份快照对象闭包

模型迁移备份的对象列表改为从同一次 SQLite 快照读取，包含已删除对象仍保留的历史版本；不再从快照之后的实时数据库取列表。Windows 存储定向 7 项通过。形象素材完整备份尚未接通，现有缺失保护保留；尚未更新运行版。详见 [报告](reports/2026-10-28-migration-snapshot-object-closure.md)。

# 2026-10-28 备份删除生命周期勘误

整链验证发现删除对象时正文会被清理，上一轮“备份包含已删除对象历史正文”的结论不成立。已修正快照对象及形象清单为只枚举未删除对象的版本，权利表记录仍独立检查；Windows 备份相关定向 12 项通过。删除草稿不形成持久撤权，权利账本和完整形象备份仍待接线；运行版未更新。见 [报告](reports/2026-10-28-avatar-backup-deletion-correction.md)。

# 2026-10-28 删除对象后备份恢复验证

真实存储操作定向测试通过：删除对象后执行模型迁移备份及隔离恢复，已删除正文不恢复，备份未因缺失正文误拒绝。仅验证非形象对象的删除生命周期；完整形象素材备份与公共渲染仍未接通，运行版未更新。详见 [报告](reports/2026-10-28-deleted-object-backup-restore.md)。

# 2026-10-28 形象安全读取共享化

形象目录句柄、有界读取和不跟随链接逻辑提取为 `nai-avatar-files` 共享库，桌面导入及预览复用同一实现；引擎备份侧尚未接入。Windows 桌面编译和 31 包依赖边界检查通过；形象测试 14 项通过，3 项 Windows junction 测试在当前环境创建链接被拒绝，未授予通过。备份保护保留、运行版未更新。见 [报告](reports/2026-10-28-avatar-shared-reader.md)。

# 2026-10-28 共享形象包身份校验

共享形象文件库可从受限目录句柄重新读取素材，核对包内容及许可文件摘要；Windows 定向测试覆盖正确身份、错误许可摘要和素材篡改，1 项通过。该函数尚未接入生产备份或公共播出，不能证明许可有效；运行版未更新。见 [报告](reports/2026-10-28-avatar-shared-identity.md)。

# 2026-10-28 形象已安装包读取统一

桌面预览及内部复制改用共享库读取已安装包，统一有界读取和包摘要重算；共享库许可摘要与素材篡改定向测试及 Windows 桌面编译通过。引擎备份、原生桌面整链及 junction 对抗仍未验证，运行版未更新。见 [报告](reports/2026-10-28-avatar-installed-reader.md)。

# 2026-10-28 引擎形象清单素材核验

存储侧备份原型引用共享形象文件库，可对清单中每个包核验实际素材和许可摘要，逐包检查取消及期限。Windows 定向 4 项和 31 包依赖边界通过；尚未接到生产备份、复制或恢复，现有保护不解除。见 [报告](reports/2026-10-28-avatar-engine-inventory-check.md)。

# 2026-10-28 形象包中间目录句柄约束

共享读取器现从持有的数据根句柄逐级不跟随链接打开 avatar-packages 和包摘要目录，避免直接拼接路径打开中间目录。Windows 定向 2 项通过，覆盖普通子目录、非法路径、身份与篡改；Windows junction 并发替换仍未补验。素材备份恢复及公共渲染未完成，运行版未更新。见 [报告](reports/2026-10-28-avatar-package-directory-handles.md)。

# 2026-10-29 形象目录 junction 定向验证

通过隐藏测试进程取得完整 Windows 测试输出：共享读取库 3 项通过，包括 avatar-packages 父目录为 junction 时拒绝；此前桌面目录链接与并发替换测试各 1 项通过。并发测试使用上一轮桌面构建，尚不是新父目录的并发替换验收。生产形象备份与恢复、可信许可、公共渲染仍未接线；运行版未更新。见 [报告](reports/2026-10-29-avatar-junction-validation.md)。

# 2026-10-29 形象包隔离复制回读

共享文件库新增单包隔离复制：拒绝源目标重叠，在已存在的独立目标根内使用目录句柄和新建文件写入，逐文件检查取消，完成后回读核对素材及许可摘要。Windows 定向测试通过，覆盖复制、篡改、目标重用、重叠及中途取消。该函数只支持每个空目标根一个包，失败可能留下残缺目录，尚未接入生产备份或恢复；不完整备份保护保留。见 [报告](reports/2026-10-29-avatar-isolated-copy.md)。

# 2026-10-29 形象清单多包隔离复制

共享文件库按有界清单在单一隔离根复制多个形象包并逐包回读；存储备份原型已连接清单与复制，失败或取消不产生成功结果。Windows 文件库定向 3 项和存储形象备份定向 4 项通过。尚未接入生产备份清单、原生预览文件恢复、持久提交及崩溃恢复；保护保留，运行版未更新。见 [报告](reports/2026-10-29-avatar-multi-package-copy.md)。

# 2026-10-29 形象备份目录及预览恢复准备

隔离复制允许目标位于数据根下的独立备份子目录，但拒绝与素材目录重叠；复制同时保留未授信的预览文件，桌面重新生成并比对。Windows 文件库 3 项、存储备份 4 项及桌面预览定向 1 项通过。生产备份契约、持久清单、并发目录替换和崩溃恢复仍未接通；保护保留，运行版未更新。详见 [报告](reports/2026-10-29-avatar-backup-preview.md)。

# 2026-10-29 形象备份清单契约

模型迁移备份 JSON Schema 增加固定形象包目录及 8 类允许文件，拒绝越界和未声明路径；保留原清单结构。生成器重建与无漂移检查、运行时路径定向 1 项和 OpenSpec 严格校验通过。契约仅允许描述文件，不保证存在或完整；生产复制、校验、恢复尚未接入，迁移保护保留。见 [报告](reports/2026-10-29-avatar-backup-manifest-contract.md)。

# 2026-10-29 形象素材迁移备份接线候选

模型迁移备份源码已接入快照中的形象清单、素材复制与文件清单、快照和当前身份复核，以及隔离恢复；旧备份在当前形象身份变化后拒绝复用。隔离合成素材的存储测试 9 项、共享模型迁移回归 6 项、形象备份 4 项、31 包依赖边界和 OpenSpec 严格校验通过。尚未更新运行版或使用用户资料；Windows 原生进程中断、目录并发替换和真实素材/凭据保全仍待验，不能宣称迁移闭环。见 [报告](reports/2026-10-29-avatar-migration-backup-integration.md)。

# 2026-10-29 形象迁移日志重启及强杀验证

隔离数据下，包含形象的模型迁移在正常重启后保留合成凭据与素材；另在备份完成并记录 rewrapping 阶段后实际强杀子进程，重启可继续，若先篡改备份则拒绝提交并保留源素材。共享模型迁移定向 9 项通过。强杀发生在备份完成后，复制中途、目录并发替换、真实凭据和真实素材仍未验证；运行版未更新。详见 [报告](reports/2026-10-29-avatar-migration-kill-recovery.md)。

# 2026-10-29 形象备份目录竞争与缺损验证

Windows 共享文件库定向 6 项通过，包含素材父目录 junction 并发替换时读取不越界、目标父目录 junction 并发替换时新建子目录不落到外部；测试确认替换实际发生。模型迁移备份定向 9 项通过，补验预览被改、素材缺失和素材篡改均拒绝。目标测试仅覆盖句柄相对子目录创建，非完整备份写入／进程崩溃矩阵；真实用户素材、凭据及运行版仍未验证或更新。详见 [报告](reports/2026-10-29-avatar-backup-race-faults.md)。

# 2026-10-29 形象复制中途强杀恢复

Windows 隔离子进程在已写入部分形象包文件后被强制终止，文件级测试确认残缺目标无法通过校验且源包仍可校验；实际共享模型迁移流程在同一中断点强杀后重新打开并恢复完成。共享模型迁移定向 10 项及 OpenSpec 严格校验通过。中断点由仅测试编译注入控制；真实断电、残缺目录清理及用户凭据／素材仍未验。运行版未更新。见 [报告](reports/2026-10-29-avatar-copy-kill-recovery.md)。

# 2026-10-29 形象备份 Windows 原生 IPC 验证

使用真实 Windows 基础引擎子进程和认证 IPC，在隔离工作区建立合成形象包，执行共享模型迁移备份、检查实际素材与预览副本，强制结束引擎后重启并完成迁移；定向 1 项和 OpenSpec 严格校验通过。该测试不含真实模型凭据，不代表合法素材或公开播出验收；未更新运行版。见 [报告](reports/2026-10-29-avatar-backup-native-ipc.md)。

# 2026-10-29 形象迁移原生凭据验证

Windows 真实引擎与凭据库使用随机隔离数据根及合成 LLM Key，在存在合成形象包时执行备份、凭据重封装、引擎重启与迁移；迁移后对本机回环测试服务完成模型响应，并验证服务收到预期合成凭据。独立测试条目按随机根范围清理，定向 1 项及 OpenSpec 严格校验通过。未访问现有 Key、真实供应商或业务素材，运行版未更新；真实合法素材、TTS 凭据及公共输出等仍待验。详见 [报告](reports/2026-10-29-avatar-migration-native-credential.md)。

# 2026-10-29 形象迁移原生多模型凭据验证

隔离工作区含合成形象包、LLM 与 TTS 模型时，真实 Windows 引擎完成两类凭据重封装、重启及迁移，并分别向本机回环服务发起文本与语音测试；服务核对各自合成凭据且均完成。原生定向 1 项和 OpenSpec 严格校验通过，测试仅清理随机根相关的合成凭据。未使用用户 Key、真实供应商或更新运行版；合法素材及公共渲染仍待验。见 [报告](reports/2026-10-29-avatar-native-multimodel.md)。

# 2026-10-29 中断备份保留及独立运行版更新

迁移恢复将日志指向且缺少完成清单的未完成备份保留移动到独立目录，再重试；完整清单、目标冲突及超过上限均拒绝，绝不自动删除。存储备份 10 项、共享迁移 10 项及真实中途强杀恢复通过；Windows 引擎和桌面壳已构建并更新独立运行版，原文件备份于 target-windows/avatar-delivery-backup-20261029，认证冒烟通过。真实照片 jjf.jpg 已核对为单张真人照片，非现有分层二维包；未修改或上传。目录祖先并发替换及合法素材公共输出未验，OpenSpec 活动，164 ACC 不变。见 [报告](reports/2026-10-29-avatar-delivery-incomplete-backup.md)。

# 2026-10-29 工作区创建表单原生界面修复

隔离桌面冒烟发现空工作区创建表单字段挤压，已改为自适应网格；前端类型检查、构建、桌面构建及 Windows 隔离界面复核通过，独立运行版桌面壳已更新。详情见 [报告](reports/2026-10-29-avatar-delivery-incomplete-backup.md)。

# 2026-10-29 照片源准入首步

为照片源新增 OpenSpec 和共享库有界 JPEG 头部探测：字节、尺寸和像素上限、有限尾随数据及 SHA-256；合成坏头、尺寸和尾随数据定向测试通过。用户提供的 docs/jjf.jpg 经本机只读探测为 1280×1280、86900 字节，末尾带 24 字节尾随数据；未复制或上传。探测不是完整解码、权利核验或可播出形象，尚未接入界面或持久化，运行版未更新。详见 [报告](reports/2026-10-29-avatar-photo-source-probe.md)。
# 2026-10-30：个人直播策略领域增量

`nai-live::personal_policy` 已按个人偏好 JSON Schema 实现有界解析和公屏比例判断，覆盖 0、50、100、越界及主题独讲；偏好不授予平台或媒体权限。仅为领域组件，尚未持久化、接入智能体或工作台；旧预算与审批保持原样。ADR 0191、策略作用域与默认值、迁移恢复和生产接线仍待完成，V52 OpenSpec 任务和验收注册表不提前勾选。验证和基线问题见 `docs/reports/2026-10-30-personal-live-policy-domain.md`。

后续增量：已补充工作区范围、拟定默认值及迁移恢复设计，并实现策略变更的纯领域取消决策；实际任务取消和持久化尚未接线，详见 `docs/reports/2026-10-30-personal-policy-transitions.md`。

默认值及输入完整性增量已实测，复核现有备份原语的 11 项定向测试；版本迁移和恢复 journal 仍未实现，详见 `docs/reports/2026-10-30-personal-policy-defaults.md`。

迁移日志源契约与 TS 类型已生成并定向验证；实际日志、版本升级和恢复仍未实现，详见 `docs/reports/2026-10-30-personal-policy-migration-contract.md`。

迁移日志的纯恢复判定已实现并定向测试，实际持久日志和数据库升级仍未接线，详见 `docs/reports/2026-10-30-personal-policy-migration-recovery.md`。

新增 2→3 迁移 SQL 并以隔离 SQLite 验证事务提交、回滚与历史预算保留；未接生产迁移，详见 `docs/reports/2026-10-30-personal-policy-migration-sql.md`。
## 2026-11-05 Windows 原生推理环境优先

确认 Windows PyTorch 2.7.1/cu128 与 RTX 5090 可用，在 E 盘隔离安装社区 Triton Windows 后，小矩阵 GPU 编译运算通过。真实 FlashHead 编译包装已启用，首块累计 611 秒生成 24 帧后超过期限失败；先前按未刷新日志误报未出帧，现予更正。稳态性能和画质未获改善证据。Qwen 保留现有 WSL API 部署，继续优先定位 Windows 编译瓶颈，不改变 M0 状态。见 [报告](reports/2026-11-05-v561-windows-compile-environment.md)。

同日补测：诊断支持独立选择模型/VAE 编译范围；全量编译、仅模型编译和不编译的真实短测均未达持续实时，且观察到当前 GPU 功率上限 45 W，需先补负载期间资源采样及同条件复测，不能直接将性能差异归因编译。见 [对照报告](reports/2026-11-05-v561-windows-compile-scope.md)。

同日补充真实生成对时采样：43 个重叠采样显示 GPU 利用率 96–100%、核心 172–180 MHz，模型稳态平均每块 5.636 秒；采样未覆盖最后约 7.9 秒且驱动未提供 power.limit。采样器已对缺失字段标记 partial；需核实供电和性能模式后重测，不能归因单一因素。见 [采样报告](reports/2026-11-05-v561-windows-gpu-load-sampling.md)。

用户确认已接电源和性能模式后，同配置无编译稳态平均每块 1.147 秒；热缓存模型和 VAE 编译平均 0.609 秒／块，首块 56.495 秒。短测有实时潜力，但采样覆盖及功率字段不完整，尚未验证实际播放、质量或长稳。见同一采样报告。

## 2026-11-05 编译版真实音画和嘴形反馈

编译版 6.72 秒本机播放窗口 168 帧接收和显示、无记录迟到丢帧或安全画面；60.48 秒生成 63 块但接收器退出超时，播放未验收。用户反馈嘴巴变大，构图放大与生成形变的责任尚未区分，嘴部模糊亦未解决。后续优先对照定位嘴形，并排查结束超时；见 [报告](reports/2026-11-05-v561-compiled-av-mouth-review.md)。

同日修复有界缓冲排空误超时并复测 60.48 秒：1512 帧接收及独立窗口显示，未记录迟到丢帧或空画面，进程正常退出；不授予 OBS/长稳/画质通过。见 [报告](reports/2026-11-05-v561-av-drain-deadline.md)。

同日定位边缘裁剪矩形被直接拉伸导致的人脸比例失真，隔离诊断改为边缘补齐后等比例缩放，4 项构图测试通过；两种构图的同声同种子动态对照片已生成，用户评价和嘴部清晰度仍待验证。见 [报告](reports/2026-11-05-v561-portrait-aspect-correction.md)。

用户对比例修复后的构图对照及语音特征 100%／80% 对照均反馈差不多；特征缩放为非官方诊断，已撤除实验参数，不改默认。嘴形和清晰度未解决；粗略人脸关键点对照及局限见 [报告](reports/2026-11-05-v561-mouth-audio-feature-study.md)。

同日补充等比例参考图、真实 VAE 静态重建与说话帧的脸宽归一化局部对照：说话帧口周更平滑，提示继续定位生成阶段的细节损失；单帧不等同于动态质量验收。见 [三阶段报告](reports/2026-11-05-v561-mouth-three-stage-comparison.md)。

同日对 14 个生成时刻抽样并与静态参考对照；两档锐化动态样片经用户评价为原画更好，均不采用。嘴形和清晰度继续未完成。见 [锐化对照报告](reports/2026-11-05-v561-mouth-sharpen-comparison.md)。

同日生成 512／640 原图直接构图、同显示尺寸和同语音的动态对照；640 无编译单轮平均 1.244 秒／0.96 秒语音块，用户反馈两侧差不多，不采用为默认，持续实时能力未验证。见 [640 对照报告](reports/2026-11-05-v561-mouth-640-comparison.md)。

同日发现此前 768 参考曾先缩到 512；已从原图直接准备 768 重做同显示尺寸对照，无编译单轮平均 1.329 秒／0.96 秒语音块，用户动态评价与实时性仍待验证。额外人脸修复候选的许可和时序成本须分别核实，不自动加入运行架构。见 [768 对照报告](reports/2026-11-05-v561-mouth-768-native-reference.md)。

2026-11-06 用户确认原图直采 768 对照片段嘴部效果“明显改善且可接受”；下一步保留此画质条件验证 Windows 编译性能与真实持续音画，尚不代表 OBS 或 M0 通过。见同一 768 对照报告。

同日 768 四步编译短音画显示 168 帧，但稳态约 1.28 秒／0.96 秒语音块，不能持续实时。上游两步样片虽较快，用户反馈明显变差，已拒绝且恢复四步。Qwen 本机健康检查正常。见 [四步与两步报告](reports/2026-11-06-v561-768-four-vs-two-steps.md)。

同日 768 四步 cuDNN 离线后 6 块均值约 1.38 秒，未见优于默认的证据；Windows 当前 PyTorch 报告 Flash 注意力构建不可用，不改变默认后端。记录见同一报告。

同日 E 盘隔离探测社区 SageAttention：哈希与发布元数据一致，RTX 5090 小算子可运行但与 SDPA 有量化差异；768 四步短测编译和非编译分别平均约 1.44／1.48 秒，未发现实时收益，不采用为默认。导入标记不等于每次调用均已验证。见 [报告](reports/2026-11-06-v561-sageattention-windows-probe.md)。

同日隔离探测 FlashAttention 2 社区 wheel：sm_89 PTX 经驱动 JIT 后可运行；768 四步后 6 块平均 1.160 秒／0.96 秒音频，用户认为短样片可接受，但仍不足持续实时，ABI、来源和正式装配未确认，不改默认。见 [报告](reports/2026-11-06-v561-flashattention-windows-probe.md)。

同日隔离比较低开销编译模式及位置编码预加载：张量搬运逐值一致，原 CPU 张量 CUDA 图跳过提示在预加载轮未出现，但图捕获未证实；两块耗时仍为 1.311／1.172 秒，未建立实时收益，实验选项默认关闭。见 [报告](reports/2026-11-06-v561-compile-mode-rope.md)。

同日对用户认可的 768 构图执行独立 VAE 内存布局对照：channels-last-3d 单轮比原布局慢，输出有微小数值差异，不接入默认；该结果不外推已编译模型或直播。见 [VAE 对照报告](reports/2026-11-06-v561-vae-memory-layout.md)。

同日评估去掉上游逐阶段计时同步：固定全局及图像种子后 72 帧与原路径逐像素一致，但两块稳定速度未有可靠收益；已撤除重复实验实现，仅保留可选诊断随机种子，正式默认不变。见 [同步探测报告](reports/2026-11-06-v561-profile-sync-probe.md)。

同日隔离测试 49 帧长块（9 衔接、40 输出）：无编译后 3 块平均约 1.998 秒／1.6 秒音频；用户反馈右侧短片可以，编译版和真实播放待验证，保持上游默认。见 [块长度报告](reports/2026-11-06-v561-temporal-block-length.md)。

同日补做 49 帧编译热缓存 6.4 秒本机音画：160 帧全部显示且无记录空画面；后 3 块平均约 1.669 秒／1.6 秒音频，仍可能积压。冷编译超 600 秒失败；预缓冲短片不代表持续实时或 OBS/Qwen 联合验收。见同一块长度报告。

同日 49 帧编译版 59.2 秒连续复测失败：1480 帧接收、1366 显示、84 帧迟到丢弃，最长空画面 826 ms；稳定生成平均 1.639 秒／1.6 秒音频，遥测结束偏早且功率限制缺失。不得将此前短片结果升级为长稳通过。见同一块长度报告。

同日隔离探测与 Python 3.10/PyTorch 2.7.1/CUDA 12.8 文件名匹配的 SageAttention 2.2：小算子输出有限但存在量化差，49 帧无编译后 3 块平均 1.724 秒／1.6 秒语音；用户画质、编译和音画长稳待核实，不改默认。见 [Sage 2.2 报告](reports/2026-11-06-v561-sage220-block49.md)。

同日 49 帧 SageAttention 2.2 编译短测后 3 块平均约 1.723 秒／1.6 秒音频，仍未建立实时余量；没有进行窗口/Qwen 并发，未修改默认。见同一 Sage 2.2 报告。

同日用户确认 Sage 2.2 对照片段的口型及嘴部清晰度可接受，并指出衣物模糊。原始帧复核发现默认和 Sage 两条路径的衣物均逐块变软；原因尚未确认，衣物细节漂移已列为未完成任务。见同一 Sage 2.2 报告。

同日真实 VAE 静态四次往返出现衣物边缘逐渐变软；隔离潜变量尾部衔接虽保留更多边缘代理，但用户反馈两侧差不多，已撤除改变模型语义的实验实现，保持上游路径。实时性和衣物画质仍未闭环。见 [衣物时序漂移报告](reports/2026-11-06-v561-garment-temporal-drift.md)。

同日完成帧调度合并计数及定向测试，并对 Sage 2.2／cuDNN 搜索进行真实本机音画复测：一轮 1459／1480 帧显示，下一轮生成平均 1.731 秒／1.6 秒语音、未能完成播放。候选不满足稳定实时，新版失败计数仍待真实复测；衣物细节与 OBS 并发验收未完成。见 [帧统计与 cuDNN 诊断](reports/2026-11-06-v561-frame-accounting-and-cudnn.md)。

同日新版计数真实重放：1480 帧接收、1375 帧显示、72 帧入口迟到、31 帧同次时钟观察合并，余 2 帧待核对；最长空画面 690 毫秒，稳定块平均 1.640 秒／1.6 秒，不满足持续实时。具体数据及 GPU 频率相关性见同一报告；M0、衣物画质及 OBS 并发仍未闭环。

同日 VAE 默认编译与 reduce-overhead 对照：三次计时波动较大，输出数值一致但未证明稳定收益；真实生成潜变量和完整链路尚未验证，正式默认不变。已核对 Torch-TensorRT 官方版本并下载主包，但 NVIDIA 运行库下载未完成且哈希不匹配，未安装；兼容及算子覆盖未验证。见 [VAE 编译模式报告](reports/2026-11-06-v561-vae-compiled-mode.md)。

同日用户完成 NVIDIA 运行库下载，官方 SHA-256 核对通过；TensorRT 10.9 与 Torch-TensorRT 2.7 在 E 盘隔离安装并完成小模型真实 GPU 引擎及精度验证。默认精度和静默回退问题均留有记录；FlashHead 实际子图覆盖、画质和实时收益仍未验证。见 [TensorRT 环境报告](reports/2026-11-06-v561-tensorrt-bringup.md)。

同日真实 FlashHead 去噪导出诊断发现 SageAttention 自定义核追踪和 TensorRT `complex128` 类型两个障碍；诊断性不透明封装后导出 5330 节点，但分区仍失败，尚无模型编译覆盖或速度证据。见 [FlashHead TensorRT 覆盖报告](reports/2026-11-06-v561-tensorrt-flashhead-coverage.md)。

同日隔离实数 RoPE 通过单轮 bfloat16 容差对照；TensorRT dry-run 报告 95.04% 算子支持但分成 154 个候选子图，尚无实际引擎、性能或画质证据。见 [实数 RoPE 与 TensorRT 分区报告](reports/2026-11-06-v561-real-rope-trt-dryrun.md)。

同日实际捕获 FlashHead 首层 FFN 输入并构建 TensorRT 引擎：输出最大绝对差 0.5，5 次对照未证明加速；仅为单子模块试验，不接入正式路径。见 [TensorRT FFN 报告](reports/2026-11-06-v561-tensorrt-ffn-probe.md)。

同日补齐同输入预热对照：TensorRT FP32 累加仍慢于 PyTorch compile，二者对 eager 均出现最大 0.5 差异，具体来源未确认；按止损条件停止扩大当前 TensorRT 分区实验，正式配置不变。见 [FFN 编译对照及止损](reports/2026-11-06-v561-tensorrt-ffn-compiled-comparison.md)。

同日综合复审发现官方 512 配置与本机用户认可 768 的工作量差异，以及笔记本默认 95 W／最大报告 175 W 的硬件边界；后续先做时间线和配置配对，再选主要瓶颈，区域动态合成、预生成及外部算力需分别按证据和规格准入。详见 [性能路线复审](reports/2026-11-06-v561-optimization-reassessment.md)，不授予实时通过。

同日时间线前置检查：Nsight Systems 存在，但 CPU 采样环境检查失败，仅 CUDA 启动亦超时，未获得有效配对数据；缓存初始化相对路径错误已记录，后续改用绝对路径并验证 PyTorch profiler 可用性。见 [采集前置报告](reports/2026-11-06-v561-profiler-preflight.md)。

同日修正路径后 PyTorch profiler 成功采集 512 第二块 CUDA 时间线；卷积和矩阵乘为主要核类别，复制累计较小，但未编译且有采样开销，768／编译配对未完成。见 [首次有效时间线](reports/2026-11-06-v561-torch-profiler-first-trace.md)。

同日补齐无编译 768 时间线：GPU 核累计约 1602 ms，对应 512 约 638 ms；卷积与矩阵乘为主要类别，采样墙钟不可作为性能比较。编译版和 Qwen 争用仍待测，0.69 未完成。见 [分辨率配对报告](reports/2026-11-06-v561-profile-resolution-pair.md)。

同日 768 编译＋cuDNN 搜索路径采集成功：主要三类卷积／GEMM 占 kernel 累计约 71%，注意力和复数乘较小；该采样未包括跨进程输出。后续聚焦主要计算核的固定形状后端比较，不能据此称优化已成功。见 [编译路径热点报告](reports/2026-11-06-v561-compiled-profile-hotspots.md)。

同日实际核对 PyTorch 包含 sm_120、cuDNN 9.7.1 官方支持 Blackwell；Windows 的 preferred_blas_library(cublaslt) 明确不支持且仍选 Cublas，未形成优化候选。见 [计算后端支持核查](reports/2026-11-06-v561-backend-support-audit.md)。

同日按用户指示暂停环境比较，建立独立 `avatar-dynamic-plate-feasibility` 规格并严格校验；授权动态视频元数据核查完成，模型尚未选定、样片未生成，现行基线不变。见 [动态底片任务启动](reports/2026-11-06-avatar-dynamic-plate-kickoff.md)。

同日以 FeatherTalk 为唯一深入核查候选，固定官方提交并读取预处理与权重说明；144 面部清晰度、人物训练及检测器权重许可尚待验证，未运行模型。见 [局部驱动候选初筛](reports/2026-11-06-avatar-region-candidate-screen.md)。

同日明确 FeatherTalk 特定关键点编号的训练／推理几何约束，未直接加载许可未核清权重；授权源视频已生成独立 25FPS／16kHz PCM 副本并核验哈希和音轨解码，姿态、音质及关键点替换仍待验。见 [素材与接口准备](reports/2026-11-06-avatar-region-preparation.md)。

同日完成稀疏 FaceMesh 诊断：7 个成功样本单人脸且嘴部标记视觉合理，末尾定位解码失败保留，旧字幕确认；不伪造 FeatherTalk 关键点或授予全片可训练通过。见 [稀疏几何核查](reports/2026-11-06-avatar-region-geometry.md)。

同日连续 100 帧语义区域诊断均单人脸且区域／嘴部点在界内，最大相邻中心移动约区域宽度 2.9%；尚非跟踪、融合或新口型验收。见 [连续几何报告](reports/2026-11-06-avatar-region-continuous-geometry.md)。

同日 100 帧嘴部同源裁剪／144缩放／羽化回贴诊断完成，区域外像素差为零；未运行生成模型，不授予真实口型或融合通过。见 [同源回贴报告](reports/2026-11-06-avatar-region-roundtrip.md)。

同日生成并实际解码核对100个语义目标块及100个回贴遮罩，明确非上游数据集兼容；训练接口还涉及VGG19，未启动人物训练。见 [语义数据试点](reports/2026-11-06-avatar-semantic-pilot.md)。

同日语义加载器及原视频音频窗口索引实现，4项定向测试及100个真实块读取通过；音频特征为测试夹具，真实音频与训练尚未接通。见 [语义加载器报告](reports/2026-11-06-avatar-semantic-loader.md)。

同日 FeatherHuBERT 固定提交权重哈希核对后实际提取全片真实音频特征，100个试点窗口与源帧索引匹配；末尾视频比音频配对多1帧，后续须排除非法交集。人物训练和真实口型尚未开始。见 [真实音频特征报告](reports/2026-11-06-avatar-real-audio-features.md)。

同日实际GPU训练入口20步及独立片段验证跑通，有限L1和反向更新通过；未保存模型、未验证新语音或画质。见 [训练入口检查](reports/2026-11-06-avatar-training-entry.md)。

同日全片语义预处理4646有效帧、15拒绝帧，显式排除后1000步实验训练与930帧验证完成；验证L1约0.440，静音约0.465，泛化质量未通过。实验检查点隔离保存，不接生产，须先查输出与新语音效果。见 [全片实验训练](reports/2026-11-06-avatar-full-preparation-training.md)。

同日可视诊断发现训练／评估模式严重偏差，train模式有嘴部而eval发白；64训练样本BN重估仍未稳定修复。下一步独立验证小批量归一化，不以train模式推理冒充修复。见 [归一化诊断](reports/2026-11-06-avatar-normalization-diagnosis.md)。

同日GroupNorm独立1000步候选完成，正常eval误差降至约0.025，发白明显改善；真实／静音输出近似，平均嘴型与模糊仍在，音频驱动质量未通过。下一步优先条件依赖和唇部监督，禁止盲目追加L1训练。见 [GroupNorm及音频退化](reports/2026-11-06-avatar-groupnorm-audio-collapse.md)。

同日只读分析cyber-xiaoya-live：其画面由Vidu云端生成，主要可借鉴首段／续段TTS、预取、音频owner、指标和口播缓存；不能当本地口型模型方案。建议在nai现有模块上补齐，不复制AGPL代码或授权外素材。见 [源码审视](reports/2026-11-06-cyber-xiaoya-review.md)。

同日真实独立Rust播放器增加首个窗口提交、空画面事件和队列设备时钟提前量；8项调度及1项播放器测试通过，未重放新版本，生产自动讲解／仲裁尚未装配。见 [直播指标首切片](reports/2026-11-06-v561-live-metrics-first-slice.md)。

同日新增每秒缓冲快照与音频提前结束分支统计，播放器构建通过；6.4秒真实重放尝试因GPU采样达87°C在预热阶段中止，尚无有效播放指标，0.70未完成。见 [重放尝试](reports/2026-11-06-v561-live-metrics-replay-attempt.md)。

同日以明确静音／合成帧夹具完成5项Windows原生传输与故障测试，168帧全显示且缓冲按设备时钟耗尽；失败项实际输出不完整指标。不是模型实时或音画质量验收，真实模型及生产装配仍待完成。见 [指标原生验证](reports/2026-11-06-v561-live-metrics-native-tests.md)。

同日运行循环统一撤权收尾与指标，新增旧epoch未播放拒绝测试，6项Windows原生夹具测试通过；启动前失败和强杀不在尾部统计范围，未进行GPU重验。见 [退出指标报告](reports/2026-11-06-v561-exit-metrics.md)。

同日冷却后6.4秒真实模型重放160帧全提交、无空画面，首提交及缓冲日志验证，0.70独立指标切片完成；稳定生成约1.689秒／1.6秒语音，持续实时仍失败，生产仲裁／全链首响／OBS未完成。见 [真实指标重放](reports/2026-11-06-v561-live-metrics-real-replay.md)。

同日输出owner内核实现，5项代次／接管／停止／跨作用域及跨线程定向测试通过；仍未接生产执行门和取消链，0.71未完成。见 [所有者内核](reports/2026-11-06-v561-output-owner-core.md)。

同日owner非阻塞谓词接入独立诊断音频回调，6项仲裁及1项Windows真实静音设备接管测试通过；尚非生产问答／真人麦克风／跨进程租约闭环。见 [音频回调接线](reports/2026-11-06-v561-owner-audio-callback.md)。

同日独立诊断音频和帧提交共用单次签发owner，失权画面切安全帧并收尾；7项owner测试及6项Windows静音回归通过。真实画面接管通道和生产LLM／TTS取消仍未接线。见 [音画所有权边界](reports/2026-11-06-v561-owner-frame-boundary.md)。


同日所有权谓词可一次性绑定模型Operation，子任务继承且不可重绑；2项集成测试覆盖LLM/TTS六种等待撤权及缓存拒绝，相邻19项传输与3项foundation通过。受限沙箱回环失败后在允许本机HTTP环境重验通过；无真实模型调用。0.72完成，生产单房间活动任务装配与0.71仍未完成。见 [模型取消边界](reports/2026-11-06-v561-owner-model-cancellation.md)。

同日新增app层单房间活动任务槽，统一优先级替换、取消、实例绑定完成回执和显式恢复；独立弱引用停止句柄不等待任务槽。新装配5项、kernel7项、模型取消2项通过，app lib clippy通过。0.73模块完成；生产入口、桌面/媒体/真人长期音轨仍未接线，0.71与ACC不提升。见 [单房间任务装配](reports/2026-11-06-v561-single-room-tasks.md)。

同日0.74独立Protobuf任务控制入口完成：有界单飞、接管/停止/状态、严格序号及协议故障关闭。7项Windows真实子进程/假服务测试通过，另1次真实本地Qwen返回55680@24kHz样本、4484ms、无重试且未播放。构建/clippy/契约无漂移通过；整体桌面启动、媒体传输与执行授权仍未完成，0.71/1.3a不提升。见 [原生任务控制](reports/2026-11-06-v561-native-task-control.md)。

同日0.75独立音频执行切片完成：原始PCM独立pipe、私有命名管道与双向HMAC、500ms独立租约；设备静音预初始化修复首续租被初始化耗尽。18项原生静音/协议及3项租约、1项时钟转换通过，真实Qwen1次设备观察播放84480@24kHz样本、总23718ms、无重试。未称低延迟/人工听感/音画通过；桌面、固定设备、IPC生产审计与FlashHead接线仍未完成。见 [独立音频执行](reports/2026-11-06-v561-independent-audio-execution.md)。

2026-11-07：0.76签名音频时钟桥接完成，设备代次/观察序号/状态/源样本进入HMAC回执；当前任务复检后可选转发，接管后旧时钟丢弃。19项原生、3项时钟守门及1项真实静音设备→合成帧调度通过；构建/clippy/生成无漂移通过。未接真实FlashHead窗口，不提升0.71/0.30/1.3a或ACC，无模型调用。见 [签名时钟桥接](reports/2026-11-07-v561-signed-audio-clock-bridge.md)。

2026-11-07：0.77隔离窗口同任务音画接线完成，4项新原生及2项相邻回归通过；真实768/四步非编译FlashHead生成160帧、全部窗口提交、迟到/空画面0，同源6.4秒独立音频完成。模型日志总44.235秒，稳态每1.6秒语音生成约2.7秒，持续实时未通过。编译首轮TritonMissing失败保留，已有Triton路径导入已修正但编译待验；最高离散温度86°C。生产帧认证、常驻窗口/故障隔离、桌面和ACC不升级。见 [真实窗口与独立音频](reports/2026-11-07-v561-real-window-independent-audio.md)。

2026-11-07：流式/缓存全面优化方案及增量OpenSpec已建立，覆盖安全增量语句、真实流式PCM、0.6B顺序对照、常驻视觉/共享GPU、分层缓存/失效、同步门及8个纵向包。仅SC-00设计准备完成，SC-01–08均未开始，下一张SC-01为指标/能力基线＋现有TTS缓存及连接复用快赢。保留V5.6.1/ADR0194默认，不改模型配置或ACC，无服务调用。见 [完整方案](v561-streaming-cache-optimization-plan.md)、[任务清单](../openspec/changes/v561-streaming-cache-pipeline/tasks.md)、[本轮报告](reports/2026-11-07-v561-streaming-cache-plan.md)。
# 2026-11-07 WSL Qwen流式探测

2026-11-08最新设备时钟切片：新分句链路streamaudio升2，签名携带同源设备时钟与轮询年龄；根复检身份/状态/样本/200ms新鲜度，有界观察出口驱动Scheduler。真实Windows静音两句跨句选帧、消费者断连及相邻故障通过；真实CosyVoice2次合成/143040样本全部消费、656条观察、最大保守年龄39ms、终态正常。新组合在独立v561-clock-build，未拆开替换现有运行版。FlashHead实际帧/PCM交付/生产pool认证与公共窗口/OBS仍待接，不提升34ACC。见[报告](reports/2026-11-08-v561-stream-device-clock.md)。

2026-11-08最新闭环：按用户选定的单TTS方案交付短语义句、一句有界预取、句边界优先插播与废弃预取后旁白归位；同一个独立设备自动衔接，任务身份拒绝迟到指令。真实CosyVoice2次调用、2句、121920样本全部消费，确认1次生成/播放重叠；首设备样本4624ms。纯调度/HTTP/预取/Windows故障与权限等定向验证通过，独立语音验证入口已更新。修复极短句预填等待死锁；不称无间隙或完整数字人直播通过。下一主线同源FlashHead/公共音画与OBS，当前45秒/20秒音频上限、真实插问排空、LLM增量和缓存仍未完成，34ACC不变。见[报告](reports/2026-11-08-v561-one-ahead-narration.md)。

最新完成C05d2a：HTTP应用完成回执、Rust实例/任务/样本/SHA256复检及4096字节限额/取消接通，契约正式生成、7项HTTP/8项Windows原生/服务CPU与ASGI回归通过，API已更新且8音色保留，Dockerfile补丁持久化。已定位持续busy为WSL后台ppts连续合成，不判死锁、不终止该进程；本轮真实模型到独立播放验收待其暂停，不能把后台合成算nai证据。缓存与同源FlashHead/OBS未完成，C05与34ACC不提升。见[报告](reports/2026-11-07-cosyvoice-http-completion.md)。

最新完成C05d1生成完成证据内核：锁存终态/样本/摘要，排除空音频、异常、清理失败、取消、期限与总样本超限，正常结束后的清理不改写结果。新增7项CPU测试及容器内10项隔离回归、OpenSpec严格校验通过；未替换运行服务、未调用模型。HTTP应用EOS/实例音色身份与缓存仍未装配，不能据此称端到端缓存安全完成；下一步C05d2，随后FlashHead/OBS。见[报告](reports/2026-11-07-cosyvoice-generation-completion.md)。

最新完成C05a/b/c：独立V561语音控制页接通试听/停止、外部Operation/owner、私有控制进程和迟到拒绝；4项Windows原生宿主测试、4项适配回归、1项权限边界通过。实际界面两次完成3.36/3.20秒设备消费，长句生成时停止且无旧结果恢复；GUI已打开。发现并保留音色ID功能修复服务重建漂移，16项服务测试通过，代码改为只读挂载。当前仅语音控制入口，不改旧安装/DB/Key，完整直播启动器仍未就绪；下一步应用EOS/身份缓存再接同源FlashHead/OBS，C05整体和34ACC不提升。见[报告](reports/2026-11-07-v561-voice-desktop-control.md)。

最新完成C04本机语音纵向包：正式生成streamaudio控制/配置/HTTP契约，Rust CosyVoice增量适配、有界PCM环、独立WASAPI执行与设备时钟；13项定向测试、18包依赖、构建/clippy/生成无漂移通过。唯一一次真实语音首PCM4534ms、设备源样本4663ms、HTTP EOF8720ms，171840样本全部消费，确认边收边播；桌面按钮、应用EOS、缓存身份、同源视频/OBS和无间隙未完成。下一卡C05先接试听/停止与统一取消，再联合音画；34ACC不变。见[报告](reports/2026-11-07-cosyvoice-rust-stream-playback.md)。

最新完成C07：CosyVoice块长改为请求局部状态、单飞409、两块有界交付、断开后保持占位至后台排空、线程异常传播和清理；10项隔离＋5项接口测试通过。4次真实模型调用（一次主动断开）首块均1.36秒，恢复请求首PCM2.44秒；最终入口冒烟完整返回。下一卡C04先契约后Rust流式接收/增量播放；GPU抢占取消、联合音画和34ACC不提升。见[报告](reports/2026-11-07-cosyvoice3-request-isolation.md)。

最新交付：CosyVoice C02/C03真实流式服务已完成，五路stream透传与格式头、4项/10子场景定向测试、两次Windows真实合成通过；API独立重启并在Dockerfile.sm120保留新入口，未构建新镜像。首PCM6.63/3.92秒，总10.73/5.49秒，音频8.16/7.16秒。发现实例token_hop_len跨请求增长，下一卡C07先修局部状态与单飞；Rust增量播放、取消和联合音画未完成，34ACC不变。见[报告](reports/2026-11-07-cosyvoice3-real-streaming.md)。

最新CosyVoice部署以[opencode部署复核](reports/2026-11-07-cosyvoice3-opencode-review.md)为准：Windows GET现已200；上传/Tensor补丁只读挂载且Dockerfile.sm120持久化已核实；原有合成日志4.84秒音频/10.32秒整次。仍未开启模型stream，整机开机链和Rust流式未验。旧上传故障不再按现状重复修复，之前候选补丁不得直接部署。

后续用户部署变更：Qwen已移除，TTS目标改为Fun-CosyVoice3-0.5B，地址50000。停止推进Qwen专属流式服务安装；[CosyVoice初查](reports/2026-11-07-cosyvoice3-deployment-probe.md)已确认实际容器API为表单/原始PCM，模型stream参数当前未开启，Windows直连本轮失败。新服务适配和真实流式尚未实施，旧探针保留历史证据。

已完成当前1.7B实际服务源码/依赖/健康检查和一次stream=true短句探针：接口不支持真实流式，13.5573秒首数据后集中收到完整WAV。服务未修改；下一步在独立环境验证真正增量codec解码的服务候选，再改Rust增量PCM消费与播放。见[报告](reports/2026-11-07-qwen-wsl-streaming-probe.md)。属于SC-01能力证据，整卡及SC-03仍未闭环，34ACC不变。







2026-11-18本次失败录制已由1830秒定时器正常封口，30:30.07文件完整解码；其中包含测试中止后的黑段及同标题短链回归，不能作为30分钟连续性通过证据。
## 2026-11-22 备播播放入口独立

工作台先准备数字人和原稿音画，再显式播放已备内容。未准备或原稿不匹配时禁用该播放按钮，现场即时生成通过独立入口启动。前端构建和4项界面测试通过。持续循环播放与独立OBS输出待实现，验收状态不变。见[报告](reports/2026-11-22-v561-prepared-play-entry.md)。
## 2026-11-22 备播循环入口

回执修复已构建为独立 Windows 体验包。CosyVoice 健康且空闲，实测可用提交 10.22 GiB，模型与 OBS 联测待资源满足前提后执行。

补齐同序号停止或失败回执撤销循环，5项界面测试覆盖重复回执、停止后迟到回执及失效。真实设备验收待补。

工作台增加默认关闭的已备循环。新完成回执驱动下一轮，插问归位结束后同样可以续播，停止和失败撤销循环。前端构建和4项相邻界面测试通过，真实连续播放与停止回归待验。见[报告](reports/2026-11-22-v561-prepared-loop.md)。
## 2026-11-23 备播停止回执补验

使用模拟原生IPC验证停止后到达的新成功回执不会触发续播。6项界面测试通过。可用提交7.94GiB，真实模型与OBS联测待资源恢复。见[报告](reports/2026-11-22-v561-prepared-loop.md)。
## 2026-11-23 局部口型真实音频错位对照

四帧留出GPU对照成功执行，固定视觉只替换同验证段一秒错位音频。遮罩内响应极弱，现有检查点继续隔离，下一步验证唇部与开口监督。见[报告](reports/2026-11-23-avatar-shift-control.md)。
## 2026-11-23 局部口型开口监督探针

905帧留出对照中，正确音频预测开口的相关系数0.435，错位音频为-0.023，MAE较均值基线低5.3%。下一步进行同预算渲染器监督对照。见[报告](reports/2026-11-23-avatar-aperture-probe.md)。
## 2026-11-23 局部口型渲染监督对照

同预算100步、905帧错位验证。唇部加权与错位排序候选使正确音频唇部误差恶化约24%，输出对音频变化更不敏感。候选止步于实验，下一项为显式开口控制的渲染验证。见[报告](reports/2026-11-23-avatar-lip-control.md)。
## 2026-11-23 显式开口控制渲染探针

四张授权底片三档局部形变，区域外零像素变化，原幅完全一致。接近闭嘴时几何放大无法生成自然口腔；下一步用连续片段验证音频驱动并统计源口型覆盖缺口。见[报告](reports/2026-11-23-avatar-aperture-render.md)。
## 2026-11-23 连续底片开口驱动

100帧原音频连续对照完成，38帧触发倍率限制或近闭口保持，4秒录像完整解码。下一步评估真实口型素材覆盖与衔接。见[报告](reports/2026-11-23-avatar-aperture-sequence.md)。
## 2026-11-23 真实口型素材检索

训练段同人物素材覆盖100帧留出片段的38个缺口帧，未融合局部最大切换差高于原片。下一步用连续性代价选择素材并验证回贴。见[报告](reports/2026-11-23-avatar-mouth-retrieval.md)。
## 2026-11-23 独立OBS媒体源验证

本地授权音画经独立媒体源录制20.07秒，601帧完整解码且无检出黑段。下一步验证nai实时供帧、预览最小化、断连和撤权停止。见[报告](reports/2026-11-23-v561-independent-obs-source.md)。
## 2026-11-23 OBS实时本机传输夹具

OBS先就绪后接收实时节奏的本机音画，22.13秒录像完整解码。尾部冻结约1.77秒后切黑，现有媒体源超时不足以证明及时撤权，下一步接收端许可与实际生产端。见[报告](reports/2026-11-23-v561-loopback-obs.md)。
## 2026-11-23 隔离OBS接收撤权

真实录像验证持续发送时断续租可切黑静音，迟到续租不能恢复。真实nai生产端仍待接入。见[报告](reports/2026-11-23-v561-obs-media-lease.md)。
## 2026-11-23 独立输出帧续租状态机

共享帧接收器已提供保留完整性凭证的回调，租约以可信任务代次及已校验帧身份续期。13项媒体定向测试通过，OBS消费者尚未装配。

Rust媒体核心完成身份、前进序号、超时与停止门控，2项定向测试通过。实际生产端和OBS接收器装配仍待做。见[报告](reports/2026-11-23-v561-frame-lease-core.md)。

## 2026-12-05 私有弹幕语义审核

本机弹幕桥接通按需 LLM 匹配和 30 秒同答复完播记忆。真实采集器、模型及设备联合验收待完成。参见[实测报告](reports/2026-12-05-v60-danmaku-semantic-review.md)。

## 2026-12-05 直播互动接入

OpenSpec v60-live-interaction 首轮完成直播页独立收件，下一轮为结构化进房和礼物的双端接线。实时审核播报和自动模式仍待实现和原生联测。见[报告](reports/2026-12-05-v60-live-interaction.md)。

## 2026-12-05 直播社交事件收件

完成结构化进房及结算礼物 NAI 侧回环接收。发送端采集会话作用域对接、真实连击和切房仍待验证。见[报告](reports/2026-12-05-v60-live-social-ingress.md)。

本地双端增量已接通 danmaku 作用域转发和 NAI UID 短期互动识别，真实平台联测与直播审核播报待完成。

## 2026-12-06 直播中 FAQ 审核播报

接通评论原生预览、审核确认和现有插问路径，设备完播与原稿归位待实测。见[验证报告](reports/2026-12-06-v60-live-faq-review.md)。

## 2026-12-06 直播纯语音审核

直播页已接通精确 FAQ 纯语音和设备回执。新版语音子进程真实 CosyVoice 和 Windows 回执通过，直播入口全链和语义候选待验。见[验证报告](reports/2026-12-06-v60-live-voice-review.md)。

## 2026-12-06 直播纯语音同义 FAQ

精确未命中时接通按需 LLM 候选选择和取消，真实 LLM、直播页与设备整链待验。见[报告](reports/2026-12-06-v60-live-semantic-review.md)。

## 2026-12-06 LLM 凭据检查

模型设置区分字段错误，新增显式 Windows 凭据保存入口。用户真实配置与模型联测待验。见[报告](reports/2026-12-06-v60-llm-credential-diagnostics.md)。

LLM 设置移除 FAQ 标题，凭据与真实连接分离，旧窗口使用中的原启动文件未更新。

LLM 地址、型号、凭据引用与可选密钥统一保存，真实 Windows 测试凭据和配置重读通过。

## 2026-12-06 模型目录持久化

LLM 和 TTS 配置进入同一 SQLite 数据库，LLM 支持多模型和默认项。控制台其他配置已盘点，按平台、视频设置、视频引用、场次、知识顺序推进。见[报告](reports/2026-12-06-v60-model-catalog-storage.md)。

直播平台草稿已分键入库，LLM API Key 改为密文随模型设置保存并取消手工凭据引用。视频和场次等配置仍按盘点后续推进。

视频模型目录、肖像选择和视频库引用已进入同一 SQLite 数据库，备播场次和已确认 FAQ 待后续迁移。

## 2026-12-06 本机弹幕桥地址配置

直播页支持保存回环监听地址，彩排共用，临时端口真实 HTTP 收件通过。见[验证报告](reports/2026-12-06-v60-danmaku-bridge-address.md)。

## 2026-12-06 直播弹幕收件列表

直播页显示近期评论、进房和礼物及审核状态，保留窗口与审核期限独立。见[验证报告](reports/2026-12-06-v60-danmaku-inbox-list.md)。

- 2026-12-06 V6.0 弹幕接入统一到设置，默认端口兼容 danmaku 本机事件流，自定义 HTTP 保留。真房实测待补，见 docs/reports/2026-12-06-v60-danmaku-local-stream.md。

- 2026-12-06 对齐 danmaku 五平台及采集目标草稿，独立 SQLite 保存。真实平台采集和接收状态保持独立，见 docs/reports/2026-12-06-v60-platform-catalog.md。

- 2026-12-06 修复直播直连评论遗漏近期列表，见 docs/reports/2026-12-06-v60-danmaku-direct-list-fix.md。

- 2026-12-06 真实抖音联调预检发现当前 danmaku 未监听 8796。修复 NAI 默认地址误绑定，真实收件与语音整链待采集器事件端口恢复。见 docs/reports/2026-12-06-v60-danmaku-startup.md。

- 2026-12-06 danmaku 重启后，修复版 Windows 工作台已验证真实抖音评论入表。下一项为实际纯语音 FAQ 审核与设备完播，见 docs/reports/2026-12-06-v60-danmaku-startup.md。

- 2026-12-06 纯语音直播接通智能审核和可选自动播报，真实房间与设备仍待联测。见 docs/reports/2026-12-06-v60-smart-review.md。

## 2026-12-06 直播互动模式规划

先交付空知识库的纯语音闲聊，再接入混合路由与业务事实复核。首轮同步拆分审核、候选和语音调度，验证短期上下文、过期、停播和实际设备完播。规格已建立，实现及真房验收待执行。见 [互动模式任务](../openspec/changes/v60-live-conversation-modes/tasks.md)。

- 2026-12-06 接通无 FAQ 纯语音闲聊首切片，模式切换清退旧权限。人设、队列拆分、混合路由与真房完播待执行。见 docs/reports/2026-12-06-v60-conversation-mode.md。

- 2026-12-06 直播互动接通普通和重点礼物感谢设置及纯语音预览，自动选时和合并待推进。见 docs/reports/2026-12-06-v60-gift-thanks.md。

- 2026-12-06 接通纯语音空闲自动感谢、重点优先及独立关闭，合并和现场设备验收待补。见 docs/reports/2026-12-06-v60-auto-gift-thanks.md。

- 2026-12-06 普通同名礼物接通有界合并、配置窗口及话术，重点仍单条处理。真实礼物和设备待联测，见 docs/reports/2026-12-06-v60-merged-gift-thanks.md。

- 2026-12-06 接通本场进房问候、合并窗口、同 UID 去重和本场送礼优先。现场仍为评论直连，礼物与欢迎真实 HTTP 到设备验收待补。见 docs/reports/2026-12-06-v60-room-welcome.md。

- 2026-12-06 纯语音混合模式接通精确 FAQ 优先、业务与闲聊分流及无资料状态。真房模型与设备联测待完成，见 docs/reports/2026-12-06-v60-mixed-conversation.md。

- 2026-12-06 纯语音拆分评论审核与候选队列，最多四条额外排队，设备播报保持单路。见 docs/reports/2026-12-06-v60-review-queue.md。

- 2026-12-06 评论候选四个等待位完成满载、补位和停止回环验收，真房与设备待验。见 docs/reports/2026-12-06-v60-review-capacity.md。

- 2026-12-06 评论互动设置接通主播表达风格与默认纯语音模式，SQLite 保存回读，变更风格清退旧审核。见 docs/reports/2026-12-06-v60-conversation-preferences.md。

- 2026-12-06 跨场送礼摘要接通默认关闭的持久化开关、按房间 UID 隔离和进房优先。真实两场验收待补，见 docs/reports/2026-12-06-v60-viewer-gift-memory.md。

- 2026-12-06 已确认 FAQ 接通可视化草稿、发布及 SQLite 修订，Harness 使用已发布资料；知识索引与撤销待实施。见 docs/reports/2026-12-06-v60-faq-publishing.md。

- 2026-12-06 获准抖音同场纯语音验收 01 连接与语音服务预检通过，未收到约定测试评论。见 docs/reports/2026-12-06-v60-same-room-voice-acceptance.md。

- 2026-12-31 对照 V6.1 完整设计方案完成 Rust 优先架构审计与重构规划：定位桌面壳承载业务、领域层依赖宿主、Python 渗入 Rust 视频配置三处结构性偏差，提出薄壳 + `nai-composer` 单一装配 + 端口化适配器 + Rust 推理后端的目标架构与 S0–S6 路线（Proposal，待评审）。见 docs/architecture/rust-first-modular-refactor-plan.md。

- 2026-12-31 R1 第一刀：数字人帧池改由 Rust 直接读取，删除 `scripts/avatar_mapping_reader.py` 复制子进程与 `mapping_reader` 配置，新增唯一 `unsafe` 叶子适配器 `adapters/shared-memory`，平台矩阵登记 `worker-frame-mapping`；端到端数字人场次未验证。见 docs/reports/2026-12-31-v61-r1-inprocess-frame-mapping.md。
- 2026-12-31 R1 第二刀：数字人 `worker`/`stream` 两条控制信道的长度前缀帧、HMAC-SHA256 签名与写入泵合并为 `avatar::envelope` 单份组件（含 Python 参考实现生成的逐字节黄金向量），线上格式与 Python worker 零改动；`BackendSpec` 取代 `python` 字段仍未做。见 docs/reports/2026-12-31-v61-r1-signed-envelope.md。
- 2026-12-31 R1 第三刀：`BackendSpec` 取代 `Config.python` 与桌面 `python_executable`/`.py` 字面量，新增 `scripts/avatar-backend.json` 描述符声明隔离 worker 的可执行文件候选、探测与入口；删除 live-session `worker` 字段并简化 `Resident::start`/`PreparedSession::prepare_in`；端到端数字人场次未验证。见 docs/reports/2026-12-31-v61-r1-backend-spec.md。
- 2026-12-31 架构守卫补强：新增第 6 组（`unsafe` 仅限 `adapters/shared-memory/`；其他 crate 不得 `unsafe`/放宽 `unsafe_code`/脱离 workspace lints）与第 7 组（引擎、桌面、领域库生产代码不得出现 `python`/`.py` 解释器记号；测试项、worker 环境变量名、契约包目录名为显式豁免）；新增 `rustMask`/`withoutRustTestItems` 两个纯函数，自测 16/16、验收 98/3 skip。见 docs/reports/2026-12-31-v61-architecture-guard-unsafe-and-interpreter.md。
- 2026-12-31 S1 第一刀：按 ADR 0215 新增 `crates/nai-composer`（`layer=composer`，依赖仅 `nai-contracts`/`nai-studio`/`serde`），迁出 `conversation`/`reply`/`narration` 三块纯策略（会话偏好校验与出口守门、回复标签与结算状态、讲稿游标与分句）并自带 11 条单测；`xtask/src/deps.rs` 新增 composer 层规则与单测（12/12、check-deps 20 包），架构守卫纳入 composer 边界（自测 17/17），`workbench_checks` 与 `docs/engineering.md` 预构建配方同步；桌面 77/0/6 不变，`inbox_runtime.rs` 2,616→2,320 行。见 docs/reports/2026-12-31-v61-s1-composer-first-cut.md。
- 2026-12-31 S1 第二刀：`nai-composer` 新增 `inbox`（`LiveReview`/`AvatarBinding`/`AvatarReply`/`faq_playing` 与队列盖章/过期清理/FIFO 提升策略）、`safety`（`LiveSafetyAction`/`LiveSafetyReceipt`/`SafetyPlan`）、`director_driver`（导演请求签发），`reply` 增 `playback_disposition`/`active_playback_state`；桌面 `inbox_runtime.rs` 2,320→2,193 行、`workbench.rs` 1,288→1,283 行，composer 单测 11→20，桌面 77/0/6 不变；`LiveInbox`/`Live`/38 命令仍在桌面壳。见 docs/reports/2026-12-31-v61-s1-composer-second-cut.md。
- 2026-12-31 S1 第三刀：`nai-composer::inbox` 新增 `ReviewQueue`（私有持有当前/排队槽位与单调序号，提供 `current`/`current_mut`/`set`/`clear`/`take`/`take_if`/`push`/`promote`/`retire_smart_managed`/`queued_len`/`is_occupied`/`is_empty`/`next_id`）与 `fallback_review`（`speak_refusal` 守门 + 拒绝话术兜底候选，`origin=ModelFallback`），`narration` 新增 `NarrationView`/`ProgramView`/`Narration::view`；桌面 `LiveInbox` 去 `review`/`queued_reviews`/`review_sequence` 三字段，`stage_llm_fallback`/`live_inbox_view`/`disable_smart_review`/`apply_gift_policy` 改走 composer，`inbox_runtime.rs` 2,193→2,146 行、`workbench.rs` 1,283→1,285 行（仅导入换行），composer 单测 20→23，桌面 77/0/6 不变；clippy 桌面首轮 `collapsible_if` 已修；门控契约+平台 306/306、验收 99/0/3、守卫自测 17/17、依赖边界 20 包、ACC `3/1/30` 未改；`LiveInbox`/`Live`/38 命令仍在桌面壳，S1 未完成。见 docs/reports/2026-12-31-v61-s1-composer-third-cut.md。
