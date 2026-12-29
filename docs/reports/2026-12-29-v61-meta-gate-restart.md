# V6.1 元门控重启：现状盘点与第一切片（2026-12-29）

去版本化阶段 6 收尾时遗留的唯一后续项是 `scripts/contracts/*` 历史元门控表重启。本轮先做全量盘点，再按依赖顺序推进：**内容层漂移 → 命令面闭世界 → 其余表族**。本报告记录盘点口径、已落地的两个切片与剩余部分的优先级；未完成部分不宣称完成。

## 1. 现状盘点（重启前基线）

`tests/contracts/` 共 23 个 `.test.mjs`，其中只有 5 个被 `cargo xtask check --profile workbench`（`xtask/src/lib.rs::workbench_checks`）执行，`workbench-source.test.mjs` 另由 `xtask test --suite contracts` 执行。其余 17 个套件**不在任何门控内**，且随 `portable/full/ci` 三 profile 退役（`xtask/src/lib.rs` 的 `workbench_checks` 取代 `engineering_checks`，原编排归档在 `tests/legacy/v311/engineering-profile.rs.txt`）出现漂移：

| 套件 | 测试数 | 重启前 通过/失败 | 主要漂移根因 |
| --- | --- | --- | --- |
| `doc-links` | 22 | 21 / 1 | `docs/agents-history.md` 迁出根目录后 89 条链接仍按仓库根写；6 处旧路径/锚点；未定义引用台账缺 18 条 |
| `archived-proposal` | 3 | 2 / 1 | 3 份 V5.2/V5.6.1 早期归档缺 `## Why` / `## What Changes` 且未入台账 |
| `spec-merge` | 5 | 4 / 1 | 4 个 V5.6.1 试验能力有归档 delta 无主规格，判据无缺口台账 |
| `xtask-commands` | 18 | 9 / 9 | 命令表仍是旧 host；`gateRegions` 只认 `fn engineering_checks` 与块体 arm；派发解析不识别行内 or-pattern |
| `workflow` | 14 | 6 / 8 | `WORKFLOW_STEPS` 仍是 21 步旧 workflow（现 24 步，步骤名与结构已变） |
| `step-config` | 16 | 11 / 5 | 依赖 `WORKFLOW_STEPS` 与旧锚点 |
| `step-target` | 16 | 12 / 4 | 同上 + 注入锚点 `check --profile full` |
| `step-overlap` | 12 | 4 / 8 | 依赖旧 `engineering_checks` 区域与旧套件集 |
| `tier-payment` | 22 | 17 / 5 | 依赖旧 `engineering_checks` 区域与旧驱动表 |
| `workflow-triggers` | 15 | 13 / 2 | 正交性用例级联于其它判据的旧基线 |
| `gate-coverage` | 34 | 17 / 17 | `TEST_SUITES` 9 个旧 suite（现 4 个）、旧 `--workspace` 覆盖模型、预构建配方块已不存在 |
| `npm-scripts` | 34 | 29 / 5 | 处置表仍含已删脚本（`test:ui`、`check:frontend` 等），缺新脚本（`check:workbench-frontend`、`check:v561-registry`） |
| `schema` | 39 | 28 / 11 | OpenAPI 文档集/job surface/配置 key 声明漂移；扫描域渗入 `target-windows/tool-cache`（`EACCES`） |

其余 10 个套件（`avatar-worker-steps`/`descriptor`/`foundation`/`pending-registration`/`personal-*`/`preparation`/`publication`/`workbench-ci`/`workbench-source`）基线全绿，共 39 项。

合计基线：**77 项失败 / 13 个套件**（不是此前记录的「`npm-scripts` 5 失败」——那只覆盖了一个文件）。

另有一个口径缺口：`tests/v561/*.test.cjs`（27 个文件、71 项）不在元门控域内（`TEST_EXTENSIONS = ['.test.mjs']`），它们由人工命令运行而非任何门控步骤；重启后要么纳入站点/扩展名闭世界，要么在台账中具名说明。

## 2. 方案选择

