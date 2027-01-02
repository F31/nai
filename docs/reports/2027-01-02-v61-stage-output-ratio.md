# V6.1 工作台数字人弹层精简、舞台快捷切换与输出比例切换（2027-01-02）

## 背景与需求

本轮按操作员三条要求继续打磨工作台数字人界面与舞台：

1. **数字人形象弹层**：去掉下方裁剪比例滑杆、拖动条与「保存裁剪」按钮；鼠标移到卡片或卡片被选中时以**浮动边框**效果显示。
2. **数字人舞台**：下方原有的「上一个/下一个数字人」按钮**回退**为「上一段/下一段」段落切换；右上角数字人图标右侧的「数字人」文字**改为左右两个箭头图标**用于更换数字人；点击数字人图标本身仍保持打开形象弹层的功能。
3. **输出比例**：在舞台右下角全屏按钮左侧新增「9:16（适应手机）」与「16:9（适应电脑或电视）」比例切换按钮，点击后切换**舞台与输出**的显示比例。

## 实施

### 输出几何：表示层裁切（新模块）

- 新增 `apps/workbench-engine/src/display/output.rs`：
  - `OutputRatio`（`Landscape` 默认 / `Portrait`，`label()` 返回 `16:9`/`9:16`，`toggled()` 取反）。
  - `OutputGeometry { source_width, source_height, width, height, offset_x, offset_y }`：`for_frame(source_w, source_h, ratio)` 计算等比、偶数、居中的裁剪矩形——768×768 → 16:9 为 768×432（`offset_y=201`，略偏上取人物面部中心），→ 9:16 为 432×768（`offset_x=168`）；过小源（如 16×16）因整数比例校验失败返回 `None`。模型生成帧尺寸保持 768×768 不变，裁切只发生在显示/OBS 输出表示层。
  - 提供 `copy_bgra_to_window`、`crop_bgra`、`crop_u32_to_bgra`、`fill_pixels`、`identity`、`is_identity` 等，供 minifb 窗口、待机、播报与 OBS 编码器统一使用。
  - 5 个单测：两项比例尺寸与偏移、landscape 仅复制中段行不拉伸、portrait 全高居中列、identity 兼容既有编码器、比例 roundtrip/toggle。
- `display/mod.rs` 注册 `pub mod output;`；`display/standby.rs` 删除已无使用者的 `View::dimensions()`，`fill` 收为 `#[cfg(test)]`（仅测试使用，消除 dead_code 警告）。

### 引擎输出链

- `avatar/worker.rs`：`Config` 新增 `#[serde(default)] output_ratio: OutputRatio`；`validate()` 校验输出几何可计算；`base_config()` 与 `avatar/stream.rs`、`speech/prepared_asset.rs` 测试字面量同步。
- `live/control.rs`：`Profile` 新增 `#[serde(default)] output_ratio: Option<OutputRatio>`；`run_inner` 覆盖 `avatar.output_ratio` 并校验（失败 `reject!("avatar_config")`，几何计算失败 `reject!("output_geometry")`）；`ObsProfile::start(geometry)` 改走 `Encoder::start_with_geometry`；`paint_idle` 按 `geometry.output_size()` 建缓冲、`fill_pixels` 并 `observe` 见证。
- `live/stream_output.rs`：`PreparedSession::output_geometry()`；`standby_window`、`script_window`、`output_window` 均按输出尺寸建 minifb 窗与缓冲；完整播报/已备内容/问答/插播的等待待机、帧转换、停止清黑与像素见证全部改用几何；report 增加 `output_frame`（`ratio`、`source_width`、`source_height`、`width`、`height`）；旧自由函数 `copy_bgra_to_window` 删除（由几何方法承担）；相关测试改用 `OutputGeometry::identity(...)`。
- `obs/encoder.rs`：`Encoder` 保存 `geometry`；新增 `start_with_geometry`（保留 `start(..., width, height, port)` 以 identity 兼容）；新增 `submit_source`，与 `keep_silent_image` 一样在提交前按输出几何裁剪（`crop_bgra` / `crop_u32_to_bgra`）。
- `speech/stream_script.rs`、`speech/reply_playback.rs`：待机/等待 LLM 画面按 `session.output_geometry()` 的输出尺寸显示。

### 桌面（Rust）

