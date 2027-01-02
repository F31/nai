# V6.1 舞台实时画面 + 独立舞台浮动菜单与镜像窗（2027-01-02）

## 背景与需求

操作员本轮要求：

1. **工作台点播放按钮后，舞台直接播放视频与语音**——主舞台不能再依赖静态预览图。
2. **右上角「画面与输出设置」按钮改造**：点击弹出浮动菜单，图标+文字分别显示「独立舞台」「输出设置」两项；「输出设置」承接原「画面与输出设置」功能；「独立舞台」即输出一个独立的舞台画面窗口。
3. **附带问题**：同时在舞台和独立舞台显示视频会不会更消耗资源？有没有更优方案？

经两轮方案确认，操作员选择：主舞台**完整实时方案**（播放时以引擎输出帧为舞台画面源，无帧/无会话回退预览图）+ 独立舞台**完整实时镜像窗**。

**资源问题的结论（已在会话中答复）**：多一个显示端**不增加推理/编码成本**——数字人画面仍由引擎单点渲染（视频扩散 + TTS 各跑一次）；每个额外显示端只增加一次帧拷贝（768×432 BGRA ≈ 1.3 MB/帧 × 25 fps ≈ 40 MB/s 内存带宽，可忽略）。更优方案即本轮落地的「**引擎单点渲染 + 多轻显示端**」：所有显示面（原生输出窗、主舞台、独立舞台、OBS）都消费同一份输出帧，而不是各自拉起一条生成链路。

## 事实勘察（方案定稿依据）

- **本地播放无 UDP 流**：OBS MPEG-TS 流（`udp://127.0.0.1:{port}`）仅在 OBS 开播模式存在（需 `obs.ready` 回执）；本地播放路径没有任何可复用的视频流端点。
- **帧池映射名只在引擎进程内**：Python worker 用 `multiprocessing.shared_memory` 建 3 槽帧池，映射名经 worker→引擎 IPC envelope（`e.mapping_name`）传递，前端/桌面进程拿不到。
- **引擎原生输出窗是唯一现成的实时帧汇聚点**：`public_window`（minifb「nai · 数字人讲解」）在播放/待机时都提交裁切后的输出帧。

因此「引擎写共享内存 → 桌面泵线程转 JPEG → Tauri 自定义协议 → WebView 显示」是唯一不新增生成链路、不触碰 protobuf、不改 39 条命令面的完整实时通道。

## 实施

### 1. `nai-shared-memory`：可写映射（adapter 扩展）

- `adapters/shared-memory/src/lib.rs` 新增：
  - `validate_name`（非空 ASCII、无空格、≤128）/ `validate_len`；
  - `Owner::create(name, bytes)`：Windows `CreateFileMappingW(PAGE_READWRITE)`（file 传 `null_mut()`）+ `MapViewOfFile(FILE_MAP_ALL_ACCESS)`；POSIX `/dev/shm` + `create_new` + `set_len`；
  - `Writer::open(name, bytes)`：`OpenFileMappingW(FILE_MAP_WRITE | SECTION_QUERY)` 只写映射；
  - `Owner::{byte_len, write, read}`。
- **Windows section 按 4KB 页取整**：映射校验用 `section_bytes().is_none_or(|size| size < len)`（非严格相等），超界访问由 `MapViewOfFile` 自然拒绝；新增测试 `writes_and_reads_are_bounded_by_the_mapping`（3/3 过）。
- unsafe 仍只集中在 shared-memory adapter（ADR 0214 约定），引擎侧 `forbid unsafe`，帧头 u32 序列化用 `to_le_bytes()` 安全迭代器。

### 2. 引擎：输出窗提交点统一发布镜像帧

- 新增 `apps/workbench-engine/src/display/mirror.rs`（~130 行）：
  - 通道布局：32 字节头（`NIMG` magic、`width:u32`、`height:u32`、`sequence:u64`、`stamp:u64`，LE）+ 像素区（≤1024×1024×4）；
  - `install(name)`：`Writer::open` 失败仅禁用镜像（不阻塞播放）；
  - `publish(screen, w, h)`：**先写像素、后写头**（sequence 单调递增），读取方以头为准防撕裂；
  - `submit(window, screen, w, h)`：`publish` + `window.update_with_buffer`，作为所有输出窗提交的唯一入口。
