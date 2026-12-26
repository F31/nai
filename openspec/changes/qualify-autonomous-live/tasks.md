## 1. P8 视口与缩放预检

- [x] 1.1 新增 `scripts/check-v561-viewports.mjs`：headless Chrome 服务 Vite 产出或 CDP 驱动真实 `nai-v561-voice-workbench.exe`，九档视口 × 直播/设置场景测量溢出/越界/遮挡/列数/底部导航/安全键并截图；浏览器 18/18 通过（Chrome `159.0.8154.108`，`target-windows/tmp/v561-p8-viewports/`，含 `Alt+M` 未知回执提示）。详见 `docs/reports/2026-12-26-v61-p8-viewport.md` 与 `docs/reports/2026-12-26-v61-p8-ui01.md`。
- [x] 1.2 Windows WebView2 宿主验证 1440×900、1280×800、1024×768 与 125%/150% 缩放、850/851 边界并截图核对操作可达性；2026-12-27 以 `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox` 启动真实 WebView2 宿主（`Edg/159.0.4402.78`，目标 `http://tauri.localhost/v561-voice.html`），9 视口 × 直播/设置 18 场景通过并截图；首轮发现 851×900 直播页「开始本机语音问答」按钮溢出被右侧卡片遮挡，修复后 18/18。详见 `docs/reports/2026-12-27-v61-p8-9-1-webview2.md`。

## 2. UI01 外壳与常驻安全键

- [x] 2.1 新增 `v561_live_safety` 命令（`Mute`/`Takeover` 分别置标志、立即撤权、取消在途语义、锁外停止出声），`LiveInboxView` 暴露 `muted/takeover`，补安全动作单测。详见 `docs/reports/2026-12-26-v61-p8-ui01.md`。
- [x] 2.2 直播页与设置页常驻「静音/接管/结束」安全条、`Alt+M` 独立静音、2.5 秒无回执显示「状态未知」；CSS 断点统一为 851/850，≤850 固定底部导航与主滚动区；桌面串行回归 **165 passed / 0 failed / 6 ignored** 时复跑浏览器视口 18/18 通过。
- [x] 2.3 WebView2 宿主下复测 850/851 边界、安全条可见性与缩放可达性（与 1.2 同阻塞）。2026-12-27 通过：WebView2 与浏览器各 18/18，850 单列+底部导航、851 双栏，安全键「静音/接管/结束」两页所有视口可见，125%/150% 缩放无溢出/越界/遮挡、运行期异常 0。

## 3. 长稳与发布组合

- [ ] 3.1 依次完成 10 分钟基线、30 分钟混合、2 小时干预、4–8 小时长稳，记录构建、环境、延迟分位、队列峰值、内存、显存、音画偏差、费用与失败。
- [ ] 3.2 对照 `tests/v561/registry.yaml` 逐项核查 UX、LIVE、PIPE、OUT、REL、RES 及其余适用项，发布组合走完整 T/E/U；任一越权、双播、错分支、重复结算、部分冒充完播、泄露或停后复活即阻断放行。核对口径与操作员清单见 `docs/reports/2026-12-27-v61-release-qualification-runbook.md`。
- [ ] 3.3 更新 `docs/development-plan.md` 与实测报告，取得操作员证据后勾选并归档本包（当前 34 ACC 仍 2 passed / 1 blocked / 31 pending，本包保持活动）。