| 方案 | 做法 | 代价 | 判断 |
| --- | --- | --- | --- |
| **A. 原地重锚定（采用）** | 保留 13 套判据的机制与测试骨架，把注册表与注入锚点从退役的 `portable/full/ci` 体系重锚到当前 `workbench_checks` + `.github/workflows/foundation.yml` + 4 个 suite | 逐套更新表与夹具；判据的闭世界保护完整保留 | 判据本身是已审计的资产，重写会丢语义；一并保留「台账不是豁免」等规则 |
| B. 整体归档、只保留现行 5 个 workbench 契约测试 | 把 17 个套件移入 `tests/legacy`，另写轻量守卫 | 实现快；但脚本/步/覆盖/可达性四层闭世界全部失守，新脚本或新步骤静默消失 | 不采用；作为退路记录 |

A 的执行顺序按依赖图：**内容层 → 命令面（`xtask-commands`）→ 步表（`workflow-steps`）→ 派生判据（`step-config`/`step-target`/`step-overlap`/`tier-payment`/`workflow-triggers`）→ 覆盖与可达性（`gate-coverage`/`test-reachability`）→ 脚本面（`npm-scripts`）→ `schema` 声明面**。全部转绿后再把这批 `tests/contracts/*.test.mjs` 接入 `workbench_checks`（并补 `TEST_REGISTRATION_SITES` 站点），使元门控自身进入 CI 门控。

## 3. 本轮已落地

### 3.1 内容层漂移（提交 `188c169`）

- `doc-links`：重写 `docs/agents-history.md` 中 89 条仓库根相对链接为相对 `docs/` 的正确路径；修正 6 处断链与不允许的锚点（`docs/development-plan.md`、`docs/nai-V6.1-…md`、`docs/数字人直播工作台-V6.0完整设计方案.md`、`docs/reports/2026-10-19-r1-native-desktop-shell.md`、`docs/reports/2026-12-05-v60-live-social-ingress.md`，以及 3 份归档 proposal 的相对深度）；`tests/undefined-references.yaml` 补 18 条 V4.3+ 设计文档参考文献认领（全部 `citation`，与各文档清单逐条对账）。
- `archived-proposal`：`PROPOSAL_EXCEPTIONS` 补 3 条（`2026-10-29-v52-primary-inventory`、`2026-11-11-v561-future-buffer-admission`、`2026-11-11-v561-tts-preparation-warmup`，均缺 `why` + `what`），理由为不改写已发布历史记录。
- `spec-merge`：新增 `MAIN_SPEC_GAPS` 缺口台账（`audio-condition-reuse` 2 条、`denoise-operator-trace` 1 条、`future-buffer-admission` 3 条——proposal 明确 Rejected 不作为主规格、`gemm-autotune` 2 条）并在 `specMergeErrors` 实现双向对账：条数与重放集不符、来源 change 不符、主规格出现后台账未清、指向无归档增量的能力，均具名报错；新增可证伪性单测（台账条目为 1）。

### 3.2 命令面闭世界（提交 `2d7ffc3`）

- `xtask-commands.mjs`：`COMMAND_KINDS` 增 `retired`（必须携带在宿主中逐字存在的退役标记 `LEGACY_PROFILE_RETIRED`，且不得携带门控凭据或 standalone 成因；退役签名豁免 usage 对账）；`STANDALONE_REASONS` 去掉已不成立的 `superseded-by-workspace-run`（本机门控不再跑 `--workspace`），余 `requires-compiled-artifact`、`deliberate-on-demand`；命令表按 `xtask/src/lib.rs` 现有 19 条签名重建；`gateRegions` 改定位 `fn workbench_checks` 与表达式体 profile arm；派发解析支持数组元素内行内 or-pattern（`["check","--profile","portable" | "windows-local" | "full"]`）。
- `xtask-commands.test.mjs` 夹具锚点同步到当前宿主文本。

### 3.3 读数（重启前 → 现在）

| 套件 | 重启前 | 现在 |
| --- | --- | --- |
| `doc-links` | 21/22 | **22/22** |
| `archived-proposal` | 2/3 | **3/3** |
| `spec-merge` | 4/5 | **6/6**（+1 新用例） |
| `xtask-commands` | 9/18 | **18/18** |
| 其余 9 个套件 | — | 总计 113 项中 70 项失败（见 §4） |

已验证未回归的门控内契约测试：`workbench-source` 5/0、`foundation` 4/0、`preparation` 2/0、`publication` 8/0、`workbench-ci` 2/0。本轮未改生产代码、命令面、权限、契约、34 ACC。

## 4. 剩余优先级（下一轮直接照此执行）

按依赖顺序，每项独立提交：