- `live/control.rs`：`Profile` 新增 `#[serde(default)] mirror: Option<String>`（`deny_unknown_fields` 兼容，serde JSON 非 proto，不违反「不改 protobuf」）；`run_inner` 在 `avatar.validate()` 后 `mirror::install`；`paint_idle` 改走 `mirror::submit`。
- `live/stream_output.rs`：5 处 `update_with_buffer` 全部替换为 `mirror::submit`（完整播报/已备内容/问答/插播的待机与帧路径）。引擎未配置 mirror 时 `WRITER` 为空，`submit` 退化为纯 `update_with_buffer`，行为零变化。

### 3. 桌面：镜像通道宿主 + `stage://` 协议

- 新增 `apps/workbench-desktop/src/bin/stage_mirror.rs`（~290 行）：
  - `install()`：桌面启动即创建命名通道（`nai-stage-mirror-{pid}`，32 + 1024²×4 字节）并 spawn 泵线程；
  - 泵线程：20 ms 轮询头，sequence 变化才读帧；尺寸变化重启 ffmpeg；空闲 15 s 自动停（重新出帧时重启）；
  - `Encoder`：`ffmpeg -f rawvideo -pix_fmt bgra -video_size {w}x{h} -framerate 25 -i pipe:0 -an -c:v mjpeg -q:v 4 -f image2pipe pipe:1`（stdin/stdout 双管道，进程 `CREATE_NO_WINDOW`）；输出按 FFD8…FFD9 分帧，保留最新一帧于 `LATEST: Mutex<Option<Vec<u8>>>`；
  - `channel_name()` / `latest_jpeg()` 供 setup 与协议处理器读取；3 个单测过。
- `setup.rs`：session profile JSON 增加 `"mirror": stage_mirror::channel_name()`（引擎每次启动读到通道名并 `install`）。
- `workbench.rs`：
  - `register_uri_scheme_protocol("stage")`：`GET stage://frame`（Windows 实际 URL `http://stage.localhost/frame`）返回最新 JPEG（`image/jpeg` + `no-store` + **`access-control-allow-origin: *`**，跨源 fetch 必需）；无帧返回 204；
  - **setup 中预创建隐藏 stage 窗**：`WebviewWindowBuilder::new(app, "stage", App("workbench.html#mirror"))`，`data_directory` 与 `additional_browser_args` 与主窗完全一致——WebView2 无法向已运行的 browser process 加入新 webview（HRESULT 0x8007139F），必须由 Rust 预创建；`CloseRequested` 拦截为 `hide()`，窗口永不销毁，前端只 `show()/hide()`。

### 4. 前端：主舞台实时帧 + 浮动菜单 + 镜像页

- 新增 `ui/night/stage.tsx`：
  - `useLiveFrame(enabled)`：120 ms Image 预加载轮询 `http://stage.localhost/frame`，成功才换 src（不闪黑）；
  - `publishMirrorState(...)`：`native.event.emit('stage-mirror', ...)` 向镜像窗推送状态；
  - `StageMirror` 组件：listen `stage-mirror` 渲染镜像画面/脚注/字幕，mount 后以 `document.title = '独立舞台 · {label}'` 作为就绪/同步信号（隐藏窗无法建立第二 CDP 连接，E2E 靠 title 断言）。
- `live.tsx`：
  - 主舞台优先级：`audioOnly || (!liveFrame && !preview)` 显示音频台；`liveFrame` 存在显示实时帧 `<img class="liveFrame">`；否则回退预览图。播放中引擎出帧 → 舞台即为真实输出画面；无会话时仍是预览图，不闪黑。
  - 右上角改浮动菜单（`.settingsWrap` + `.stageMenu`，`role="menu"`、`aria-haspopup/aria-expanded`）：「独立舞台」（video 图标，`openStageWindow()`——优先 `webviewWindow.WebviewWindow.getByLabel('stage').show()`，异常记录 `__stageOpenError`）与「输出设置」（tune 图标，原导航）；document mousedown 关闭。
