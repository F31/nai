# V6.1 直播页「数字人」弹层：肖像预览选择/上传迁移（2027-01-01）

## 背景与需求

操作员要求：直播工作台舞台上的「数字人」按钮点击后弹出数字人肖像预览列表（选择后更新数字人视频界面），弹层内提供上传数字人肖像功能；原「设置 → 模型 → 视频模型」页面的肖像功能移除。

## 实施

- **命令面零变更**：全部复用既有 `live_default_config` 命令与 `read`/`select_portrait`/`import_portrait`/`set_crop` 动作；命令目录 39 条不变，权限文件无漂移。
- **Rust（`apps/workbench-desktop/src/bin/visual_settings/mod.rs`）**：`VisualView` 新增 `previews` 字段（每肖像一条 `{id, name, image}`，`image` 为与单肖像 `preview` 同界限逻辑的 base64 JPEG ≤512 KiB，`Option` 容忍超限）；单测断言 previews 覆盖全部肖像且缩略图/名称正确。
- **前端**：
  - `live.tsx`：舞台「数字人」按钮由跳转设置页改为打开「数字人形象」弹层（`AvatarModal`）：肖像预览网格（`role="listbox"`，选中高亮、缩略图 + 名称）、使用权确认 + 上传肖像按钮、裁剪滑杆 + 保存裁剪、阻断码与通知展示；选择/裁剪后走既有 `updateVisual` 真实命令路径，会话重新装配，舞台画面绑定 `visual.preview` 自动刷新。
  - `pages-ops.tsx`：移除 `PortraitCard` 与三个肖像常量；「视频模型」页仅保留本机 FlashHead 卡（模型目录/检查依赖/保存并应用），新增指引文案「肖像选择与上传已移至直播页『数字人』弹层」；私有彩排页「当前形象」入口文案同步。
  - `styles/layout.css`：新增 `.portraitGrid` 网格与缩略图样式。
- **门控读数**：前端构建与 frontend-gate 4 步全过；桌面单测 81/0/6、clippy 0；fmt 既有遗留 262 处（stash 对照基线一致，本轮零新增）；架构守卫通过（39 条三面对齐、例外 0）；重编 exe 后 CDP harness 端到端验证全过。

## 端到端证据（`target-windows/tmp/v61-avatar-modal-e2e/`，不入库）

真实 exe + 真实数据根 + CDP 驱动：`read` 返回 previews（缩略图 base64 全到位）；点击「数字人」→ 弹层标题「数字人形象」、网格 1 块含 `<img>`、选中态、上传按钮、裁剪滑杆齐备且无设置页肖像下拉；舞台 `#screen` 显示「本场数字人形象预览」`<img>`；设置 → 模型 → 视频模型页 `#live-portrait` 下拉与「导入肖像」按钮消失、迁移指引文案在位。截图 `modal.png`/`settings-video.png`。

## 边界与遗留

- 弹层上传沿用本机文件选择对话框（真实 rfd），不新增 mock/假控件。
- 多肖像切换由 Rust 单测覆盖（双肖像导入/互切/重开持久化）；真机多肖像批量切换截图留待操作员。
- fmt 遗留 262 处照旧历史只读（清理轮可选项）。