1. **P1 `workflow-steps` 步表**（`WORKFLOW_STEPS` 24 条 + `CI_ONLY_REASON_PAYMENTS` 凭据 + `workflow.test.mjs` 锚点）。当前 workflow：8 条 infra、`Check generated contracts`（`schema --check`，`compiled-artifact`）、`Build TypeScript contracts`（`pnpm --filter @nai/contracts build`）、`Prepare studio avatar transport interpreter`（infra）、`Workbench engineering scope`（local，证据 `["check", "--profile", "workbench"]`）、`Three-language contract interoperability`（`platform-toolchain`，Linux-only）、`Windows native engine and host`（`platform-toolchain`，Windows-only）、`Build workbench desktop frontend`（Windows-only）、`Windows independent desktop build and smoke`（Windows-only）、`OpenSpec validation`（`not-in-profile`）、`Scan repository and diagnostics`（`ci-produced-artifact`）、`Surface engineering gate failure` 与 `Upload engineering gate diagnostics`（diagnostic，均带 `failure()`）。之后 `workflow`（8→0）、`workflow-triggers`（2→0）应先转绿。
2. **P2 派生步判据**：`step-config`（`if:` 与 `continue-on-error` 规则，当前 workflow 无 `continue-on-error`）、`step-target`（目标绑定；注意多行 `run:` 块按 shell 段界拆分）、`step-overlap`（套件覆盖包含）、`tier-payment`（`TEST_TIERS` 的 `portable/full/ci` 需按现行重定义为 `workbench`/`ci`，`full` 已并入 `workbench`；`TIER_PAYMENTS` 与 `test-reachability.mjs` 同步）。
3. **P3 覆盖与可达性**：`gate-coverage`（`TEST_SUITES` 收敛为 `contracts`(delegated→`schema::contracts`)、`session`、`kernel`、`hosts` 4 个；`--workspace` 覆盖模型与 `docs/engineering.md` 的预构建配方块已不存在，相关判据需随宿主退役改判或明确删除，不得保留对空集合恒真的断言）、`test-reachability`（`TEST_REGISTRATION_SITES` 重锚到 `workbench_checks` 的 5 个文件与 `schema::contracts`；决定 `.cjs`（`tests/v561`）纳入域或具名豁免）。
4. **P4 `npm-scripts`**：当前根包 6 个脚本（`typecheck`/`build`/`check:frontend`/`spec:validate`/`check:workbench-frontend`/`check:v561-registry`）、桌面包 3 个（`dev`/`typecheck`/`build`）、契约包 2 个；`frontend-gate.mjs` 的 `STEPS` 为 4 步（无 `test`）。`test:ui`/`test:control-smoke`/`test:engine-smoke` 已删除，`check:workbench-frontend` 已有条目但并列在孤儿首行（格式漂移）。
5. **P5 `schema` 声明面**：21/22/23/27/28/30/31/32/34/35/39 共 11 项。其中 34/35/39 的 `EACCES` 是扫描域把 `target-windows/tool-cache` 的只读/受限文件读进来——扫描集应来自已跟踪路径或显式排除，而不是放宽权限；其余为 OpenAPI 文档声明、job-surface 注册表、配置 key 归因的声明漂移，需逐条按当前仓库事实更新。
6. **P6 接线**：全部转绿后，在 `workbench_checks` 的 `node --test` 列表加入元门控套件（至少 `xtask-commands`/`workflow`/`gate-coverage`/`npm-scripts`/`doc-links`/`archived-proposal`/`spec-merge`），同步 `TEST_REGISTRATION_SITES` 与 `scripts/checks` 文档，跑双平台 CI。

## 5. 边界与风险

- 本轮未修改任何生产代码、命令名、权限、proto/OpenAPI、`tests/v561/registry.yaml` 与 34 ACC。
- `tests/contracts/*` 的 9 个套件仍是**未接入门控**状态（基线如此），本轮只减少了失败面，未让 CI 因此变绿或变红；把它接入门控必须在全部转绿之后，否则会让现有双平台门控转红。
- `schema.test.mjs` 的 `EACCES` 说明扫描域跨越了 gitignore 的构建缓存目录；修复时应收窄域而不是改权限，否则会把「未跟踪≠仓库事实」的旧漏洞放回来。

## 6. 第二轮进度（P1–P4 完成，P5 已定位）

