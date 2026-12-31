# ADR 0218：退役插件 SDK、2D 渲染演练包与 personal_policy 全组

日期：2026-12-31　·　状态：Accepted（即日实施）
依据：[V6.1 完整设计方案](../nai-V6.1-Harness自主直播智能体与数字人平台完整设计方案.md) §1.2、§11.1、§12，[ADR 0213](0213-rust-first-cleanup-and-port-inversion.md)，[ADR 0217](0217-retire-clip-preview-and-character-chain.md)，[Rust 优先模块化重构规划](../architecture/rust-first-modular-refactor-plan.md)，[清理第二批报告](../reports/2026-12-31-v61-cleanup-batch-two.md)

## 场景与上下文

清理第一批删掉了旧 clip 预览栈、2D character 链与 10 条无引用依赖后，仓库里还剩三组没有生产消费者的东西。逐条核对数字人方案后确认它们都不在「照片 → 数字人直播」路径上，也没有被新代码替代为必须保留的抽象：

- **`plugins/avatar-2d`（`nai-avatar-2d`）**：它是 W06 的 2D 演练渲染器——接收手工拆分好的三层 RGBA 素材，按 PCM 样本窗口 RMS 做音量插值嘴型。它不从照片生成素材、不是音素级口型、没有生产 worker，桌面与引擎都不再依赖它；直播画面走 `avatar/stream.rs` + FlashHead Lite，内置静态 2D 贴图在 `nai-media-core::public_avatar`。V4.9 写实主线也明确写明「基础三层开嘴组包不再作为前置里程碑」。
- **`crates/nai-plugin-sdk`（`nai-plugin-sdk`）**：唯一 Rust 依赖方是 `nai-avatar-2d`（第一批已从桌面壳摘掉）。桌面壳的插件宿主、`plugins/platform-unavailable` 与 `nai-plugin-hosts` 均已在此前的重构中退役；`CAPABILITY_IDS` 的真实来源是 `nai-contracts` 的生成文件而非本包。它剩下的对外作用只有两个：插件 manifest/model/avatar/UI 四份 schema 的 Rust 嵌入点，以及 `connector.rs` 里 `UnavailableReason::label()` 被 `scripts/platform/matrix.mjs` 当作文本来源派生平台矩阵理由码。前者随本批一并退役；后者迁入 `nai-contracts` 即可，不构成保留 1,800 余行 SDK 的理由。
- **`personal_policy` 全组**：`nai-live::personal_policy`（互动偏好：`interaction_mode`、`answer_trigger`、`knowledge_scope`、`sampling_percent`）与 `nai-runtime-core::personal_policy_migration`（v2→v3 迁移日志恢复）在 `adapters/storage-sqlite` 里只有迁移测试与 `nai_live::review` 的 re-export 读者，没有任何宿主命令、界面或会话路径调用它；V6.1 的互动面走导演/剧本/人工接管，不需要这套 V4.x 偏好模型。

## 决策

1. **删除 `plugins/avatar-2d` 与 `crates/nai-plugin-sdk`**：两个工作区成员整体移除（`plugins/` 目录随之消失），根 `Cargo.toml` 的 `members`/`default-members`/`[workspace.dependencies]` 去掉对应条目，重生成根与桌面两处 `Cargo.lock`（桌面锁文件里留存的旧依赖条目一并消失）。
2. **`UnavailableReason` 迁入 `nai-contracts`**：新建 `crates/nai-contracts/src/platform_unavailable.rs`，保留原枚举（5 个变体，封闭集）、`ALL` 常量与 `label()` 的 match 臂形状，并在 `lib.rs` 导出；`scripts/platform/matrix.mjs` 的 `CONNECTOR_PATH` 改指新文件，平台矩阵仍从源码派生理由码、不另立常量表。`schemas/platform-matrix/platforms.json` 与 `platforms.schema.json`、`docs/platform-matrix.md` 同步改述来源。
3. **平台矩阵去掉 `render-drill-backend` 能力**：该条目的 `source_files` 只有被删的两个插件文件，能力本身随 2D 演练包退役（能力条目 12→11）。
4. **删除插件契约 schema 与生成物**：`schemas/plugin/{manifest,model,avatar,ui}.schema.json` 与 `schemas/config/avatar-2d.schema.json`；`scripts/contracts/validation.mjs` 的 `AJV_SOURCES`/`TS_GENERATED_SOURCES` 去掉五项，`validateSemantic` 的 `model` 分支同去；`packages/contracts-ts/src/generated` 删对应五个 `.ts` 与 `index.ts` 的导出行。
5. **`personal_policy` 成组退役**：删 `crates/nai-live/src/personal_policy.rs`（`nai-live` 只余 `review` 模块，并把不再使用的 `serde`/`jsonschema` 依赖摘掉）、`crates/nai-runtime-core/src/personal_policy_migration.rs`、`adapters/storage-sqlite/src/tests/personal_policy_migration_tests.rs`；删 `schemas/config/personal-live-policy.schema.json`、`schemas/config/personal-policy-migration-journal.schema.json`、`schemas/storage/personal-policy-v2-to-v3.sql`；删两条契约测试与 `scripts/contracts/test-reachability.mjs`、`xtask/src/lib.rs` 工作台套件清单里的对应条目；TS 生成物与 `index.ts` 导出同步删除。
6. **套件与测试同步**：`xtask test --suite kernel` 由 `nai-kernel + nai-plugin-sdk` 改为 `nai-kernel + nai-contracts`，`--suite hosts` 由 `nai-workbench-host + nai-plugin-sdk` 改为 `nai-workbench-host`；`tests/contracts/gate-coverage.test.mjs` 的注入样例改成仍存在的包名，`tests/contracts/step-overlap.test.mjs` 的 `hosts` 包集断言改为单包；`tests/contracts/schema.test.mjs` 的 Rust 嵌入集由 9 份收窄为 3 份（`model-migration-backup`、`preparation`、`publication`），插件/2D/偏好相关夹具与断言删除，合成注入样例改用 `model-migration-backup` 与 `preparation`。`xtask/src/deps.rs` 的分层规则与合成夹具保留（它测试的是规则本身，夹具名不代表仓库仍有这些包）。
7. **文档同步**：删 `docs/avatar-2d.md`，`docs/engineering.md`、`docs/media.md`、`docs/development-plan.md` 中指向它的链接与「可执行」表述改为退役说明；`crates/nai-kernel/src/lib.rs` 的能力名校验归属注释改指 `nai-contracts`。