- `apps/workbench-desktop/src/bin/setup.rs`：`default_config_for_portrait(..., output_ratio: OutputRatio)`，`cache/default-avatar.json` 写入 `"output_ratio"`；`default_config` 用默认 `Landscape`。
- `apps/workbench-desktop/src/bin/visual_settings/mod.rs`：
  - `Request::SetOutputRatio { ratio: OutputRatio }`；`VisualView.output_ratio`；`PortraitSelection.output_ratio`（`#[serde(default)]`）持久化于 `WorkbenchSetting::LivePortrait`；`activate` 透传 `output_ratio`。
  - `SetOutputRatio` 走既有 `BUSY` / `TRIAL_ACTIVE` 保护；有选中肖像且资源无阻断时重新激活（`applied = true`），否则仅保存并返回阻断原因。
  - 新增单测 `output_ratio_persists_with_selection_and_rejects_unknown_values`：默认 landscape、切 portrait 后 `selected` 保持、`MODEL_MISSING` 阻断时 `!applied`、重开 DB 读回 portrait、切回 landscape、非法值 `"square"` 反序列化失败。

### 前端（`apps/workbench-desktop/ui/night`）

- `ui.tsx`：`PATHS` 新增 `left` / `right` 箭头路径。
- `session.tsx`：`VisualView` 增加 `output_ratio: 'landscape' | 'portrait'`；`VisualRequest` 新增 `set_output_ratio`、移除 `set_crop`；删除 `crop/setCrop` 状态与分支；`set_output_ratio` 完成通知（`输出比例已切换为 …` / `输出比例已保存为 …，资源不足时尚未应用。`）。
- `live.tsx`：
  - `AvatarModal`：删除 `PORTRAIT_CROP` 常量、`<label htmlFor="portrait-crop">`、`#portrait-crop` range 输入与「保存裁剪」按钮；提示改为「选择后立即应用并刷新舞台画面；视频模型目录仍在『设置 → 模型 → 视频模型』管理。」
  - 舞台：外层 `.stage` + `.screen`，按 `output_ratio` 标 `portrait`/`landscape` 与 `data-ratio`；右上角按钮组为「数字人图标（打开形象弹层）+ 左箭头（上一位数字人）+ 右箭头（下一位数字人）+ 设置」，箭头复用 `switchAvatar(±1)`（`select_portrait`）并在 `multiAvatar` 为假或忙碌时禁用。
  - transport 回退为段落语义：`上一段`/`下一段` 调用 `s.setSegmentIndex`，按 `segmentIndex` 禁用，恢复第 N/M 段指示。
  - 全屏按钮左侧新增比例按钮（`.ratioBtn`，含 `16:9`/`9:16` 与「适应电脑或电视」/「适应手机」），`aria-label`/`title` 写明当前与切换目标，点击调用 `set_output_ratio`。
- `styles/panels.css`：末尾追加——
  - 浮动卡片：`.portraitCard` 静止无阴影，`:hover/:focus-within` 上浮 4px + 绿色描边外发光，`.on` 上浮 2px + 实色描边，`prefers-reduced-motion` 关闭位移与过渡。
  - 舞台容器查询：`.stage` 为尺寸容器，`.stage .screen` 按 16:9 / `.stage.portrait .screen` 按 9:16 取 `min(100cqw, 100cqh*比例)`，小屏媒体查询下按容器宽高比留白。
  - 竖屏紧凑叠加：叠加层收边距、caption clamp 字号并两行截断、meta 换行；`@container (max-width: 230px)` 下隐藏待机 chip 文字、比例按钮文字与设置按钮，缩小玻璃按钮。
- `pages-ops.tsx` / `pages-plan.tsx` / `task-routing-model.ts`：清理残留「面部裁剪/裁剪」引导文案（`PORTRAIT_CROP_INVALID` 既有错误文案保留）。

## 门控与证据

