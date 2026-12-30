# 2026-12-27 V6.1 设备电平：不显示假电平与设备采样回报

## 1. 范围与结论

补齐 [P0 1.1 走查记录](2026-12-27-v61-p8-1-1-walkthrough.md) §2 与 §7 登记的最后一个非真机界面缺口「直播工作台的波形/电平仍是原型样式占位」。

本轮先核查后端：Rust 侧**没有**数字人输出侧的设备电平（峰值/RMS）聚合契约或命令——`schemas/` 中唯一的音频峰值字段是人声麦克风 `MicStatus.peak_q16`（`workbench_mic_poll`，用于人声接管），与直播舞台输出电平无关；`v561_live_status` 的 `Event` 只含设备回执确认的样本计数 `samples` / `played_samples`。因此未新增命令、未改 Rust 源码/契约/权限/OpenSpec，也不伪造「设备电平」读数。

按 `openspec/changes/implement-v61-night-studio/design.md`「仅使用设备聚合值画电平，缺失显示不可用」与 UI01「禁止白屏或假电平」，改为：

- 删除舞台上的动画电平条（`Meter`，CSS `@keyframes beat`）与 96 根静态装饰波形（`BARS`）以及按段号伪造的播放进度（`segmentIndex + 0.35`）；不再渲染任何 `.meter` / `.waves` 元素。
- 电平位置固定显示「设备电平不可用」（`LEVEL_UNAVAILABLE`），不声称真实读数，也不再用动画暗示有电平输入。
- 波形位置改为设备采样进度条（`.sampleTrack`），**仅**由 `v561_live_status` 的设备回执样本 `samples` / `played_samples` 驱动；缺失或不合法时显示「设备采样未回报」，不显示数字。
- 双宿主走查与视口脚本新增断言（0 个假电平元素、必须有「设备电平不可用」、1 条采样读数且格式为「设备采样未回报」或「设备采样 已播 X / Y」）。

## 2. 后端能力核查（为何不新增契约）

| 候选来源 | 实际内容 | 能否作为舞台输出电平 |
| --- | --- | --- |
| `v561_live_status`（`Event`） | `samples` / `played_samples`（输出设备回执确认的样本计数）、`busy`、`kind`、`code`、`prepared` 标志、`obs_port` | 可作为**设备采样进度**聚合值；不含电平（峰值/RMS） |
| `MicStatus.peak_q16`（`workbench_mic_poll`） | 人声麦克风采集峰值，限人声接管旧界面 | 不是数字人输出电平，不能挪用 |
| `output-keeper` / `v561_stream_audio_output` / `v561_stream_audio` | 回执含 `received_samples`、`submitted_samples`、`played_samples`、`free_samples` 与实际设备时钟观测 | 无峰值/电平字段；瞬时电平也未在 200ms 轮询的 `Event` 中上报 |
| `stream_audio.proto` / `live_session.proto` | 无 level / peak 字段 | 无现成契约 |

要显示真实输出电平，需要新增后端设备电平聚合（在音频输出回调侧计算并经回执/事件上报）及对应契约字段，涉及 proto 生成四语言代码、HMAC 回执覆盖与真机设备验证；这超出本轮范围，且本机无真机证据不能宣称。因此本轮只交付按规格的「不可用」形态与真实设备采样读数，未虚构 `v561_*level*` 命令（单测以闭世界断言锁定）。

## 3. 设计

- 新增 `apps/workbench-desktop/ui/night/level-model.ts`（纯逻辑，无 React/native 导入，可单测）：
  - 常量 `LEVEL_UNAVAILABLE = '设备电平不可用'`、`SAMPLES_UNAVAILABLE = '设备采样未回报'`。
  - `deviceSamples(view)` 读取 `view.samples` / `view.playedSamples`（兼容 proto 生成的十进制字符串与数字）：两者缺失、空串、非整数、总数为 0、已播大于总数或负数时返回 `{available: false, percent: 0, text: '设备采样未回报'}`；否则返回 `{available: true, percent, text: '设备采样 已播 X / Y'}`（`percent` 截断到 0.1%，100% 仅在已播等于总数时出现）。
- `apps/workbench-desktop/ui/night/live.tsx`：
  - 删除 `BARS`、`Meter` 组件与按段号计算的 `progress`。
  - `const samples = deviceSamples(view);`
  - 舞台占位（语音模式/未选肖像）：`<strong>` 状态文字 + `.levelTag`「设备电平不可用」。
  - 底部 meta 行：移除 `<Meter count={6}/>`，保留语音模式文字与段号。
  - `wavebox`：`soundline` 内改为 `.sampleTrack` 进度条（宽度仅取 `samples.percent`），下方新增 `role="status"` 的 `.deviceLine`，显示「设备电平不可用」与 `.device-samples`（`samples.text`）。