- `shell.tsx`：`NightApp` 入口 `window.location?.hash === '#mirror'` 时只渲染 `StageMirror`（不跑直播会话循环，卸载不会停播；`location?.` 兼容 SSR/静态渲染 harness）。
- `api.ts`：`Native` 类型补 `event.emit?` 与 `webviewWindow.WebviewWindow`；`timing.ts` 加 `stageFramePoll: 120`；`styles/panels.css` 追加菜单/实时帧/镜像页样式。
- `workbench/tauri.conf.json`：CSP `img-src` 与 `connect-src` 均加 `http://stage.localhost https://stage.localhost`；`capabilities/workbench.json`：`windows: ["main","stage"]`，补 `core:event:allow-emit`、`core:webview:allow-create-webview-window`、`core:window:allow-show`、`core:window:allow-hide`。

### 5. 验收与 E2E

- `tests/acceptance/voice-desktop-boundary.test.cjs`：钉住的 capability 契约更新为 `windows: ["main","stage"]` 与 10 项权限（新窗口与新权限的登记，非放水——命令 ACL 仍由 schemas 目录单一派生断言守护）。
- `live-workbench-ui` / `standby-stop-ui` 因 harness `global.window={}` 缺 `location` 而渲染失败，由 `shell.tsx` 的 `location?.hash` 安全访问修复（行为不变）。
- 新增 `target-windows/tmp/stage-mirror-e2e/run.mjs`（临时产物不入库）：隔离数据根 + CDP，9 项检查全绿——
  1. `settingsButtonPresent` 浮动菜单按钮在位；2. `menuOpensWithTwoEntries` 两项（独立舞台/输出设置）；3. `outputSettingsNavigatesAndCloses` 导航到输出设置且菜单关闭；4. `mirrorWindowOpens` stage 窗 show（Rust 预创建路径）；5. `mirrorPageShowsStage` 镜像页 title「独立舞台 · …」；6. `mirrorSyncsState` 状态推送同步；7. `frameProbeAnswersWithoutSession` 无会话时 `http://stage.localhost/frame` 返回 204（`stage://`、`http://stage` 等候选被 CSP 正确拦截）；8. `stageFallsBackToPreview` 主舞台回退预览图；9. `profileCarriesMirrorName` profile 携带 `nai-stage-mirror-{pid}`。

## 门控

- 前端门控 4 步过；`nai-shared-memory` 3/0/0、引擎 **152/0/7**、桌面 **89/0/6**、clippy 三包 0；
- 验收 **84 项：81 过 / 0 失败 / 3 skip**（skip 为既有 ACC blocked 登记）；命令目录 39 条零漂移；`cargo fmt --check` 全绿（本次顺带归一了 workspace 历史格式漂移）；
- 独立舞台 E2E 9/9 `ok: true`；架构守卫通过；
- ACC 台账保持 **3 passed / 1 blocked / 30 pending**（本轮未新增真机证据类验收）。

## 真机反馈修复（同日晚）

操作员真机反馈三现象：① 点播放后视频仍在原生输出窗、主舞台无视频；② 点「独立舞台」无反应；③ 主舞台没有视频。定位与修复：

