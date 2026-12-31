# ADR 0220：肖像导入收敛到单一照片组件（JPEG、8 MiB、内容寻址）

- 日期：2027-01-01
- 状态：已采纳
- 关系：延续 [ADR 0219](0219-probe-follows-backend-spec.md) 的「在用功能迁到新抽象」；消费 `crates/nai-avatar-files/src/photo.rs`（此前只有 `avatar_photo_draft` / 迁移备份使用）

## 背景

同一件「用户选一张肖像」存在三套并行规则：

| 位置 | 准入 | 落盘 | 校验/哈希 |
|---|---|---|---|
| 桌面 `visual_settings` | PNG/JPEG，≤20 MB，8 字节前缀嗅探 + 扩展名 | `characters.source_image` 指 `assets/characters/portrait-<hash16>.<ext>` | 自己算 SHA-256，自己读文件比对 |
| 桌面 `setup.rs::default_config_for_portrait` | 绝对路径、扩展开关、≤20 MB | 只把路径写进 `cache/default-avatar.json` | 再次整文件 SHA-256 |
| `nai-avatar-files::photo` | 仅 JPEG，`inspect_jpeg` 校验帧结构/尺寸、`1..=8 MiB` | 内容寻址 `avatar-photos/<sha256>.jpg` | 读回重验，哈希不一致即 `PHOTO_INTEGRITY_FAILED` |

前两者只做前缀嗅探，不校验 JPEG 帧与尺寸，且与照片草稿/迁移备份使用的严格规则不同；三处上限与格式一旦有人只改一处就会漂移。`import_asset` 还把所有素材混在一条通用文件路径里，肖像借用了不适用于照片的 `assets/characters` 目录与「按扩展名保留后缀」的命名。

## 决策

1. **单一照片策略**：`crates/nai-avatar-files/src/photo.rs` 成为照片的唯一真源，并补齐两个只读入口：
   - `read_photo_file(path)`：要求绝对路径、普通文件、非符号链接、`1..=MAX_PHOTO_BYTES`，有界读取后交 `inspect_jpeg`；
   - `stored_photo_path(root, digest)`：只校验摘要格式并给出 `<root>/avatar-photos/<digest>.jpg`。
   错误码统一为 `PHOTO_*`（`MISSING` / `INVALID` / `DIMENSIONS_REJECTED` / `SIZE_REJECTED` / `UNREADABLE` / `STORE_FAILED` / `INTEGRITY_FAILED` / `IDENTITY_REJECTED` / `PATH_REJECTED`），`read_stored_photo` / `store_photo` / `copy_stored_photos` 不再透出 `AVATAR_*` 内部码。
2. **导入走照片组件并写内容寻址路径**：`adapters/storage-sqlite::workbench_store::import_asset(AssetKind::Portrait, …)` 委托给 `photo::read_photo_file` + `photo::store_photo`，字节落在 `avatar-photos/<sha256>.jpg`，`characters` 行写 `source_image = avatar-photos/<sha256>.jpg`、`source_hash = sha256`；`import_asset` 按素材类型拆成 `import_portrait` / `import_voice` / `import_knowledge`，后两者共用有界读取与命名辅助函数，行为不变。数据根初始化不再创建 `assets/characters`。
3. **桌面不再自带照片规则**：`visual_settings` 只查 `id,name,source_hash`；预检、预览、激活改调 `photo::read_stored_photo` / `stored_photo_path`，导入前用 `read_photo_file` 分类错误；`setup.rs` 的 `portrait_sha256` 来自 `read_photo_file` 的元数据。照片错误码到界面阻断码的映射集中为一处 `portrait_error()`，对外 `PORTRAIT_*` 阻断码不变。
4. **界面同步**：文件选择过滤改为 `jpg`/`jpeg`；`PORTRAIT_INVALID` 的两处前端文案由「20 MiB 的 PNG 或 JPG」改为「8 MiB 的 JPG」。不改命令面、权限表、proto 与交互流程。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| 方案 B：保留 PNG 与 20 MB，在 `nai-avatar-files` 增补 PNG 头校验与上限参数 | `photo` 同时服务照片草稿、迁移备份与工作区清理，放宽格式与上限会把这些路径一起放松（PNG 解析面、20 MB 缓冲）；且「内容寻址只是并行备份」让两套存储语义继续并存 |
| 维持两套校验，只把桌面校验函数挪进共享 crate | 桌面 `characters` 仍存一份字节、照片组件仍存一份，同一张图两份存储与两套哈希校验，漂移来源没有消除 |
| 把 `photo::inspect_jpeg` 下沉到桌面、存储只存字节 | 迁移备份与 `photo_draft` 仍按另一套规则验收同一目录，备份闭包与实际可激活的肖像可能不一致 |

## 代价与影响

- **PNG 肖像不再可导入**，上限从 20 MB 收到 8 MiB，并要求 JPEG 帧与尺寸（≤4096、≤16M 像素）合法。按「不向前兼容」不迁移旧数据：旧 `characters` 行若仍指向 `assets/characters/…`，预检报 `PORTRAIT_MISSING`，需重新导入一次。
- 导入一张肖像在桌面侧多一次 ≤8 MiB 的读取：桌面 `read_photo_file` 用于把拒绝原因映射为界面阻断码，存储侧 `import_asset` 独立再校验并落盘。两层各自守门，避免界面绕过策略；导入是低频手工动作，可接受。
- 肖像与 `avatar_photo_draft` 共享 `avatar-photos/` 内容寻址目录：同图自动去重。基础库的迁移备份清单只枚举草稿对象、不包含 `nai.db` 的 `characters` 表，因此备份闭包与之前一致，不会把肖像误算进草稿清单。
- 不处理「旧肖像库内容哈希与实际文件不一致」的自动修复：这类行原本就只报阻断码，行为不变。

## 未做（仍是候选）

- 试听 / 预览接 `stream_output::PreparedSession::play`（需同时改引擎、`nai-workbench-host` 与桌面命令面，单独一轮配真机证据）。
- 导入链路的进一步减读：如需把「桌面分类 + 存储落盘」合并为单次读取，可在存储层提供带类型的肖像导入错误，暂不为此扩大 `StoreError` 变体面。