- `apps/workbench-desktop/ui/v561-voice.css`：新增 `.levelTag`（静态灰点胶囊，无动画）、`.deviceLine`、`.sampleTrack`（轨道 + 实心进度，无 `animation`）及 ≤660px 的紧凑间距；既有 `.meter` / `.waves` 样式保留但已无任何 DOM 引用（老样式表共享，不做大范围删除以降低回归风险）。
- `scripts/check-v561-pages.mjs`：`measureExpression` 增加 `level: {fake, tags, samples, track}`（`fake` 统计 `.meter, .waves`）；直播工作台页断言 `fake === 0`、存在「设备电平不可用」、`track === 1`、`samples` 仅一条且匹配 `^(设备采样未回报|设备采样 已播 \d+ / \d+)$`。
- `scripts/check-v561-viewports.mjs`：测量 `level: {fake, unavailable}`，直播页每个视口场景增加断言「live level unavailable without fake meters」。
- `tests/v561/device-level-ui.test.cjs`（4 项）：设备采样读数正反例；缺字段/非法值全部显示不可用；`live.tsx` 不含 `Meter`/`BARS`/`.meter`/`.waves`/`0.35` 且绑定 `deviceSamples(view)` 与三处新标记；走查脚本断言与「后端无 `fn v561_*level` 命令」的闭世界检查。

## 4. 验证

- **单测**：`node --test tests/v561/device-level-ui.test.cjs` 4/4 通过；带 `NAI_CONTRACT_PYTHON` 的全量 `tests/v561` → **35 passed / 0 failed**（上一轮 31 + 本轮 4）。
- **前端构建**：`node scripts/build-v561-voice.mjs` → 69 模块，css **40.94 kB** / js **422.24 kB**（`v561-voice-CrboFtMT.css`、`v561-voice-BVGk-k87.js`，5.84s）；重编 `nai-v561-voice-workbench.exe` 31.60s（`--manifest-path apps/workbench-desktop/Cargo.toml`）。
- **双宿主 16 页走查**（`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-pages.mjs --host both --out target-windows/tmp/v61-pages-level1`）：
  - `pages: 32/32 clean; hosts=browser:completed,webview2:completed`，两宿主运行期异常 0。
  - 直播工作台页两宿主读数一致：`level.fake = 0`、`level.tags = ['设备电平不可用','设备电平不可用']`（舞台胶囊 + 底部状态行）、`level.samples = ['设备采样未回报']`、`level.track = 1`；`live` 四区域均存在；截图 `target-windows/tmp/v61-pages-level1/webview2-00.png`。
  - 回归：`unsaved-leave guard: ok`、`request ledger: ok`、`skills state: ok`、`policy trial: ok`（含 `diffOk` 等）全部保持通过；浏览器弹窗 `Alt+M` ok。
- **双宿主视口**（`... check-v561-viewports.mjs --host both --out target-windows/tmp/v61-night-ui-both9`）：**36/36**（browser 18 + webview2 18），两宿主 `completed`、异常 0；18 个直播页场景的 `live level unavailable without fake meters` 全部通过（`level.fake=0`、`level.unavailable=true`），无溢出/越界/遮挡。
- **门控**：`workbench-frontend.mjs` 通过（7.84s）；`cargo clippy --offline --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-v561-voice-workbench --tests -- -D warnings` 通过（15.37s）；桌面串行 **165 passed / 0 failed / 6 ignored**（26.19s）；`cargo xtask schema --check` **35 capabilities / 327 protobuf messages 无漂移**；`cargo xtask check --secrets` **4052 文件 0 诊断**；`check-v561-registry.mjs` **34 ACC 2/1/31**（未改 registry）；OpenSpec `validate --all --strict` **205 passed / 0 failed**；`git diff --check` CLEAN。

## 5. 遗留与下一步

- 真实设备电平（输出峰值/RMS 的聚合与契约）仍未实现：后端无来源、无 proto 字段；界面按规格显示「设备电平不可用」并按设备回执样本显示采样进度，不显示假电平。若产品需要真实电平，需先定义并实现输出设备电平聚合契约（涉及输出回调、回执/事件字段与真机验证）。
- 走查登记的非真机界面缺口至此清零；剩余为操作员真机证据项（总规格 3.2、4.x、5.x、6.x、7.x、8.2、9.2、9.3、v60 房间证据、故事/无人值守真机场次）、真实设备电平契约、实施包归档；34 ACC 与各实施包状态不变。

## 6. 提交与 CI

- 提交 `669f76e fix(v61): show unavailable device level instead of fake stage meters`（10 文件 +229 −19）已推送 `b19158e..669f76e`。
- CI run `52057549501` 双平台 `completed/success`：Ubuntu `04:35:27Z→04:46:34Z`、Windows `04:35:28Z→05:08:40Z`，各 22 步 `BAD []`；step 12「Workbench engineering scope」双平台 success（Ubuntu `04:36:54Z→04:45:05Z`、Windows `04:37:27Z→04:57:13Z`），`head_sha` 为 `669f76ea4b04148955688dd40ff9f344604694ea`。观测窗口 `04:35:29Z→05:12:49Z`（4 分钟稀疏轮询，带 `cb=` 与 `Cache-Control: no-cache`；`04:47:44Z` 一次匿名 API 配额提示不据此判态；`05:12:01Z` 读到完成态）。
