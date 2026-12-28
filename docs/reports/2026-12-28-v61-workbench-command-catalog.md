# 2026-12-28 V6.1 工作台命令单一目录（去版本化规划阶段 2）

按 [夜航工作台命名去版本化与架构重构规划](../architecture/studio-deversioning-and-modularity-plan.md) 与 [ADR 0211](../adr/0211-workbench-command-catalog-and-stable-identifiers.md)，执行**阶段 2（命令面单一真源）**：建立 `schemas/workbench/commands.json` 作为命令唯一目录，`build.rs` 从目录派生 manifest，权限 TOML 由脚本从目录渲染，架构守卫改为以目录为基准校验注册／清单／授权／UI 入口。**零行为变化**，不加新命令、不改参数／返回／权限语义、不改 proto／34 ACC／`tests/v561/registry.yaml`。

## 1. 本轮结果

- 新增 `schemas/workbench/commands.json`（schema_version 1）：`cargo_target`（`nai-v561-voice-workbench`）、`source`、`permissions`（3 组手工权限 + 1 组 Tauri 自动权限 `allow-v561-video-catalog`，手工组含 identifier/description）与 `commands`（38 条，按 `invoke_handler` 顺序：name、domain、permission、ui 入口文件列表）。`v561_live_config` 无 UI 直接调用，`ui` 为空数组。
- 新增 `scripts/workbench-commands.mjs`（约 150 行）：`loadCatalog`／`validateCatalog`（重复命令、悬空权限、空手工权限组、自动权限必须 `allow-<命令>` 且对应唯一命令）／`catalogCommands`／`manualPermissionBlocks`／`renderPermissionsToml`／`permissionsDrift`；CLI `--check` 校验漂移、`--write` 渲染 `apps/workbench-desktop/permissions/v561-voice.toml`。
- `apps/workbench-desktop/build.rs`：删除 38 条硬编码命令数组，改为构建期读取 `../../schemas/workbench/commands.json`（`serde_json` 加入 `[build-dependencies]`，桌面 `Cargo.lock` 无需变更）、断言 schema_version=1／非空／无重复，再以 `AppManifest::new().commands(manifest_commands)` 派生 manifest；新增该文件的 `rerun-if-changed`。
- `scripts/check-workbench-architecture.mjs`：改为以目录为基准——`commandCatalogErrors`（已注册未登记、已登记未注册、未授权、授权目录外、UI 调用目录外）、`uiDeclarationErrors`（每条命令声明的 UI 入口与实际调用文件逐一相符）、`buildManifestWiringErrors`（build.rs 必须读目录、必须 rerun-if-changed、禁止硬编码数组、必须有变量派生调用）、`permissionsDrift` 接入；`checkRepository` 输出改为「命令目录 38 条（注册 38 / manifest 38 / 授权 38 / 前端字面量 37）」。
- `tests/v561/workbench-architecture.test.cjs`：6 → 10 项（新增目录拒绝方向、UI 入口声明一致、权限 TOML 渲染与漂移、build.rs 接线与硬编码拒绝；并导出 `validateCatalog`）。
- `tests/v561/voice-desktop-boundary.test.cjs`：manifest 断言由「build.rs 含命令字面量」改为「build.rs 读取目录且不得硬编码 + 注册集合等于目录」。
- `apps/workbench-desktop/permissions/v561-voice.toml`：由 `node scripts/workbench-commands.mjs --write` 重新渲染（仅组内命令顺序按目录排列，授予集合不变：31 + 2 + 4 条手工 + 1 条自动）。
- 门控登记：`xtask/src/lib.rs` 的 `workbench_checks` 在 `workbench-frontend.mjs` 之后增加 `scripts/workbench-commands.mjs --check`；`tests/contracts/workbench-ci.test.mjs` 同步断言该脚本被 profile 调用。
- 文档：新增 ADR 0211（命令单一目录 + 稳定标识命名标准 + 合法保留的历史/基线标识 + 无兼容双名原则），阶段 3 的 `nai.studio.<domain>.v1`／`nai-workbench.exe` 等映射由该 ADR 定稿。

## 2. 执行条件与命令