### 6.1 已转绿套件

| 套件 | 之前 | 现在 | 关键重锚 |
| --- | --- | --- | --- |
| `workflow` | 8 失败 | **14/14** | `WORKFLOW_STEPS` 重锚到现行 24 步；`Build workbench desktop frontend` 归 `infra`（不产生判定结论） |
| `workflow-triggers` | 2 失败 | **15/15** | `SCHEMA_STEP` 常量跟随现行步名 `Check generated contracts` |
| `step-config` | 5 失败 | **16/16** | 新增 `failure-step` 条件形状；诊断步不再要求 `continue-on-error`（现行 workflow 无容错步，且诊断步绑定失败路径） |
| `step-target` | 4 失败 | **16/16** | 目标形状闭集增 `cargo` / `script`；`node <脚本>` 明确不是判定目标 |
| `step-overlap` | 9 失败 | **12/12** | 覆盖类别 `gate/suite/cargo-test/non-test-target`；门控区域改 `workbench_checks` |
| `tier-payment` | 9 失败 | **18/18** | `TEST_TIERS` 重定义为 `workbench`/`ci`；`ci` 兑付改为「具名 step 的 run → xtask dispatch → 模块」 |
| `gate-coverage` | 17 失败 | **34/34** | `TEST_SUITES` 收敛为 4 个；删除 `--workspace` 覆盖模型，改为「suite 不得被单条门控命令完整覆盖（重复）」+「门控包名须为真实成员」；`docs/engineering.md` 预构建处方重锚到 `workbench_checks` 的 9 条测试步 |
| `npm-scripts` | 5 失败 | **34/34** | `SCRIPT_DISPOSITIONS` 重锚到现行 11 个脚本（5 invoked / 6 orphan） |
| `pending-registration` | 1 失败 | **11/11** | 站点数下限 16→6 跟随现行站点表 |

未回归：`doc-links` 22/22、`archived-proposal` 3/3、`spec-merge` 6/6、`xtask-commands` 18/18、`workbench-source` / `foundation` / `preparation` / `publication` / `workbench-ci` 全绿。真实仓库 `reachabilityErrors` 0 错误（`tests/contracts/*` 与 `tests/v561/*` 共 56 个未接线文件已逐条登记到 `LOCALLY_UNREACHABLE` 台账并带理由，待 P6 接线后自清理）。

### 6.2 P5 `schema` 现状

已修复扫描域把 `target-windows/tool-cache` 读入导致的卡死/EACCES：`EXCLUDED_DIRS` 增加 `target-windows`、`target-check`（两者均在 `.gitignore` 中有据）。`schema.test.mjs` 从卡死变为 **29/39，剩 10 项**，全部是 V4.3 退役子系统的声明漂移，不是本轮重锚引入：

- **OpenAPI 文档集**（22/23）：`schemas/openapi/cosyvoice-stream.yaml` 未进 `OPENAPI_DOCUMENTS`；`apiDocuments()` 今天返回 3 份（control/remote/workbench），测试期望仍是 2 份；`workbench.yaml`、`cosyvoice-stream.yaml` 均无 202 作业面。
- **job-surface**（27/28/30/31/32）：`tests/job-surface.json` 缺 `workbench.yaml`/`cosyvoice-stream.yaml` 的空条目；`JOB_KINDS`/`JOB_HOSTS`/`JOB_BLOCKERS` 锚定的 `crates/nai-storage`、`crates/nai-control-api`、`crates/nai-upgrade-core` 已被退役删除，执行侧消费者 `crates/nai-control-api/src/tests.rs` 不存在。
- **capability catalog**（9）：`schemas/catalog/capabilities.json` 已按工作台重写（仅 `workbench.*` 为 `frozen`，其余 32 项为 `draft`），测试仍钉旧的 `show.plan` 等 27 项与「6 个 draft」。
- **schema 消费台账**（34）：18 个 `schemas/studio/*`、`schemas/config/upgrade-package.schema.json`、`schemas/tests/*` 无执行路径读取；需要按当前仓库事实决定「接消费者」或「具名例外」。
- **配置 key 归因**（39）：`WIRED`/`UNWIRED` 台账仍按旧 runtime/backup/provider/upgrade-package 的 40 余个 key 登记，当前源码读取面与台账不匹配（含 `session_defaults.allow_auto_without_platform_grant` 标 wired 但无读点）。

