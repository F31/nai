# 2026-12-08 V5.6.1 工作台直播页重组（备播/直播合并）

## 范围

仅前端重组：`apps/workbench-desktop/ui/v561-voice.tsx` 的 `Voice` 主组件渲染结构与
`v561-voice.css`。不新增功能，不改任何引擎命令、Tauri invoke、协议或状态机语义；
所有按钮的 disabled 条件与错误文案逐字保留。34 项 ACC 与验收注册表不变。

## 变更

- 一级 Tab 从「备播 / 直播 / 复盘 / 设置」减为「直播 / 设置」。
  - 备播页内容并入直播页：讲稿编辑与场次管理（SavedScene）合并为「讲稿与场次」卡片，
    消除两处 textarea 共享同一 `text` 状态的重复呈现；原「开始已保存场次」的跨 Tab
    跳转（setPage('live')）成为页内操作。
  - 复盘 Tab 移除：彩排回执（trialResult）在直播页内嵌卡片呈现，可手动关闭；
    私有试播退出后回到直播页。
- 新增常驻「本场状态」栏：语音 / 画面 / OBS 三枚就绪徽标（合并原备播页「本场依赖」
  清单与直播页 setupReport 两处口径），右侧常驻大号「■ 停止」。依赖有问题时自动
  展开问题清单并提供「前往设置检查」入口；全部通过时只占一行。
- 直播页改双列网格（窄屏自动单列）：左列为讲稿与场次、讲解控制、互动提问、
  折叠区；右列为实时弹幕（LiveInbox）。
- 功能分级：
  - 大号主按钮：一键开始本机讲解（primary large）、停止（常驻状态栏）。
  - 次级：私有试播、查已确认 FAQ / AI 回答、弹幕候选审核操作。
  - 折叠 details（默认收起）：「高级与演练」（逐步彩排与播放、独立 OBS 输出、
    循环播放、即时生成讲解、弹幕演练）、「直播肖像」（选择/预览/导入）。
  - SavedScene 沿用既有 details 折叠。
- 行为变化（有意）：直播页内容改用 `hidden` 常驻挂载，进入设置页时 LiveInbox 的
  只读状态轮询（1s tick）不再中断，返回直播页时弹幕列表与候选状态保留。
  语音-only 模式不再显示肖像与高级音画折叠区（与画面无关），弹幕与讲稿保留。

## 验证

- `node scripts/workbench-frontend.mjs`：contracts-ts tsc + workbench-desktop
  tsc --noEmit + vite build 通过（Windows 侧 node）。
- `node scripts/build-v561-voice.mjs`：v561-voice 入口 tsc --noEmit + vite 构建通过。
- `node --experimental-strip-types --test tests/*.test.mjs`（apps/workbench-desktop）：
  2 项布局守卫通过。
- 真实 exe 已重建：`target-windows/build/debug/nai-v561-voice-workbench.exe`
  （cargo build --offline，Windows 1.96.0-msvc）。

## 未做 / 待验

- 界面为结构性重组，未经人工操作验收；需人工跑一遍 写稿 → 彩排 → 开播 →
  弹幕回复 → 停止 全流程确认呈现与交互。
- 未拆分新文件（scene-card / advanced-panels 独立成文件的原方案）：Voice 组件
  持有约 20 项跨面板状态，抽离需大量 props 透传，本轮以文件内重组换取零行为风险；
  后续如需再按面板边界拆分。
- workbuddy 评审的 TTS provider trait/能力位/SsePcm 后续项与本轮无关，仍在独立变更。

## 同日修复（人工走查反馈）

- 设置页下方漏出直播内容：`.live-stack` 的 `display: flex` 覆盖了 `hidden` 属性的
  UA 样式，补 `[hidden] { display: none !important }`。
- 实时弹幕区域：网格改 `align-items: stretch`，弹幕卡片 flex 撑满与左列同高，
  表格区 flex 自适应滚动（替代固定 max-height）；列宽比从左 3/右 2 改为左 2/右 3。
- 弹幕表格改 `table-layout: fixed` + 固定列宽（时间 5.5rem / 平台 4rem / 类型
  3.5rem / 观众 6rem / 状态与操作 6.5rem），仅内容列允许换行，其余列单行省略；
  同时移除旧规则误给内容列加的 nowrap。
- 修复后 v561-voice 入口重新构建、exe 重建通过（15:09）。

## 音色选择（同日追加）

- 实证 audiocpp 音色机制：`voice_presets` 为**对象映射**（名称 → `{voice_ref, reference_text}`），
  配入 `config/cosyvoice3.json` 并重启后 `GET /v1/audio/voices` 列出名称；合成请求带
  `voice=<名称>` 成功（94124B WAV / 1.02s），未知名称被服务端拒绝。已在服务端登记
  首个具名预设 `zhizi-ref`（沿用现有授权参考音），原配置备份为 `cosyvoice3.json.bak-20261208`。
- NAI 侧：适配器开放 `audiocpp::list_voices`（`nai-llm-openai`），桌面新增
  `v561_tts_voices` 命令（audiocpp 读 `/v1/audio/voices`，qwen 走 discover；服务不在线
  如实返回检查错误，不伪造列表）。TTS 设置的音色字段在 audiocpp 下变为下拉
  （服务端默认 + 服务端预设），带「读取/刷新音色列表」按钮，检查通过后自动读取。
- 验证：adapter 38 项、桌面 bin 串行 48 项（+1）、前端 v561 入口构建、exe 重建通过。
- 未做：上传音频/实时录制克隆音色（需 NAI 管理音色库与 audiocpp 重启生命周期，
  含声音权合规确认，须单独立项）；音色试听按钮；请求级 voice_ref 覆盖仍禁止（ADR 0209）。

## 弹幕区高度与审批交互（同日二次修复）

- 弹幕列表随事件增多撑高页面：grid 行高由最高内容决定，flex 约束不住。改为宽屏下
  弹幕卡（.inbox-card）`position: relative` + 内容层 `.inbox-fill` 绝对定位——卡片不再
  参与行高计算，行高由左列决定，表格区域内部滚动；窄屏单列回退 max-height 24rem。
- 逐条审批不可持续：操作列的「预览 FAQ」在智能审核开启时隐藏（自动管线已接管，
  避免双重处理）；礼物/进房的预览按钮保留（自动感谢/问候未覆盖直连模式）。新增两条
  情境提示：自动管线全开时说明列表仅供监督；未开智能审核时建议开启，只处理例外。
  自动审核/播报/感谢/问候的规则引擎（Harness 侧 smart_review/auto_speak 等）为既有
  能力，本轮只做 UI 引导，未改引擎语义。
- v561 入口与 exe 重建通过。
