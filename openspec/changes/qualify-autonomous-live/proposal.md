# qualify-autonomous-live

## Why

P1–P7 已交付夜航工作台的统一导演、授权内容库、互动编排、故事技能、七域记忆、无人值守安全与音画绑定，但[总规格第 9 节](../implement-v61-night-studio/tasks.md)的 P8 验收没有独立实施包：工作台在 1440×900、1280×800、1024×768、125%/150% 缩放、851/850 边界、768×1024、390×844 下缺少可重复测量脚本；850px 以下没有底部导航与常驻安全键，没有常驻静音/接管/结束命令与 `Alt+M` 快捷键；34 项 ACC 的发布核对、10 分钟至 4–8 小时长稳与发布组合 T/E/U 没有统一执行口径。按 [ADR 0210](../../../docs/adr/0210-v61-night-studio-director.md) 补建本包，登记已交付的视口脚本与 UI01 外壳修复，并把仍待操作员真机的项留作未勾选任务。

## What Changes

- 新增 `scripts/check-v561-viewports.mjs`：将 Vite 产出的工作台 UI 交给隔离 headless Chrome，或以 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>` 驱动真实 `nai-v561-voice-workbench.exe`，经 CDP 设置 CSS 视口、按祖先 `overflow` 求交判定可见性、测页面横向溢出/控件越界/遮挡/栅格列数/底部导航/安全键并截图；浏览器侧另测 `Alt+M` 未知回执提示。
- UI01 外壳修复：新增独立安全命令 `v561_live_safety`（`Mute`/`Takeover` 分别只置对应标志、立即撤权、取消在途语义、停止出声），`LiveInboxView` 暴露 `muted/takeover`；直播页与设置页常驻「静音/接管/结束」安全条，全局捕获监听 `Alt+M` 触发静音，无回执显示「状态未知」；`ui/v561-voice.css` 将 `.live-grid` 与 `.settings-layout` 堆叠断点统一为 `851/850`，≤850 启用固定底部导航与主滚动区。
- 未交付：Windows WebView2 宿主 1440×900、1280×800、1024×768 与 125%/150% 缩放测量、850/851 边界与安全键可达性宿主复测、10 分钟/30 分钟/2 小时/4–8 小时长稳、34 项 ACC 发布组合 T/E/U。本包不改 `schemas/` 契约、数据库结构、34 ACC 状态与 [V5.6.1 基线](../../../docs/design.md)。

## Capabilities

### New Capabilities
- autonomous-live-qualification — P8 视口与缩放可达性、常驻安全键、长稳与发布组合验收口径

## Impact

仅涉及桌面壳 UI/宿主命令、检查脚本与验收文档；不改协议、配置契约、34 项 ACC 状态与 V5.6.1 执行基线。跨阶段约束见 `implement-v61-night-studio`，本包只定义 P8 细化增量。