这 10 项不是判据实现问题，而是「退役子系统的契约是否保留」的决策：建议下一轮单独按子系统裁定（保留→重锚证据；退役→从判据域中显式移除并在报告登记），避免把退役声明伪装成现状。

## 7. P5 裁定与结果（按子系统逐条裁定）

`schema.test.mjs` 由 39 项收敛为 **31/31 通过**：9 项重锚转绿，8 项随已退役的 V4.x 子系统显式移出判据域（job-surface 7 项 + config-consumption 1 项）。

### 7.1 保留并重锚

| 判据 | 裁定 | 处理 |
| --- | --- | --- |
| 能力目录（原测试 9） | 保留 | 钉死 `frozen` = 3 个 `workbench.*`（foundation/inspect/prepare），`draft` = 32 个 V4.3 目标能力；逐项钉集合而非计数 |
| OpenAPI 文档集（原 22/23） | 保留并扩集 | `schemas/openapi/cosyvoice-stream.yaml` 补顶层 `x-implementation-status: contract-only` 与逐操作 `x-required-permission`（`runtime.read` / `tts.synthesize` / `runtime.read`）；`OPENAPI_DOCUMENTS` 增该条目；测试钉四份描述（control 49 / cosyvoice-stream 3 / remote-knowledge 6 / workbench 2 个操作）与逐文档闭合 |
| schema 消费台账（原 34） | 保留并重锚来源 | 新增「已跟踪 `scripts/` 直接加载 schema 文件」来源，独有承保 `v561-experience-budget` 与 `v561-registry`（`scripts/assess-v561-experience.mjs`、`scripts/check-v561-registry.mjs`）；Rust `include_str!` 嵌入集（9 份）逐条钉死；因 Rust 嵌入集现为 Ajv 清单子集，来源判据由「独有覆盖」改为「每条来源至少一份命中」，并补反向断言（删 Ajv 后 9 份仍由 Rust 承保、只由 Rust 找到的 schema 在合成世界仍可被判孤）；17 份无执行体读取的 schema 进 `NAMED_EXCEPTIONS`（见 7.2） |

### 7.2 具名例外（保留文件，理由可核实）

- **退役执行路径 2 份**：`schemas/config/upgrade-package.schema.json`（`crates/nai-upgrade-core`、`crates/nai-control-api` 已删除）、`schemas/operator/manual-session.schema.json`（`apps/engine` 已删除）。
- **V5.6.1 本机工作室数据格式文档 15 份**（`schemas/studio/*.schema.json`）：运行时由桌面 Rust 类型化解码/校验同一形状，仓库不加载 JSON Schema；每条理由指向实现模块（`chat/mod.rs`、`faq_catalog.rs`、`danmaku_bridge/mod.rs`、`gift_thanks.rs`、`faq/semantic.rs`、`inbox_runtime.rs`、`workbench.rs`、`commands/runtime.rs`、`tts_settings/mod.rs`、`video_library/mod.rs`）。

### 7.3 显式退役并移出判据域

| 判据 | 失败面 | 处置与理由 |
| --- | --- | --- |
| job-surface 闭世界（原测试 27/28/30/31/32，含 2 项原已通过的 29/33） | 5 失败 | 绑定 `control.yaml` 的 15 条 `202 + JobAccepted` 与 `crates/nai-control-api` / `nai-storage` / `nai-upgrade-core` 的 reader/writer/blocker 锚点，这些 crate 已在去版本化重构中删除；删除 `scripts/contracts/job-surface.mjs`、`tests/job-surface.json` 与相关 7 项测试 |
| 配置键级消费台账（原 39） | 1 失败 | `CONFIG_SCHEMAS` 的 runtime/backup/provider/upgrade-package 键级读取点全部锚定在已删除的 `nai-storage` / `nai-runtime` / `nai-upgrade-core`；删除 `scripts/contracts/config-consumption.mjs` 与测试（runtime/backup/provider schema 文件本身保留，供 AJV 校验与样例测试使用） |

本轮未改生产代码、命令面、权限、ACC；`cosyvoice-stream.yaml` 只增 `x-` 扩展，生成的 TS 路径类型与 `cosyvoice_http.rs` DTO 不含扩展字段（已核对生成物）。

## 8. P6 接线（元门控套件进入 `workbench_checks`）