- 仓库 `/e/projects/nai`，基线 `e402694`；Node v22.23.4、Rust 1.96.0、WebView2 `Edg/159.0.4402.78`。
- 关键命令（门控脚本 `target-windows/tmp/s2-gates-a.sh`，日志 `target-windows/tmp/s2-gates-a.log`）：
  - `node scripts/workbench-commands.mjs --check`（漂移检查）/ `--write`（从目录渲染权限）
  - `node scripts/check-workbench-architecture.mjs`
  - `node --test tests/v561/workbench-architecture.test.cjs` / `tests/v561/*.test.cjs`（`NAI_CONTRACT_PYTHON` 指向本机 Python 3.13.12）
  - 桌面串行测试、桌面 clippy、桌面 `cargo build --bin nai-v561-voice-workbench`（`cargo test … -- --test-threads=1`）
  - `node scripts/check-v561-pages.mjs --host both --exe target-windows/build/debug/nai-v561-voice-workbench.exe --out target-windows/tmp/s2-pages-both`
  - `node scripts/check-v561-viewports.mjs --host both --exe … --out target-windows/tmp/s2-viewports`

## 3. 逐项改动

### 3.1 目录 → manifest → 权限 → 守卫

- 单一真源链路：`schemas/workbench/commands.json` → `build.rs`（manifest + ACL 生成）与 `scripts/workbench-commands.mjs`（`permissions/v561-voice.toml` 手工块）；`scripts/check-workbench-architecture.mjs` 以目录核对 `invoke_handler`、manifest 派生、权限授予并集与前端字面量，任何一处删除命令或新增未登记命令都会同时报出。
- `build.rs` 的 `AppManifest::commands` 签名要求 `&'static [&'static str]`；构建脚本在编译期把目录字符串泄漏为静态借用（构建脚本进程生命周期即编译生命周期），避免再抄一份清单。
- 架构守卫的 UI 入口路径口径统一为相对 `apps/workbench-desktop`（如 `ui/night/session.tsx`），与目录一致。

### 3.2 测试与拒绝方向

- 目录拒绝方向：重复命令、悬空权限、手工权限无命令、自动权限标识不符（`allow-other` 对应命令 `b`）、已注册未登记、目录外授权、目录外 UI 调用。
- UI 入口一致：声明遗漏实际调用文件、声明多出未调用文件均报错。
- build.rs 接线：读取路径缺失、`rerun-if-changed` 缺失、硬编码 `AppManifest::new().commands(&[…])` 均报错。
- 权限渲染：`allow-a` 块只渲染手工组、不含自动权限；真实仓库 `permissionsDrift == []`。

## 4. 读数

| 检查 | 结果 |
| --- | --- |
| **新增文件** | `schemas/workbench/commands.json`、`scripts/workbench-commands.mjs`、`docs/adr/0211-…md`、本报告（4 新） |
| **修改文件** | `apps/workbench-desktop/build.rs`、`apps/workbench-desktop/Cargo.toml`、`apps/workbench-desktop/permissions/v561-voice.toml`、`scripts/check-workbench-architecture.mjs`、`tests/v561/workbench-architecture.test.cjs`、`tests/v561/voice-desktop-boundary.test.cjs`、`xtask/src/lib.rs`、`tests/contracts/workbench-ci.test.mjs`（8 修改） |
| `node scripts/check-workbench-architecture.mjs` | 通过：命令目录 38 条（注册 38 / manifest 38 / 授权 38 / 前端字面量 37） |
| `node scripts/workbench-commands.mjs --check` | 通过：38 条命令、4 组权限、权限 TOML 无漂移 |
| `tests/v561/workbench-architecture.test.cjs` | **10/10**（较上轮 6 +4） |
| `node --test tests/v561/*.test.cjs` | **70 passed / 0 failed / 0 skipped** |
| 桌面串行 Rust 单测 | **172 passed / 0 failed / 6 ignored**（22.16s） |
| 桌面 clippy `--all-targets -- -D warnings` | 通过 |
| 桌面 `cargo build --bin nai-v561-voice-workbench` | 通过（1m 00s） |
| host `cargo test -p nai-workbench-host --lib` | 21 passed / 0 failed |
| `cargo xtask schema --check` | 35 capabilities（3 frozen, 32 draft）/ 327 protobuf messages，无漂移 |
| `cargo xtask check --secrets` | **3965 文件 0 诊断**（上轮 3,961 + 本轮 4 新：ADR 0211、命令目录、目录脚本、本报告） |
| `openspec validate --all --strict --no-interactive` | 206 passed / 0 failed |
| `node scripts/check-v561-registry.mjs` | 34 ACC：2 passed / 1 blocked / 31 pending（未改） |
| `node scripts/workbench-frontend.mjs` | 通过（产物 `v561-voice-CyGKbdtN.js` 466.22 kB / `v561-voice-CT3tAG2A.css` 41.20 kB 同前） |
| `node scripts/frontend-gate.mjs` | 4 步全过 |
| `cargo xtask check-deps` | 18 workspace packages 通过 |
| `cargo test -p nai-xtask --lib` | 62 passed / 0 failed |
| storage `migration` / `v561 -- --skip rejects_symlink_escape_when_parent_exists` | 21/0、15/0（本机无 symlink 特权项仍跳过，断言未放宽） |
| 双宿主走查 `check-v561-pages.mjs --host both` | **32/32 clean**（`s2-pages-both`；说明：首次双宿主同跑时 WebView2 的 policy trial 报 `CDP timeout: Runtime.evaluate`、persona trial 报 `Illegal invocation`，单跑 webview2 16/16 clean（`s2-pages-wv`）后重跑双宿主 32/32 clean，判为 WebView2 CDP 瞬态、未改运行代码，如实记录） |
| 双宿主视口 `check-v561-viewports.mjs --host both` | **36/36 通过**（`s2-viewports`，`bad 0`，偏移/越界/遮挡/异常 0） |

