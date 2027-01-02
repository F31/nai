# V6.1 工作台数字人形象卡片网格、删除与快捷切换（2027-01-02）

## 背景与需求

操作员指出前期要求的工作台数字人界面功能未落地，本轮按两条要求补齐：

1. 数字人形象弹层改为**卡片网格**：移除「我拥有该肖像的使用权」复选框及其后端校验逻辑、移除预览下方的「上传肖像」按钮；在卡片末尾增加「+」上传卡片（沿用 JPG、单张 ≤8 MiB、可多选、肖像库最多 64 张的既有规划）；每行 3 张卡片、最多显示 3 行，超出以「更多」展开；悬停卡片右上角浮出删除按钮可删除该卡片；双击卡片选用该数字人并关闭弹层、刷新舞台形象。
2. 主界面「上一段 / 下一段」按钮在存在多个数字人时改为切换数字人（上一位 / 下一位，循环切换）；仅 1 个数字人时保持原段落切换语义。

## 实施

### 后端（Rust）

- `adapters/storage-sqlite/src/workbench_store.rs`
  - 新增 `PORTRAIT_LICENSE_NOTE` 常量，统一肖像库许可备注；`import_portrait` 默认值与之对齐。
  - `DataRoot::remove_portrait(id)`：按许可备注限定删除 `characters` 行；仅当无其他角色引用同一 `source_hash` 时删除 `avatar-photos/<sha>.jpg`；返回是否命中。
- `apps/workbench-desktop/src/bin/visual_settings/mod.rs`
  - `Request`：`ImportPortrait { authorized }` 收窄为 `ImportPortrait`；新增 `DeletePortrait { id }`。
  - 移除肖像导入的 `IMPORT_CONFIRM_REQUIRED` 授权校验分支；知识文档导入的授权校验保持不变。
  - `DeletePortrait` 走 `BUSY` / `TRIAL_ACTIVE` 保护；肖像不存在返回 `PORTRAIT_MISSING`；删除当前选中肖像时清空 `LivePortrait.id` 并持久化，预览随之为空。
  - 新增 `delete_portrait_removes_card_clears_selection_and_drops_photo` 单测，覆盖删除未选中/选中/不存在、持久化清空、内容寻址照片清理；同步更新既有导入测试。
- `apps/workbench-desktop/src/bin/setup.rs`
  - `live_default_config` 的 `Request::ImportPortrait` 分支去掉授权字段匹配，文件对话框保持 JPG/JPG、可多选。

### 前端（`apps/workbench-desktop/ui/night`）

- `session.tsx`
  - `VisualRequest` 增加 `delete_portrait`，`import_portrait` 去掉 `authorized`；移除 `authorizedPortrait` 状态与肖像版 `IMPORT_CONFIRM_REQUIRED` 文案；`updateVisual` 返回 `Promise<boolean>`，供双击成功后关闭弹层，删除成功给出通知。
- `live.tsx`
  - `AvatarModal` 重写为卡片网格：`role="listbox"` + `role="option"` 卡片、选中态、`+` 上传卡片、最多显示 9 张 +「更多（还有 N 张）/收起」、每卡右上角 `.portraitDelete` 删除按钮（阻止冒泡、忙碌禁用）、双击/回车选用并关闭、空态与格式提示。
  - 主界面 transport 在 `visual.previews.length > 1` 时，上一/下一按钮切换为「上一位/下一位数字人」并循环调用 `select_portrait`；单形象时仍为上一段/下一段。
- `styles/layout.css`
  - `.portraitGrid` 固定 3 列；新增 `.portraitCard`、`.portraitDelete`（悬停/聚焦显示、右上角绝对定位）、`.portraitAdd`（暗色虚线卡片）、`.portraitMore`（更多/收起）。

## 门控与证据

- 前端门控 `node scripts/frontend-gate.mjs`：4 步全过（contracts-ts typecheck/build、桌面 typecheck、Vite 构建）。
  - 构建产物：`target-windows/workbench-ui/`（`workbench.html` + 新 CSS/JS）。
- 桌面单测 `cargo test -p nai-workbench-desktop --locked`：**84 passed / 0 failed / 6 ignored**（含新增删除单测）。
- Clippy：`cargo clippy -p nai-workbench-desktop --bins --locked -- -D warnings` 与 `cargo clippy -p nai-foundation-sqlite --lib --locked -- -D warnings` 均为 0 警告。
- 存储层 `cargo test -p nai-foundation-sqlite --lib workbench_store`：15 passed / 1 failed，唯一失败为既有 Windows symlink 权限边界 `os error 1314`（与本轮改动无关）。
- 格式：改动 3 个 Rust 文件用 rustfmt `--check` 与 `HEAD` 基准对比，既有格式差异之外与本次新增行**零重叠**；前端走既有构建门控。
- 真机端到端（`target-windows/tmp/avatar-cards-e2e/`，不入库）：重建 `target-windows/build/debug/nai-workbench.exe` 后，用隔离数据根（11 张数字人肖像、选中`形象02`）经 WebView2 CDP 驱动真实界面，15 项断言全部通过：
  - 弹层标题、无复选框、无「上传肖像」按钮、存在 `+` 上传卡片；
  - 3 列布局、折叠仅 9 张、显示「更多（还有 2 张）」、展开为 10 张且文案变「收起」；
  - 每卡一个删除按钮、悬停时透明度 0→1、按钮位于卡片右上角（偏移约 4.7px）；
  - 删除未选中`形象09`后库剩 10 张且选中保持`形象02`、通知「已删除该数字人形象。」；
  - 双击`形象05`后弹层关闭、`selected` 更新为该肖像、舞台出现本场形象预览；
  - 多形象时按钮标题变为「切换上一位/下一位数字人」，点击下一位选中下一张；
  - 重新打开弹层删除当前选中肖像后 `selected`/`preview` 为空、舞台显示「未选择肖像」。
  - 证据：`result.json`、`modal.png`、`modal-expanded.png`。

## 边界与遗留

- 删除当前选中肖像会清空选择并移除未引用照片；若已有已装配会话引用该肖像，下一次准备/切换将按其原有错误码提示重新选择，不会静默回退。
- 上传仍走本机真实文件对话框（JPG/JPG、可多选），不做模拟；复制/移动、裁剪与保存裁剪沿既有逻辑。
- 数字人切换沿用现有 `select_portrait` 的完整资源复核与 `load` 流程，实际切换耗时受运行环境探测影响（本轮本机约 11 秒），未在本轮优化。
- 操作员侧待验收项不变：30 分钟混合场（`danmaku 8796` 无有效信封，BLOCKED）、TTS-02 听感复核、OBS/平台推流与 `agnes-ai` 账户侧 500。