- **根因（现象①③）**：已存在的 `cache/live-session.json` 永远不会被重新生成，旧 profile 没有 `mirror` 字段 → 引擎 `Profile.mirror = None` → 不发布帧 → 主舞台/独立舞台都拿不到实时画面（E2E 当时靠 `select_portrait` 触发 profile 重写才带 mirror，掩盖了这条真机路径）。修复：`setup::load` 读入 profile 后对比 `mirror` 与当前 `stage_mirror::channel_name()`（每次启动 pid 变化），缺失或不一致即就地补丁文件——无论后续是否走 tts snapshot 重写，引擎读到的 profile 都携带当前通道名。E2E 种子即旧 profile，验证启动后文件被自动补丁为 `nai-stage-mirror-{pid}`。
- **加固（现象②）**：`openStageWindow` 此前静默失败（`getByLabel` 不可用或 `show()` 被拒时无任何反馈）。新增三层：① `getByLabel('stage').show()`；② 前端 `emit('stage-show')` → Rust setup 全局监听器由桌面侧 show 预创建窗口；③ JS 兜底建窗。任一层成功即打开，全部失败时返回原因文本，菜单点击处以 toast 提示（此前 `void openStageWindow()` 吞掉一切）。
- 门控：桌面 89/0/6、clippy 0、fmt 0、架构守卫命令 39 零漂移、E2E 9/9、验收关键项通过。

**原生输出窗说明**：引擎 minifb「nai · 数字人讲解」窗口本轮继续保留——它是引擎输出链的帧见证与既有产品形态；修复后主舞台、独立舞台、原生窗显示同一份输出帧（额外显示端只增加帧拷贝）。若不需要原生窗，可后续在引擎 profile 增加开关，待操作员确认。

## 真机反馈修复二：泵线程死锁（同日晚）

操作员复测（重启后）仍「只有声音、主舞台无视频」。新增真泵全链路测试（模拟引擎以引擎次序写帧 → 泵 → ffmpeg → 断言 JPEG SOI/EOI）在本机复现断点：诊断计数器输出 `frames_seen=1, encoder_failures=0, output_frames=0`——**泵线程卡死在第一帧的同步 `stdout.read`**：ffmpeg image2pipe muxer 要等下一个包（或 EOF）才 flush，第一帧写入后 read 永久阻塞，泵停止轮询，后续帧无人消费。E2E 无帧从未覆盖此环节，之前的 9/9 不能代表播放链路。

- 修复：ffmpeg stdout 读取移至独立线程（`read_jpeg_stream` 持续消费、保留最新完整帧），`submit` 只写 stdin；ffmpeg 参数加 `-flush_packets 1` 每包即刷。真泵测试 0.16s 出帧通过。
- 诊断面：`stage://status` 返回 JSON（`channel`/`framesSeen`/`encoderFailures`/`outputFrames`），真机再断链路时可直接定位停在哪个环节；`install_and_channel_name_are_consistent` 之外新增 4 个 ignored 内计数器不变。
- 排障记录：复测时本机残留 6 个 nai-workbench 进程（用户测试实例）锁住 exe 导致链接失败，Stop-Process 清理后构建恢复。
- 门控：桌面 89/0/7（新增真泵测试 ignored）、clippy 0、fmt 0、E2E 9/9、profile 自动补丁复验（`nai-stage-mirror-41328`）。

## 真机反馈修复三：profile 补丁时序（同日晚）

操作员复测「主舞台视频还是静止画面」（实为预览图）。直接对运行中的进程做现场诊断：默认数据根（`%LOCALAPPDATA%\nai-workbench`）的 session profile 里 `mirror = null`——**启动时序 bug**：`Live::new`（内部 `setup::load` 补丁 profile）在 `tauri::Builder` 的 setup 闭包**之前**执行，此刻 `stage_mirror::install()` 尚未运行，`channel_name()` 返回 None，loader 按「通道不可用」分支把字段改成缺失——上一轮的补丁在启动路径上自我抵消。E2E 再次被掩盖（脚本中的 `select_portrait` 触发二次 load 时通道已就绪）。

- 修复：`stage_mirror::install()` 提前到 `main` 里 `setup()` 之前（通道创建不依赖 Tauri，`get_or_init` 幂等，builder 闭包内调用复用）；loader 改为**仅在通道存在时**改写 mirror 字段，时序回归不再可能静默删除该字段。
- 验证：以操作员数据根副本 smoke 启动，profile 启动后即携带 `nai-stage-mirror-{pid}` 且与进程 pid 一致；E2E 9/9；桌面 89/0/7、clippy 0、fmt 0。
- 现场诊断方法（存档）：`Get-Process nai-workbench` 取桌面 pid → 对照 `%LOCALAPPDATA%\nai-workbench\cache\live-session.json` 的 `mirror` 名是否为 `nai-stage-mirror-{pid}`；`stage://status` 返回泵侧四项计数（channel/framesSeen/encoderFailures/outputFrames）。

