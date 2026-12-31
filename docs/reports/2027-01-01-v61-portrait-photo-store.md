# V6.1 肖像导入收敛到单一照片组件：JPEG、8 MiB、内容寻址

日期：2027-01-01　·　范围：`crates/nai-avatar-files/src/photo.rs`、`adapters/storage-sqlite/src/workbench_store.rs`、桌面 `visual_settings` / `setup`、新增 [ADR 0220](../adr/0220-portrait-import-photo-store.md)
前序：[依赖探测对齐 BackendSpec](2027-01-01-v61-probe-backend-spec.md)、[清理第二批](2026-12-31-v61-cleanup-batch-two.md)

## 1. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| 肖像准入 | 桌面 `validate_source` 自校验 PNG/JPEG、≤20 MB、8 字节前缀 + 扩展名；`setup.rs` 第三次重复扩展名/大小检查 | 只走 `nai-avatar-files::photo`：`read_photo_file` 要求绝对路径、普通文件、非符号链接、`1..=8 MiB`，`inspect_jpeg` 校验 JPEG 帧与尺寸（≤4096、≤16M 像素） |
| 肖像落盘 | `assets/characters/portrait-<hash16>.<ext>`（`characters.source_image`） | 内容寻址 `avatar-photos/<sha256>.jpg`（`characters.source_image = avatar-photos/<sha256>.jpg`，`source_hash = sha256`） |
| 哈希与预检 | 桌面 `digest()` 自行 SHA-256；预检/激活/预览各读一次原文件 | `photo::read_stored_photo` 读回并按内容寻址摘要重验；`portrait_problem`/`preview`/`activate` 直接复用；`setup.rs` 的 `portrait_sha256` 取 `read_photo_file` 元数据 |
| 错误码 | `portrait_problem`/`validate_source` 各自返回 `PORTRAIT_*`；photo 模块透出 `AVATAR_*` 内部码 | photo 模块统一 `PHOTO_*`；桌面 `portrait_error()` 一处映射回原有 `PORTRAIT_*` 界面阻断码 |
| `import_asset` | 三类素材一条通用路径（按扩展名保留后缀、`AssetKind::dir/max_bytes/label`） | 按类型拆 `import_portrait` / `import_voice` / `import_knowledge`，后两者共享 `read_asset_source`/`asset_name`/`store_asset`；肖像委托照片组件 |
| 界面同步 | 文件过滤 `png/jpg/jpeg`；`PORTRAIT_INVALID` 文案「不超过 20 MiB 的 PNG 或 JPG」 | 过滤 `jpg/jpeg`；文案「不超过 8 MiB 的 JPG」（`ui/night/api.ts`、`ui/night/session.tsx` 两处） |
| 桌面依赖 | 清理第一批后 `nai-avatar-files` 零引用；`png` 仅测试夹具使用 | 新增 `nai-avatar-files` 路径依赖（桌面锁文件 +1 行）；移除 `[dependencies]` 的 `png`（`[build-dependencies]` 的 `png` 生成图标仍需保留） |

## 2. 关键实现事实