- `xtask/src/lib.rs::workbench_checks` 的 `schema::node(--test …)` 由 5 个套件扩为 **22 个**：除 `descriptor.test.mjs`（需 protoc 3.21.12 与编译产物，仍留 CI `contracts` 套件）外，`tests/contracts/` 全部 `.test.mjs` 均在 workbench 门控内执行。
- `scripts/contracts/test-reachability.mjs`：`TEST_REGISTRATION_SITES` 增 17 个 `workbench` 站点（host `xtask/src/lib.rs`，marker 为对应文件路径）；`LOCALLY_UNREACHABLE` 自清理删去 17 条，余下 descriptor（待产物/工具链）、`tests/legacy` / `tests/platform` / `tests/registry.test.mjs` 3 个历史手工套件与 27 个 V5.6.1 人工套件（`.mjs` 8 + `.cjs` 19）。
- 读数：22 个契约套件合计 **276/276**（本地 17.4 s）；`tests/v561/*.test.cjs` **71/0**（`.test.mjs` 中 `avatar-stream-contract` / `avatar-worker-contract` 2 项需 `contracts/descriptor.bin`，本机未生成产物，非本轮引入）；`cargo check -p nai-xtask --locked` 通过；`schema --check` 与完整双平台门控以 CI 为准。
- 状态：元门控契约套件现已受 `workbench_checks` 保护；`descriptor.test.mjs` 与 V5.6.1 人工套件仍按台账明确不在门控内，不被当作已覆盖。
- CI 验证（run `52460921482`，head `75cade6`）：双平台（windows-latest / ubuntu-24.04）24 步全 `success`，step 12 `Workbench engineering scope` 含 22 个契约套件通过。此前的 run `52459473226`（head `49a56fb`）ubuntu 步 12–17 通过、步 18 `cargo xtask check --secrets` 失败，原因：新增站点 id（旧前缀 `xtask-workbench-` 接 `personal-policy-migration-journal`）在 `xtask` 尾部与 `-workbench` 之间形成 `sk-`，后接 35 个令牌字符，误命中凭据扫描的 openai-style 形状（`sk-` + ≥32）。处置：22 个 workbench 站点 id 改前缀 `workbench-suite-<name>`（`tests/contracts/tier-payment.test.mjs` 引用同步），不改扫描器规则；本机 `cargo xtask check --secrets` 复跑通过（4010 文件、0 命中）。后续给登记站点起名须避开 `sk-`/`pk-`/`wk-`/`rk-` 等被扫描前缀后接 ≥32 令牌字符的形状。

## 9. P7：`descriptor.test.mjs` 真正接入 contracts 套件

- 盘点发现：`schema::contracts` 只调用 `generate` 生成 `descriptor.bin` 并构建 TS，却从未执行 `descriptor.test.mjs`；`lib.rs` 与台账注释写「留在 CI 的 contracts 套件」与事实不符（台账 reason 甚至写着 `not wired ... yet`）。
- 处置：`xtask/src/schema.rs::contracts` 在 tsc 之后加 `schema::node(root, &["--test", "tests/contracts/descriptor.test.mjs"])`；`TEST_REGISTRATION_SITES` 增 ci 站点 `xtask-contracts-descriptor`（host `xtask/src/schema.rs`，marker 该路径）；台账删该条。
- 读数：本机用钉住版 protoc 3.21.12 重生成 descriptor 后 `descriptor.test.mjs` **2/2**；`cargo check -p nai-xtask --locked` 通过。本机 `schema --check` 在 `generate.mjs` 报 `CosyVoice DTO rustfmt failed`（本地 rustfmt 环境差异，不影响 `--check` 阶段前写出的 descriptor 验证；CI 既定通过）。

## 10. P8：历史套件裁定（V4.8 注册表 / V4.3 平台矩阵 / 归档快照）