## 5. 与规划的对应及差异

- 规划 §5 阶段 2：目录（命令名/域/权限/Cargo 目标/UI 入口）已建；`build.rs` manifest 由目录派生；权限 TOML 由脚本渲染并接入 `--check`；守卫与单测以目录为基准，删除一条命令时目录/注册/权限/UI 四处同时被点名（单测覆盖拒绝方向）。验收满足：现有 38 条命令全部在目录，不加新命令、不改行为。
- 差异：① 桌面 `[build-dependencies]` 新增 `serde_json = "=1.0.151"`（生成锁文件无变化，已是依赖图一部分）；② `build.rs` 以 `String::leak` 把目录字符串变为 `'static` 以匹配 tauri-build API（构建脚本限定）；③ 权限文件命令顺序按目录顺序归一（授予集合不变）；④ 守卫的「UI 入口口径」为相对桌面应用的路径；⑤ `v561_live_config` 目录 `ui` 为空（前端无直接字面量），其余 37 条与 UI 字面量集合一一对应。
- 阶段 3（契约/命令/进程/界面去版本化）**未启动**：按规划需先建 OpenSpec change `refactor-studio-stable-identifiers`，再按 ADR 0211 分三个可独立回滚提交（契约 → 后端与命令 → 进程与界面），不在本轮混做；阶段 4–6 依赖阶段 3 完成后的标识基线。

## 6. 验证门控读数

见 §4 表（本轮未整跑本机 `cargo xtask check --profile workbench`：`nai-foundation-sqlite` 的 symlink 特权测试本机仍 `Os error 1314`，其余组成项已分别通过，以 CI 双平台同参结果为准）。

## 7. 提交与 CI

- 功能提交：`497179b`（`refactor(workbench): make command catalog the single source`，15 文件 +894 −79；40 位 `497179b7c1f24b2e1d979d75170aaa945e8c08e3`）已推送 `e402694..497179b`。
- CI：run `52295511125` 双平台 `completed/success`（created `2026-12-28T12:31:25Z`，updated `13:05:55Z`；Ubuntu `12:31:29Z→12:40:38Z`、Windows `12:31:29Z→13:05:54Z`），两个 job 各 22 步 `BAD []`，step 12「Workbench engineering scope」（含 `workbench-commands.mjs --check` 与架构守卫）双平台 success（Ubuntu `12:32:41Z→12:39:26Z`、Windows `12:33:28Z→12:53:50Z`）；稀疏观测 `12:35:24/12:39:30/12:43:33/12:47:35/12:51:39/12:55:42/12:59:45/13:03:48Z` 均为 in_progress、`13:07:51Z` completed/success（`target-windows/tmp/s2-ci-poll.log`、`s2-jobs.json`）。
