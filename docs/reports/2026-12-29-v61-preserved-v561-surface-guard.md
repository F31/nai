# 2026-12-29 V6.1 ADR 0211 保留面白名单守卫（方案 A 落地）

承接 [元门控重启报告 §11](2026-12-29-v61-meta-gate-restart.md) 与 [夜航工作台闭合第三批](2026-12-29-v61-night-ui-closure-batch3.md)。去版本化阶段 3 已完成全部对外稳定标识改名（38 条命令 0 个 `v561_` 前缀、proto 0 命中、桌面路径 0 命中），但按 ADR 0211 与工程档案 §7 合法保留的 `v561` 面仍有 **669 个**跟踪文件。本轮采纳方案 A（冻结保留清单），把它们固化为可执行白名单守卫，**不改动任何保留项本身、不改生产命令名/权限表/protobuf/34 ACC**。

## 1. 守卫设计（`scripts/check-workbench-architecture.mjs` 第 5 组判据）

| 常量 / 函数 | 作用 |
| --- | --- |
| `PRESERVED_V561_TREES` | ADR 0211 合法保留树与精确锚点：历史报告与 OpenSpec 追溯链、`tests/v561/` 判据域与夹具、`scripts/check-v561-*` / `assess-v561-*` 等真机举证脚本、`apps/workbench-engine/` 历史引擎与探针、`apps/public-output-keeper/`、`native/v561-shared-reader/`、`schemas/tests/v561-*`、SQLite 持久化实现 `adapters/storage-sqlite/src/v561.rs`、`adapters/audio-cpal/src/v561_clock.rs` 及跨 crate `V561*` 类型所在 crate |
| `V561_FREE_SURFACES` | 对外稳定契约面禁区：`apps/workbench-desktop/`、`schemas/workbench/`、`schemas/studio/` 不得出现任何 `v561` 路径 |
| `PRESERVED_V561_ANCHORS` | 6 个必须存在的保留锚点（数据根实现、判据 `registry.yaml`、真机注册表脚本、历史引擎入口等），防止误删或误改名 |
| `preservedSurfaceErrors({trackedPaths, exists})` | 纯函数判据：锚点缺失报错；`v561` 路径进入稳定契约面报错；白名单外新增 `v561` 路径报错 |
| `checkRepository` 接入 | 通过 `git ls-files -z` 读取跟踪路径并汇总 `counts.preservedV561`；git 不可用时显式报错而非静默跳过 |

`tests/v561/workbench-architecture.test.cjs` 新增合成夹具单测，覆盖合法保留路径通过、稳定契约面侵入、白名单外新增、锚点误删四类情形。

## 2. 验证读数

| 检查 | 结果 |
| --- | --- |
| `node scripts/check-workbench-architecture.mjs` | 通过（38/38/38/37，**669 个 v561 保留项白名单检查完成**） |
| `node --test tests/v561/workbench-architecture.test.cjs` | **12/12**（含新增保留面单测） |
| `node --test tests/contracts/*.test.mjs tests/platform/platform-matrix.test.mjs` | **306/306** |
| `NAI_CONTRACT_PYTHON=… node --test "tests/v561/*.test.mjs" "tests/v561/*.test.cjs"` | **97/97，0 skip**（较第三批 +1） |
| `corepack pnpm --config.engine-strict=false spec:validate` | **207 passed / 0 failed** |
| `cargo xtask check --secrets` / `node scripts/check-v561-registry.mjs` / `git diff --check` | 4011 文件 0 命中 / 34 ACC 未改 / 0 差异错误 |
| 双平台 CI（run `52533008171`，head `b3b4384`） | ubuntu-24.04 与 windows-latest 各 24 步全 `success`，`BAD []`，含 step 12 `Workbench engineering scope`（架构守卫第 5 组判据在双平台执行） |

## 3. 边界与后续
- 保留面只冻结、不扩张；将来若要做方案 B（分期重命名历史引擎模块与 `V561*` 类型），须先修订 ADR 0211 与本白名单，再同步 SQLite 序列化兼容、跨 crate 接口与真机脚本路径。
- P4 故事段落推理模型 1024 输出上限阻塞、31 项 ACC 真机点验与实施包归档仍在原优先级队列中，需操作员授权/在场，本轮未触碰。