## 后果

- 删 4,605 行、增 80 行（58 文件，净 −4,525）。workspace 成员 **20 → 18**，`cargo xtask check-deps` 输出 `dependency boundaries passed: 18 workspace packages`。
- 平台矩阵校验链路保持「单一真源」形状：理由码仍由 Rust 源码 `label()` 派生，只是真源从 `nai-plugin-sdk` 换到 `nai-contracts`；矩阵去掉 `render-drill-backend` 后能力条目为 11 项，node 平台测试 23/23。
- 契约 node 套件 273/273 + 平台矩阵 23/23 = **296/296**（较上批 306 少 10 项，差额即随两条 `personal_*` 契约测试文件删除的用例）；`schema.test.mjs` 28/28。
- `nai-contracts --lib` 18/0、`nai-live` 3/0、`nai-runtime-core --lib` 78/0、`xtask --lib` 64/0；引擎库 133/2/7、`nai-foundation-sqlite` 212/1（2 项 `native_*` 缺 `NAI_AVATAR_PYTHON`、symlink 用例缺创建权限，均为既有环境边界）、桌面 `--bins` 78/0/6 均不变。
- 架构守卫通过 + 自测 17/17（命令面仍 38 条，历史路径 490 条）；34 ACC 保持 3/1/30；OpenSpec 207/0；凭据扫描 3,969 文件 0 诊断；`clippy --workspace --all-targets -D warnings` 与桌面 clippy 均 0；前端门控通过。
- **未改**：proto 与生成绑定、命令面、权限表、前端、操作员配置、旧根 `nai.db`、历史面；`docs/adr/0213` 等历史记录保持原文。
- **未做（仍是候选）**：肖像/素材导入收敛到 `nai-avatar-files`、`worker_python` 探测对齐 `BackendSpec`、试听/预览接 `stream_output::PreparedSession::play`。它们是把仍在使用中的功能迁到新抽象，不是删无消费者代码，留待单独一轮带真机证据推进。

## 备选

- **保留 `nai-plugin-sdk` 作为「未来插件扩展点」**：V6.1 落地路径上没有任何插件消费者，V4.9 也取消了 2D 组包前置；保留 1,800 行无人调用的 SDK 只会让 manifest/model 冻结在退役 schema 上。将来若重启插件体系，应按当时的 contracts 与宿主隔离重新设计并重建接缝，而不是复用这份没有调用方的实现。
- **保留 `plugins/avatar-2d` 作低端无 GPU 兜底**：现状既不能从照片生成素材，也没有音素级口型与生产 worker；若确有离线兜底需求，应单独立项做「照片自动拆层 + 音素口型」，不应以当前形态保留。
- **把 `personal_policy` 留作「迁移数据兼容」**：`adapters/storage-sqlite` 的生产代码没有调用迁移恢复的入口，schema 与测试是该链仅存的引用；历史数据库里的旧字段不会因删除解析器而损坏（存储不读取即不存在兼容问题）。若未来需要 V4.x 偏好迁移，按新模型重新定义即可。
