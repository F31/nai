# qualify-autonomous-live 设计

## Context

P1–P7 已在 `apps/workbench-desktop` 交付统一导演、授权内容库、互动编排、故事技能、七域记忆、无人值守安全与音画绑定，并把主要面板集中到「直播/设置」两页。P8 在 2026-12-26 完成视口预检脚本与 UI01 外壳修复（提交 `fdc549b`、`0f26a85`），但这两个提交没有对应的 OpenSpec 实施包；[总规格](../implement-v61-night-studio/tasks.md)第 9 节仍列 9.1–9.3 未勾。本包记录已交付的 P8 范围与真实读数，并把剩余向量化为待操作员执行的任务。

## Goals / Non-Goals

- 目标：可重复的 9 档视口 × 直播/设置测量脚本（浏览器与 WebView2 双宿主）；直播页与设置页常驻「静音/接管/结束」安全键与 `Alt+M`；851/850 断点与 ≤850 固定底部导航；34 项 ACC 发布核对口径与操作员清单。
- 非目标：真实长稳场次、真实 OBS/设备/用户验收、34 ACC 状态升级、协议或数据库变更、模型/worker 改造；不把浏览器测量当作 WebView2 宿主验收。

## Decisions

1. **测量脚本单一来源**：新增 `scripts/check-v561-viewports.mjs`，以 Vite 产出目录 `target-windows/v561-voice-ui` 为被测对象，支持 `--host browser|both|webview2`、`--out`、`--json`；视口清单固定为 1440×900、1280×800、1024×768、1280×800@125%、1280×800@150%、851×900、850×900、768×1024、390×844，页面对为直播/设置，共 9×2 场景。
2. **可见性判定**：按祖先 `overflow` 求交裁剪控件矩形，`position: fixed` 元素不裁剪；排除闭合 `details`、`[hidden]` 与 `content-visibility: hidden` 子树；以 `elementFromPoint` 判定遮挡，页面横向溢出按 `scrollWidth - innerWidth` 计算。
3. **安全控制独立于直播运行态**：新增 `v561_live_safety(action)` 命令，`Mute`/`Takeover` 分别只置各自标志，立即撤权、取消在途语义请求、停止当前出声，命令层在锁外对忙碌的宿主播放控制器 `stop()`；返回 `LiveSafetyReceipt{muted,takeover,epoch}`，未知动作或回执返回 `SAFETY_ACTION_UNKNOWN`/`SAFETY_RECEIPT_UNKNOWN`。前端 `safetyInvoke` 2.5 秒超时，失败显示「未收到…回执，状态未知」。
4. **断点与布局层级**：`ui/v561-voice.css` 统一在基线规则之后写 `@media (max-width: 850px)`，避免被后写规则覆盖；≤850 时 `.live-navigation` 固定底部（`z-index: 40`），`main:has(> .live-navigation)` 自身滚动且高度扣减导航条，内容不进入导航条下方；≥851 保持两列。
5. **双宿主结果分开记录**：WebView2 宿主通过隔离 `LOCALAPPDATA` 与 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>` 启动，CDP 超时只能记为未测量，不得以浏览器结果替代；本轮复测在非交互桌面仍 `/json/list` 返回空 `url/title` 的 `page` 目标且 `Runtime.evaluate`/`Page.enable` 超时。
6. **发布核对只读 registry**：9.3 以 `tests/v561/registry.yaml` 为唯一验收来源，34 项逐项登记状态、环境、操作员动作与通过判据；本机单测与虚拟时钟只作实现检查，不改变 ACC 状态。

## Risks / Trade-offs

WebView2 宿主测量需要可交互 Windows 桌面；当前会话的 CDP 超时使 9.1 的宿主部分无法在本轮取得读数，只能在可交互桌面由操作员重跑。浏览器测量只覆盖 Chromium 布局，不覆盖 WebView2 合成与缩放差异；长稳与真实设备/OBS/用户验收无法以脚本替代。虚拟时钟单测只证明判据，不升级为真机认证。

## Migration Plan

本包只新增脚本、UI/宿主能力与验收文档，回退时移除 `v561_live_safety` 注册与安全条、恢复旧断点与视口脚本即可；不删除已保存的设置记录与数据根。实施包在 9.1–9.3 取得操作员证据前保持活动，不归档。
