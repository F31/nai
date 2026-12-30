# ADR 0211：工作台命令单一目录与稳定标识命名（去版本化）

日期：2026-12-28。状态：Accepted（阶段 2 命令目录已实施；阶段 3 契约/命令/进程/界面改名按本 ADR 分三个可独立回滚的提交实施；不改行为、不改 34 ACC 状态）。

依据：[夜航工作台命名去版本化与架构重构规划](../architecture/studio-deversioning-and-modularity-plan.md)、[架构守卫与旧壳清理报告](../reports/2026-12-28-v61-workbench-architecture-guards-legacy-cleanup.md)、ADR 0207/0208/0209/0210。

## 背景

- `v561` 同时出现在 proto 包名、路径、Tauri 命令、权限、二进制、管道、环境变量、Rust 模块/类型、前端入口与测试脚本中；版本已从 V5.6.1 走到 V6.1，前缀不再表达真实版本，任何版本迁移都变成全仓重命名。
- 命令注册面此前有三份手工清单（`invoke_handler`、`build.rs` manifest、权限 TOML），已漂移出 23 条不存在的旧命令与 5 条无命令的授权；UI 字符串与命令之间无统一约束。
- 历史报告、`tests/v561/registry.yaml` 验收基线、OpenSpec 历史 change、用户数据目录属于“合法的版本/历史身份”，必须与代码标识区分开。

## 决策

1. **命令单一真源**：`schemas/workbench/commands.json` 是命令的唯一目录，记录命令名、所属域、所需权限、Cargo 目标、源文件与 UI 入口文件清单。
   - `apps/workbench-desktop/build.rs` 在构建期读取目录并派生 `AppManifest::commands`，不得再抄写命令数组；
   - `permissions/v561-voice.toml` 的手工权限块由 `node scripts/workbench-commands.mjs --write` 从目录渲染，`--check` 与架构守卫检测漂移；
   - `scripts/check-workbench-architecture.mjs` 校验「目录 = `invoke_handler` = manifest = 权限授予 ⊇ 前端字面量」，并校验每条命令的 `ui` 声明与实际调用文件逐一相符；
   - `tests/v561/workbench-architecture.test.cjs`（阶段 2 新增 4 项）覆盖目录拒绝方向：重复、悬空权限、空手工权限组、自动权限标识不符、目录外命令、UI 入口漂移、build.rs 硬编码清单。
2. **稳定标识命名标准**（阶段 3 实施，不在本提交做行为变更）：
   | 对象 | 目标标识 |
   |---|---|
   | 契约 proto 路径与包名 | `schemas/studio/*.proto`，`package nai.studio.<domain>.v1` |
   | Rust 契约模块 | `nai_contracts::studio::*` |
   | Tauri 命令 | 去 `v561_` 前缀，按域命名（`live_*`、`trial_*`、`tts_*`、`voice_*`、`story_*`、`safety_*`、`library_*`、`memory_*`、`evidence_*`、`checkpoint_*`、`settings_*` 等） |
   | 桌面二进制 | `nai-workbench.exe` |
   | 进程/管道 | `nai-*` / `\\.\pipe\nai-*` |
   | 环境变量 | `NAI_WEBVIEW2_EXTRA_ARGS`、`NAI_AVATAR_PYTHON`、`NAI_AUDIO_TOKEN` 等 |
   | capability / 窗口 label / identifier | `workbench` / `main` / `cn.nai.workbench.voice` |
   | 产品名 / 窗口标题 | `nai Workbench` / `nai · 夜航工作台` |
   | 前端入口与构建配置 | `ui/workbench.tsx`、`ui/workbench.css`、`workbench.html`、`vite.workbench.config.mjs` |
   | 通用工具脚本 | `build-workbench-ui.mjs`、`check-workbench-pages.mjs`、`check-workbench-viewports.mjs` |
3. **合法保留的历史/基线标识**：用户数据根 `%LOCALAPPDATA%\nai-v561`（仅保留一个带说明常量，不随版本升级）；`tests/v561/*` 与 `tests/v561/registry.yaml`、`scripts/check-v561-registry.mjs` 与 `scripts/check-v561-p3-*` 等 ACC 真机脚本冻结到新基线取代；历史报告/ADR/OpenSpec change 不改写；已有通用交付契约 `schemas/workbench/bootstrap.proto` 与 `foundation.proto` 的 `nai.workbench.v1` 保持不变（与 `nai.studio.*` 分属交付协议与工作台领域协议）。
4. **无兼容双名**：阶段 3 按「契约 → 生成物 → 后端与命令 → 权限 → 前端 → 脚本/测试/CI」一次切换，不保留旧命令/旧包名别名；分三个可独立回滚提交（契约、后端与命令、进程与界面），每个提交均须 `cargo xtask schema --check`、单测、双宿主走查/视口与双平台 CI 通过。
5. **命名口径理由**：proto 采用 `nai.studio.<domain>.v1` 与产品“夜航工作台/工作台工作室”一致，并与 `nai.workbench.v1` 交付协议、`nai.v1` 内核契约区分；二进制选 `nai-workbench.exe` 而非 `nai-studio.exe`，避免与领域库 `nai-studio` 同名导致构建产物与依赖名混淆。

## 被否备选

- 继续保留 `v561` 前缀：版本迁移继续全仓重命名，且无法区分历史基线身份与当前代码标识。
- 保留旧命令/旧包名双名兼容：违反项目“不向前兼容旧配置/协议/ABI”规则，并让命令面守卫出现两个真源。
- 按页面命名命令（如 `panel_*`）：把命令耦合到 UI 布局，页面重组时需再次改名。

## 边界

- 不修改 `tests/v561/registry.yaml` 的 34 ACC 状态与验收语义；阶段 3 只同步脚本引用与文件名。
- 命令的功能、参数、返回 JSON 与权限语义在阶段 3 保持不变；仅标识改名。
- 阶段 4（`crates/nai-studio` 域库）与阶段 5–6 的前端/性能/脚本改造不在本 ADR 中实施，依赖阶段 2 目录与守卫先就位。