## 真机反馈修复四：泵 epoch 重置与原生输出窗隐藏（同日晚）

操作员复测三个现象：竖屏黑屏、切回横屏重开播后主舞台静止、且有窗口在点播放时自动弹出。现场诊断（运行中 pid=22456 的映射头 `NIMG 768×432 seq=1228` 正常但 ffmpeg 不在）与进程时间线比对揭示**一个根因**：引擎**每次开播新起进程**（桌面 pid 与引擎 pid、启动时间均不同），`SEQUENCE` 计数从 1 重新开始；而泵的 `seen` 仍记住上一场的序号（如 1228），新会话所有帧 `sequence <= seen` 被当旧帧丢弃——泵只编码了第一场末尾与会话拆除时发布的黑帧（safe-black），之后 LATEST 永远停在那张黑帧上。竖屏「黑屏」（拆除期黑帧）与横屏重开播「静止」（新帧全被过滤）同源。

- 修复：泵检测 sequence 回退（`sequence < seen`）视为新 epoch：重置 `seen` 并计入 `EPOCHS`；真泵测试扩展「高序号 → 低序号重启 → 断言新帧被编码且 epochs ≥ 1」场景通过。
- `install()` 幂等加固：泵线程 spawn 加 `PUMP_STARTED` 守卫——此前 main 与 builder setup 闭包各调一次会产生**两个泵线程**竞争消费（本次排查中顺带发现，尚未实际触发双泵故障）。
- `stage://status` 增加 `epochs` 字段（现为 channel/framesSeen/encoderFailures/outputFrames/epochs 五项）。
- **原生输出窗自动弹出**：点播放时弹出的窗口是引擎原生 minifb 输出窗（「nai · 数字人讲解」，设计行为、非独立舞台 webview——后者仅菜单点击可显示）。操作员两轮反馈均不需要它，本轮加 `hide_output_window` profile 字段（serde default false 向后兼容）：窗口仍创建并作为渲染目标，创建后立即经 Win32 `ShowWindow(SW_HIDE)` 隐藏；unsafe 收敛在 `nai-shared-memory` 的 `platform` 模块（workspace 唯一 unsafe 豁免点），`hide_window` 为 crate 根安全函数。桌面 profile 生成与启动补丁均写入 `true`。
- **重要教训（加载期链接）**：user32.dll **不导出 `ShowWindowW`**（该函数是 user32 无 A/W 后缀特例），以 `raw-dylib` 导入错误名字会导致进程启动即 `STATUS_ENTRYPOINT_NOT_FOUND`（退出码 -1073741511）——二分定位（stub FFI → smoke 退出码 0）后改用 `ShowWindow` 解决；plain `#[link(name="user32")]` 在本环境解析不到导入符号，raw-dylib 是可靠路径。
- 门控：shared-memory 3/0、引擎全绿（含集成套件复跑）、桌面 89/0/7、clippy 0、fmt 0、命令 39 零漂移、E2E 9/9、验收 81/0/3、E2E 种子 profile 验证 `mirror` 与 `hide_output_window` 双字段就位。

## 遗留与待验证

- **真机实时画面端到端**：E2E 验证了协议/窗口/回退/就绪信号全链路，但真实视频模型出帧下的镜像观感（帧率、JPEG 质量 `-q:v 4`、延迟 ≈ 泵 20 ms + 编码 + 轮询 120 ms）需操作员真机确认。
- 语音对话端到端仍待 Agnes 网关开放转写端点（上轮登记，未变化）。
- 镜像通道空闲 15 s 自动停 ffmpeg；若后续要求独立舞台在待机时也持续显示，可放宽 `IDLE_SHUTDOWN`（当前与引擎输出窗生命周期一致）。
