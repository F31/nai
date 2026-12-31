# V6.1 清理第二批：插件 SDK、2D 渲染演练包与 personal_policy 全组

日期：2026-12-31　·　范围：`plugins/avatar-2d`、`crates/nai-plugin-sdk`、`crates/nai-contracts`、`crates/nai-live`、`crates/nai-runtime-core`、`adapters/storage-sqlite`、`schemas/`、`scripts/`、`tests/`、`xtask`、`Cargo.toml` 与两处锁文件
决策：[ADR 0218](../adr/0218-retire-plugin-sdk-avatar-2d-and-personal-policy.md)　·　前序：[清理第一批](2026-12-31-v61-cleanup-batch-one.md)（提交 `43c3157`）

## 1. 删了什么

| 面 | 删除内容 | 行数 | 判据（为什么死） |
|---|---|---|---|
| 插件 SDK crate | 整个 `crates/nai-plugin-sdk`（`connector`/`frame`/`handshake`/`model`/`plugin`/`lib` + `tests/model.rs` + `Cargo.toml`） | 2,128 | 唯一 Rust 依赖方 `nai-avatar-2d` 同批删除；桌面壳在第一批已摘掉对它的依赖；`plugins/platform-*`、`nai-plugin-hosts` 早已不存在；`CAPABILITY_IDS` 真源在 `nai-contracts` |
| 2D 渲染演练包 | 整个 `plugins/avatar-2d`（`lib.rs`/`package_builder.rs`/`tests/render.rs`/`Cargo.toml`） | 1,346 | 手工三层 RGBA 素材 + RMS 音量口型的 W06 演练件，不从照片生成素材、无生产 worker、无外部依赖方；直播画面走 `avatar/stream.rs` + FlashHead Lite |
| `personal_policy` 全组 | `nai-live::personal_policy`（191）、`nai-runtime-core::personal_policy_migration`（181）、`storage-sqlite` 迁移测试（123）、两份 schema（34）、迁移 SQL（10）、两条契约测试（24）、TS 生成物（26）、`test-reachability` 与 `xtask` 清单条目 | 约 620 | 无宿主命令、界面或会话路径调用；V6.1 互动面走导演/剧本/人工接管，不需要 V4.x 偏好模型 |
| 插件/2D 契约 schema | `plugin/{manifest,model,avatar,ui}.schema.json`、`config/avatar-2d.schema.json`；对应 5 份 TS 生成物；`index.ts` 5 行导出 | 81 + 259 | 唯一 Rust 消费者是上面两个被删包；`plugin/ui` 也只有 Ajv 清单指向它 |
| 文档与锁文件 | `docs/avatar-2d.md`、根/桌面 `Cargo.lock` 中失效条目 | 71 | 指向退役包；锁文件随依赖图重生成 |

**迁移而非删除**：`crates/nai-contracts/src/platform_unavailable.rs`（47 行）承接 `UnavailableReason`（5 变体封闭集 + `ALL` + `label()`），`scripts/platform/matrix.mjs` 的 `CONNECTOR_PATH` 改指该文件，平台矩阵仍从源码派生理由码；`schemas/platform-matrix/platforms.json` 去掉只有插件文件作证的 `render-drill-backend` 能力（12→11）。

守卫与测试同步：`xtask --suite kernel` 改为 `nai-kernel + nai-contracts`、`--suite hosts` 改为 `nai-workbench-host`；`gate-coverage.test.mjs` 的两个注入样例换仍存在的包名；`step-overlap.test.mjs` 的 `hosts` 断言改为单包；`schema.test.mjs` 的 Rust 嵌入清单 9→3 份、插件/2D/偏好夹具删除、合成注入样例改用 `model-migration-backup` 与 `preparation`；`validation.mjs` 去掉五项校验源与 `validateSemantic('model')` 分支。`xtask/src/deps.rs` 的分层规则与合成夹具保留（规则自测，夹具名不代表在库包）。

## 2. 读数

| 项 | 读数 |
|---|---|
| 提交 | `efbbfc2`（清理，57 文件 **+79/−4,604**，净 −4,525）与 `8a4e62f`（文档 5 文件 **+93/−2**） |
| workspace / 依赖边界 | **20 → 18 包**；`cargo xtask check-deps` 输出 `dependency boundaries passed: 18 workspace packages` |
| 架构守卫 / 自测 | 通过（命令目录 38 条；历史路径 490 条）；**17/17** |
| 契约 node 套件 / 平台矩阵 | **273/273** / **23/23**（合计 **296/296**；较上批 306 少 10，为删除的两条 `personal_*` 契约测试用例）；`schema.test.mjs` **28/28** |
| 平台矩阵能力条目 | **12 → 11**（去掉 `render-drill-backend`），3 种状态与理由码派生仍通过 |
| `nai-contracts --lib` / `nai-live` / `nai-runtime-core --lib` | **18/0** / **3/0** / **78/0** |
| 引擎库 `--lib` | **133 passed / 2 failed / 7 ignored**（与上批一致；2 项 `native_*` 缺 `NAI_AVATAR_PYTHON` 的既有边界） |
| `nai-foundation-sqlite` `--lib` | **212 passed / 1 failed**（`rejects_symlink_escape_when_parent_exists` 需创建符号链接权限，既有环境边界；本批删除的迁移测试模块已不再计入） |
| 桌面 `--bins` | **78 passed / 0 failed / 6 ignored** |
| `xtask --lib` | **64/0** |
| 34 ACC `check-acceptance-registry` | **3 passed / 1 blocked / 30 pending**（未改） |
| OpenSpec | **207 passed / 0 failed** |
| 凭据扫描 | **3,969 文件 0 诊断** |
| clippy / rustfmt | `--workspace --all-targets -D warnings` **0**、桌面 `-D warnings` **0**；改动 Rust 文件 `rustfmt --edition 2024 --check` 通过 |
| 前端门控 | `scripts/frontend-gate.mjs` 通过；`scripts/workbench-frontend.mjs` 构建通过 |

**未运行**（不宣称）：`cargo xtask test --suite contracts` 与 `cargo xtask schema --check`（本机无 protoc 3.21.12，环境边界；生成物清单由 node `schema.test.mjs` 双向核对）；验收 Python 套件、`p3-*` 真机、数字人端到端；CI 结果未观测。

## 3. 副作用与遗留

- 平台矩阵校验的理由码真源从 `nai-plugin-sdk::connector` 换到 `nai-contracts::platform_unavailable`，路径与注释在 `scripts/platform/matrix.mjs`、`platforms.json`、`platforms.schema.json`、`docs/platform-matrix.md` 四处同步。
- `nai-live` 只剩 `review.rs`（`nai-contracts` + `serde_json`），不再依赖 `serde`/`jsonschema`；`storage-sqlite` 不再编译迁移测试模块。
- 桌面 `Cargo.lock` 清掉了第一批遗留的 `nai-avatar-2d`/`nai-plugin-sdk` 空条目与 `nai-live` 的 `jsonschema`/`serde` 依赖行。
- 本批仅做「无消费者组件的退役」；`worker_python` 探测、肖像导入收敛到 `nai-avatar-files`、试听/预览接 `PreparedSession::play` 三项属于在用功能向新抽象的迁移，仍未开始。
- 本机缺 protoc 导致的 xtask 两项门控未跑与前几轮一致，不是本轮引入。
