# ADR 0236: 舞台实时画面经共享内存镜像通道（引擎单点渲染 + 多轻显示端）

- 状态：已接受（2027-01-02）
- 关联：ADR 0214（shared-memory adapter 集中 unsafe）、ADR 0234（WebView2 渲染进程启动约束）、报告 [2027-01-02-v61-stage-mirror-live-view](../reports/2027-01-02-v61-stage-mirror-live-view.md)

## 背景

工作台需要：① 主舞台在播放时显示引擎实时输出帧（此前只有静态预览图）；② 可弹出独立舞台窗口，同步显示同一舞台画面。勘察事实：

- 本地播放路径**没有** UDP/MPEG-TS 流（OBS 流仅 OBS 开播模式存在）；
- Python worker 的帧池映射名只在引擎进程内可见，前端无法直读；
- 引擎 minifb 输出窗（`public_window`/各播报窗）是唯一现成的实时帧汇聚点，在播放与待机时都提交裁切后的输出帧。

## 决策

1. **引擎单点渲染 + 多轻显示端**：数字人画面只由引擎渲染一次；所有显示面（原生输出窗、主舞台、独立舞台、OBS）消费同一份输出帧。额外显示端只增加帧拷贝（≈40 MB/s 内存带宽），不增加推理/编码成本。
2. **帧通道**：桌面进程启动即创建命名共享内存（`nai-stage-mirror-{pid}`，32B 头 + 1024²×4B 像素），通道名经 session profile JSON 新字段 `mirror`（serde default，向后兼容）传给引擎；引擎在**所有输出窗提交点**经 `display::mirror::submit` 发布「先像素后头、sequence 单调」的帧（防撕裂）。
3. **转码与分发**：桌面泵线程 20 ms 轮询头，sequence 变化才读帧，ffmpeg 双管道转 MJPEG（`-q:v 4`），保留最新一帧；Tauri 自定义协议 `stage://frame`（Windows 实际为 `http://stage.localhost`）按需返回最新 JPEG，无帧 204，响应必须带 `access-control-allow-origin: *`（否则 WebView 跨源 fetch 被拦）；CSP `img-src`/`connect-src` 均需加入该源。
4. **独立舞台窗口**：WebView2 无法向已运行的 browser process 加入新 webview（HRESULT 0x8007139F，browser args/user data 不一致），故由 **Rust setup 预创建隐藏 stage 窗**（与主窗完全相同的 `data_directory` + `additional_browser_args`），前端只 `show()/hide()`；`CloseRequested` 拦截为隐藏，窗口永不销毁；镜像页以 `document.title` 变化作为就绪/同步信号（隐藏 webview 无法建立第二 CDP 连接）。
5. **降级**：引擎未配 mirror / `Writer::open` 失败时 `submit` 退化为纯 `update_with_buffer`，行为零变化；主舞台无实时帧时回退预览图；空闲 15 s 泵自动停 ffmpeg。

## 后果

- 主舞台播放即真实输出画面，独立舞台与主舞台同步；不新增生成链路、不改 protobuf、不改 39 条命令面。
- 引擎保持 `forbid unsafe`：unsafe 仍只在 shared-memory adapter；帧头序列化用 `to_le_bytes()` 安全代码。
- capability 新增 `stage` 窗与 4 项展示面权限（`core:event:allow-emit`、`core:webview:allow-create-webview-window`、`core:window:allow-show/hide`）；命令 ACL 仍由 schemas 目录单一派生守护。
- 延迟预算 ≈ 泵 20 ms + ffmpeg 编码 + 前端轮询 120 ms；真机模型出帧下的观感待操作员验证。