- 前端门控 `node scripts/frontend-gate.mjs`：4 步全过（contracts-ts typecheck/build、桌面 typecheck、Vite 构建）；产物 `target-windows/workbench-ui/assets/workbench-CETyK6Ol.css`（34,383 B）、`workbench-icdT1XT1.js`（476,868 B）。
- 引擎单测 `cargo test -p nai-workbench-engine --lib`（`NAI_AVATAR_PYTHON` / `NAI_CONTRACT_PYTHON` 指向 `target-windows/flashhead-venv/Scripts/python.exe`）：**150 passed / 0 failed / 7 ignored**（含 `display::output` 新增 5 测）。
- 桌面单测 `cargo test -p nai-workbench-desktop --locked`：**85 passed / 0 failed / 6 ignored**（`visual_settings` 8 过，含新增比例持久化与非法值单测）。
- Clippy：`cargo clippy -p nai-workbench-engine --lib --locked -- -D warnings` 与 `cargo clippy -p nai-workbench-desktop --bins --locked -- -D warnings` 均 0 警告。
- 验收测试 `node --test tests/acceptance/*.test.cjs`：**81 pass / 0 fail / 3 skipped**（共 84 项），ACC 保持 `3 passed / 1 blocked / 30 pending`。
- 格式：改动 Rust 文件用 `rustfmt --edition 2024 --check` 与 `HEAD` 基准比对，既有差异与新增行零重叠；新文件 `output.rs` clean。
- 真机端到端（`target-windows/tmp/stage-ratio-e2e/`，不入库）：重建 `target-windows/build/debug/nai-workbench.exe` 后，用隔离数据根（11 张肖像、3 段播报、选中`形象02`）经 WebView2 CDP 驱动真实界面，**11/11** 断言全过：
  - `modalHasNoCropUi`：弹层无裁剪滑杆、无「保存裁剪」、无裁剪文案；`modalGrid`：9 张卡片、3 列、`+` 上传卡片存在。
  - `floatingBorderOnHover` / `floatingBorderOnSelected`：静止 `boxShadow: none`、`transform: none`；悬停上浮 4px（`matrix(1,0,0,1,0,-4)`）、绿色描边外发光 `0 0 0 2px rgba(204,250,118,.35)`、底色变亮；选中上浮 2px 且描边为实色绿色。
  - `topAvatarIconAndArrows`：右上角依次为 `数字人形象`（`title` 说明选择与上传）、`上一位数字人`、`下一位数字人`、`画面与输出设置`，均为图标按钮无文字「数字人」；`arrowsSwitchAvatar`：点右箭头后 `selected` 变为下一张（`portrait-dfe0c86105964b64`）。
  - `transportIsSegments`：transport 为「上一段 / 开播 / 下一段」且不含数字人箭头；第 2/3 段时点下一段到 `第 3/3 段` 且 `nextDisabled: true`、caption 含「第三段」，点上一段回 `第 2/3 段`、caption 含「第二段」。
  - `ratioButtonLeftOfFullscreen`、`landscapeStageRatio`：初始 `data-ratio="16:9"`，舞台 528.75×297.42（宽高比 1.778），按钮文案「16:9 适应电脑或电视」，`aria/title` 写明切换目标为 9:16。
  - `portraitSwitch`：点击后 `output_ratio: portrait`、`data-ratio="9:16"`、舞台 167.29×297.41（0.5625）、`cache/default-avatar.json` 写入 `"output_ratio":"portrait"`、文案变「9:16 适应手机」；`portraitSwitchBack`：再点恢复 `landscape`/`16:9` 与 JSON `"landscape"`。
  - 证据：`result.json`、`stage-initial.png`、`stage-portrait.png`、`stage-landscape.png`、`modal-hover.png`。
  - 注：该隔离环境资源探测未通过（返回 `applied:false, blocker:null`），比例切换表现为保存并即时更新舞台界面；真实输出窗口与 OBS 裁剪由 `OutputGeometry` / `display::output` 单测覆盖，本轮未在真机跑模型生成。

## 边界与遗留

- 比例为**表示层裁切**：模型生成帧保持 768×768 正方形，minifb 输出窗口、待机画面与 OBS 编码输入帧按输出几何居中裁剪为 768×432 或 432×768，不拉伸。
- 后端 `SetCrop` 命令与 `PORTRAIT_CROP_INVALID` 文案保留（持久化与既有契约兼容，本轮未删命令面）；前端裁剪入口已移除。
- 竖屏舞台在 547×297 容器内宽约 167px，叠加层已用容器查询紧凑化（隐藏文字标签、比例按钮文字与设置按钮），仍有拥挤感但无重叠溢出。
- 比例切换在资源阻断时只保存不应用，下次选择肖像/应用设置时生效。
- 操作员侧待验收项不变：30 分钟混合场（`danmaku 8796` 无有效信封，BLOCKED）、TTS-02 听感复核、OBS/平台推流与账户侧 500；ACC 保持 `3/1/30`。