- **单一照片策略**：`crates/nai-avatar-files/src/photo.rs` 现同时是照片草稿（`photo_draft::prepare`）、迁移备份（`avatar_backup::verify_photos`/`copy_photos`）与肖像导入的唯一验收源。新增 `read_photo_file`（有界读取用户选中的文件）与 `stored_photo_path`（摘要校验 + 规范路径），`read_stored_photo`/`store_photo`/`copy_stored_photos` 的错误码改为 `PHOTO_*` 族，不再向外泄漏 `SelectedDirectory` 的 `AVATAR_*` 内部码。
- **内容寻址落盘**：`workbench_store::import_portrait` 用 `read_photo_file` 读源文件，`store_photo` 写 `avatar-photos/<sha256>.jpg` 并读回比对元数据；`characters` 行以 `INSERT OR REPLACE` 按 `portrait-<sha16>` 去重。同图重复导入不会产生副本。数据根初始化不再创建 `assets/characters`；语音/知识导入的目录、命名与上限（50 MB / 10 MB）保持不变。
- **桌面零照片规则**：`visual_settings::portraits` 只查 `id,name,source_hash`；`Preview`/`portrait_problem`/`activate` 全部经 photo 组件；`activate` 用 `stored_photo_path` 给出绝对路径给 `default_config_for_portrait`（后者仍用 `read_photo_file` 复核并取 `portrait_sha256`，作为配置写入前的最后一道守门）。`PORTRAIT_MISSING` / `PORTRAIT_INVALID` / `PORTRAIT_CHANGED` / `PORTRAIT_UNREADABLE` / `PORTRAIT_LIMIT` / `PORTRAIT_LIBRARY_IO` 对外码与触发顺序不变。
- **备份闭包不受影响**：基础库 `migration_backup` 的 `photo_inventory` 只枚举 `avatar_photo_draft` 对象引用的摘要，快照的是 `foundation.sqlite`；`characters` 在 `nai.db`，本来就不在该备份闭包里。肖像移入 `avatar-photos/` 不会混入草稿清单，且同摘要自动共享文件。
- **单测**：
  - `nai-avatar-files`：新增 `picked_photo_file_is_bounded_absolute_jpeg_only`（合法 JPEG 读取/路径/相对路径/缺失/PNG 冒名/空文件/超限/目录/存储读回/未知摘要 10 组断言）。
  - `nai-foundation-sqlite`：`imports_user_assets_with_hash_and_no_old_license_import` 改为 JPEG 夹具并断言 `characters.source_image == avatar-photos/<sha>.jpg`、可从内容寻址目录读回；`rejects_oversized_or_symlink_assets` 增 PNG 拒绝、8 MiB+ 拒绝与 symlink 拒绝。
  - 桌面：`write_png` → `write_jpeg`，预览断言 `data:image/jpeg;base64,`；新增 `png_portrait_is_rejected_with_the_invalid_code`（PNG 被拒且不入库）。
- **未触碰**：命令面、权限表、proto、操作员配置、旧 `nai.db` 行（不迁移）、`avatar_photo_draft`、`avatar_backup`、迁移备份流程、语音/知识导入。

## 3. 证据

| 项 | 读数 |
|---|---|
| 代码改动 | 8 文件 **+371/−240**（含桌面 `Cargo.lock` +1） |
| `nai-avatar-files --lib` | **11 passed / 0 failed / 1 ignored**（较此前 +1 用例） |
| `nai-foundation-sqlite --lib` | 212 passed / 1 failed（`rejects_symlink_escape_when_parent_exists`，既有 symlink 权限边界 `Os 1314`，非本轮回归） |
| 桌面 `--bins` | **79 passed / 0 failed / 6 ignored**（较上轮 78 增 1 用例） |
| `nai-workbench-engine --lib` | 133 passed / 2 failed / 7 ignored（2 项 `native_*` 缺 `NAI_AVATAR_PYTHON`，基线不变） |
| `nai-workbench-engine --test foundation` | 23 passed / 2 failed / 10 ignored（同两项 `native_*` 环境边界；照片草稿与备份用例通过） |
| clippy | `--workspace --all-targets -D warnings` 0；桌面 `--all-targets -D warnings` 0 |
| 架构守卫 | 通过（38 命令 / 490 历史路径）；自测 **17/17** |
| 依赖边界 | 18 个 workspace 包通过 |
| 契约 + 平台矩阵（workbench 清单 22 文件） | **296/296**（`schema.test` 28/28、`doc-links` 22/22） |
| 34 ACC | **3 passed / 1 blocked / 30 pending**（未改） |
| OpenSpec | **207 passed / 0 failed** |
| 凭据扫描 | 3,973 文件 0 诊断 |
| 前端门控 | 通过（typecheck + 构建；两处文案改动编译进产物） |
| 改动文件 rustfmt | 通过 |

**未运行（不宣称通过）**：`cargo xtask test --suite contracts` 与 `schema --check`（本机缺 protoc 3.21.12）、验收 Python 套件、`p3-*` 真机、数字人端到端场次、CI 结果。

## 4. 未做 / 后续

- 「在用功能迁到新抽象」还剩最后一项：**试听 / 预览接 `stream_output::PreparedSession::play`**；仍走独立 `audition_control` 子进程、`audio::stream_audio::audition_plan_in_task`、宿主 `audition_supervisor` 与桌面命令面，需单独一轮并配真机证据。
- 旧数据不迁移：旧 `characters` 行若指向 `assets/characters/…` 或 PNG 肖像，新链路预检报 `PORTRAIT_MISSING`/`PORTRAIT_INVALID`，需重新导入；这是方案 A 已声明的代价。
- 导入链路目前「桌面读一次分类 + 存储再读一次落盘」；如需单次读取，可在存储层引入带类型的肖像导入错误，暂不为此扩大 `StoreError` 变体面。