- **V4.8 注册表判据退役**：删除 `tests/registry.test.mjs` 与 `scripts/contracts/{registry,baseline,pending-decisions}.mjs`（V4.8 基线已被 V5.6.1 注册表取代，其断言 `AGENTS.md` 仍写 V4.8 基线已与事实不符）；`tests/registry.yaml`、`tests/pending-decisions.yaml`、`schemas/tests/registry.schema.json` 保留为只读归档（Ajv 仍编译其 schema）。
- **保住仍成立的判据**：归档字节完整性（V3.11 manifest、V4.3 manifest）迁入新 `tests/contracts/archived-evidence.test.mjs` 并接入 `workbench_checks`。
- **归档测试文件移出测试域**：`tests/legacy/v311/registry.test.mjs` 按 `tests/legacy/v311/README.md` 属「原文证据、未注册为当前测试入口」⇒ `test-reachability.mjs` 增目录级具名豁免 `ARCHIVED_EVIDENCE_DIRS = ['tests/legacy/']`（理由写死，覆盖 reachability / extension / pending 三个循环），不再占台账。
- **V4.3 平台矩阵判据重锚**（不退役）：`schemas/platform-matrix/platforms.json` 源文件清单按 V6.1 目录重写（原 11 能力保留并更新证据路径，新增 `windows-desktop-shell`，覆盖当前扫描到的 80 个平台分支文件）；`tests/platform/platform-matrix.test.mjs` 的已知分支锚点改为 `adapters/llm-openai/src/vault.rs`/`adapters/storage-sqlite/src/root.rs`/`crates/nai-media-core/src/frame_slots/shared_ram.rs`/`xtask/src/schema.rs`，接入 `workbench_checks` 并登记 workbench 站点；`docs/platform-matrix.md` 同步（profile 改 workbench、能力表补宿主壳行）。
- 读数：契约矩阵 + 平台矩阵 **306/306**；平台矩阵 **22/22**；`cargo xtask check --secrets` 4007 文件 0 命中。

## 11. P9：V5.6.1 验收/界面套件入域

- `workbench_checks` 增两条 `node --test`：`tests/v561/*.test.mjs`（8 套件）与 `tests/v561/*.test.cjs`（19 套件）；站点表增两条 workbench glob 站点；台账 27 条自清理，**`LOCALLY_UNREACHABLE` 清空为 `[]`**。
- 两个描述符依赖的 `.test.mjs`（avatar-stream / avatar-worker）补默认产物目录 `process.env.CARGO_TARGET_DIR || 'target-windows/schema'`；`question-task-codec.test.cjs` 按兄弟跨语言用例补 `{skip:!process.env.NAI_CONTRACT_PYTHON}`。
- CI `Prepare studio avatar transport interpreter` 在同一步同时导出 `NAI_CONTRACT_PYTHON`（复用已装 protobuf/numpy/soxr 的解释器），使 3 项跨语言编解码用例真正执行；`workflow-steps.mjs` 注释同步。
- 读数（本机用 protoc 21.12 重生成的新 descriptor + 系统 python protobuf 7.37.1 作为 `NAI_CONTRACT_PYTHON`）：`tests/v561/*.test.mjs` + `*.test.cjs` **92/92，0 skip**；无该变量时 3 项按各自 skip 条件跳过。
- 首轮 CI（run `52480502546`，head `41547d8`）双平台步 12 失败：`node --test tests/v561/*.test.cjs` 32 项中 16 项在 require 阶段失败（文件级失败 1 项/文件）——根因是 16 个 `.test.cjs` 直接 `require('typescript')`/`require('react')`，而 `typescript`/`react`/`react-dom` 只在 `apps/workbench-desktop`/`packages/contracts-ts` 的 package.json 声明，本机因历史 hoist 存在、CI `pnpm install --frozen-lockfile` 的根 `node_modules` 无顶层解析。处置：根 `package.json` devDependencies 补 `typescript@5.9.3`/`react@19.2.0`/`react-dom@19.2.0` 并同步 `pnpm-lock.yaml` 根导入段，`pnpm install --offline --frozen-lockfile` 校验通过。
- 第二轮 CI（run `52482231922`，head `e258886`）：双平台（windows-latest / ubuntu-24.04）24 步全 `success`，步 12 `Workbench engineering scope` 通过（23 契约套件 + 平台矩阵 + `tests/v561/*.test.mjs` / `*.test.cjs` 两条 glob）；CI 已导出 `NAI_CONTRACT_PYTHON`，3 项跨语言编解码用例在 CI 执行而非跳过。
- 覆盖收束：`tests/contracts/` 24 个 `.test.mjs`（`descriptor.test.mjs` 在 CI contracts 层，其余 23 在 workbench）+ `tests/platform/` 1 个 + `tests/v561/` 27 个全部有站点；`tests/legacy/` 归档目录显式移出测试域；台账为空。
