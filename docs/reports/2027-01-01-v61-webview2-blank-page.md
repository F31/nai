# 2027-01-01 V6.1 工作台空白页故障诊断与修复

## 基本信息
- 故障时间：2027-01-01 22:24（操作员重启工作台后）～ 22:35（修复并干净启动验证）
- 影响范围：直接双击/普通启动的工作台窗口整页空白；带 `NAI_WEBVIEW2_EXTRA_ARGS=--no-sandbox` 的 harness 实例不受影响
- 严重程度：P0（核心界面不可用）
- 发现方式：操作员反馈「当前工作台显示一篇空白」

## 时间线
| 时间 | 事件 |
|---|---|
| 22:24 | 操作员实例启动，页面空白 |
| 22:25 | 核对 exe 内嵌 bundle 与磁盘一致（`workbench-wy1ISpNd.js`）；隔离 CDP 实例渲染完整、零 JS 异常 |
| 22:26 | 不带 `--no-sandbox` 复现：CDP 页面 `url=""`/`title=""`、`Runtime.evaluate` 超时，WebView2 子进程无 `renderer` |
| 22:27 | 带 `--no-sandbox` 重启：页面完整（`rootChildren=3`、`bodyLen=287`、截图 395071 B） |
| 22:28 | 对照 A：不关沙箱 + 普通 `WEBVIEW2_USER_DATA_FOLDER` → 仍空白（Tauri 显式 `data_directory` 优先） |
| 22:30 | 对照 B：剥 `data_directory` 的 `\\?\` 前缀、不关沙箱 → 仍无 renderer、profile 未创建 |
| 22:35 | 改由 `WebviewWindowBuilder::additional_browser_args` 固化 `--no-sandbox`（保留 wry 默认禁用特性 + `NAI_WEBVIEW2_KEEP_SANDBOX=1` 退出开关），干净启动出现 `renderer`，恢复 |

## 根因分析
- 直接原因：WebView2 Runtime 159.0.4402.78 在本机沙箱下无法 spawn `renderer` 进程，页面从未加载 `workbench.html`。
- 同源隐患：`DataRoot::resolve` 的 `\\?\` verbatim 路径被原样交给 `window.data_directory`（与 CUDA 预热修复同类路径卫生问题）；单独修复不足以启动 renderer，但保留该修复以避免 WebView2/工具链路径解析风险。
- 为什么没提前发现：全部真机 harness 一直以 `NAI_WEBVIEW2_EXTRA_ARGS=--no-sandbox` 启动，掩盖了普通双击路径的差异。

## 改进措施
| 措施 | 状态 |
|---|---|
| ADR 0234 登记窗口构建与沙箱权衡 | 已落地 |
| `plain_path` + 单测（出口剥 verbatim 前缀） | 已落地 |
| 干净启动 renderer 存在性对照验证 | 已通过 |
| 回归触发条件：升级 WebView2 Runtime 或改 `tauri.conf.json` 窗口定义时复查 | 待办 |

## 门控与证据
- 桌面单测 83/0（新增 `plain_path_tests`）、clippy 0 警告、fmt 262 处（stash 对照基线一致，零新增）、架构守卫通过（命令目录 39 条三面对齐）。
- 证据截图：`target-windows/tmp/v61-operator-repro-1798813568612/window.png`（恢复后完整界面，含数字人肖像与直播舞台），诊断脚本 `target-windows/tmp/blank-diag.mjs`、`operator-repro.mjs`（不入库）。
