# ADR 0234: WebView2 渲染进程启动修复与沙箱权衡

日期：2027-01-01 · 状态：已实施并推送 · 关联：ADR 0233（WebView2 隔离环境发现）、CUDA 预热 verbatim 路径修复

## 背景

操作员重启工作台后反馈「显示一篇空白」。现场取证（报告 `2027-01-01-v61-webview2-blank-page.md`）：

- 内嵌 bundle 与磁盘产物一致（`workbench-wy1ISpNd.js`），隔离实例（`--no-sandbox` + `WEBVIEW2_USER_DATA_FOLDER`）DOM 完整、零 JS 异常、截图正常 → 非前端回归、非数据根损坏。
- 操作员启动方式（不带 `--no-sandbox`）下 WebView2 子进程只有 `browser / crashpad-handler / gpu-process / utility / utility`，**缺 `renderer`**；CDP 页面目标 `url=""`、`title=""`，`Runtime.evaluate` 超时 → 页面从未导航/挂载。
- WebView2 Runtime 159.0.4402.78（本机进程命令行实证），Tauri 2.12.4（`Cargo.lock`）。

第二层同源问题：`workbench.rs` 把 `DataRoot::resolve("cache/workbench-webview")`（`canonicalize` 产物，Windows `\\?\C:\...` verbatim 路径）直接赋给 `window.data_directory`。对照实验表明，**仅剥前缀不足以启动 renderer**（profile 目录甚至未创建），本机沙箱本身无法拉起渲染进程；而仅加 `--no-sandbox`（保留 verbatim 路径）即可正常渲染。

## 决策

1. **主窗口改在 `setup` 中用 `tauri::WebviewWindowBuilder` 构建**，保持 label `main`、url `workbench.html`、标题与尺寸/最小尺寸与 `tauri.conf.json` 原定义一致（config 内声明窗口清空，避免重复窗口）。
2. **显式 `data_directory` 剥离 `\\?\` 前缀**（`plain_path`，与 `workbench-engine/src/avatar/process.rs::external_path` 同源；安全校验仍在 `DataRoot::resolve` 内完成，纯出口转换）。
3. **Windows 默认附加 `--no-sandbox`**：按 wry 文档要求同时保留其默认参数 `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`；设置 `NAI_WEBVIEW2_KEEP_SANDBOX=1` 可退出并恢复默认沙箱。
4. **新增单测** `plain_path_tests::strips_verbatim_prefixes`；命令面（39 条）、权限表、proto、前端约定零变更。

## 理由与权衡

- 恢复优先：空白是 P0 级可用性故障，应用只加载本地 `tauri.localhost` 内容，单操作员单机场景；关闭 WebView2 渲染器沙箱的安全代价低于工作台完全不可用。
- 该参数已是全部真机 harness 的既有前提（工程档案「WebView2 走查需 `NAI_WEBVIEW2_EXTRA_ARGS=--no-sandbox`」），固化到 exe 消除「直接双击空白、带环境变量才正常」的双轨差异。
- `NAI_WEBVIEW2_KEEP_SANDBOX=1` 保留审计/回归入口，避免静默永久降级。

## 被否备选

- 只剥 `data_directory` 的 verbatim 前缀：对照实验证伪——仍无 renderer，profile 未创建。
- 靠 `WEBVIEW2_USER_DATA_FOLDER` 环境变量给操作员窗口换普通路径：Tauri 显式 `window.data_directory` 优先，环境变量不生效（对照实验证伪）。
- 在 `main` 中 `std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", ...)`：edition 2024 下需 `unsafe`，触犯 `-F unsafe-code` 红线，否。
- 仅用桌面快捷方式/说明文档要求操作员带环境变量：不解决双击启动空白，否。

## 后果

- 干净启动（不带任何额外环境变量）实测出现 `renderer` 进程，页面恢复显示；门控：桌面 83/0、clippy 0、fmt 262 基线零新增、架构守卫通过。
- 遗留：WebviewWindowBuilder 接管窗口后，若未来调整 `tauri.conf.json` 窗口尺寸/标题，须同步 `workbench.rs::setup` 的 builder 参数（本 ADR 记录单一真源转移）。
