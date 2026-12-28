# 2026-12-28 V6.1 工作台领域库抽取与桌面壳收敛（去版本化规划阶段 4）

按 [夜航工作台命名去版本化与架构重构规划](../architecture/studio-deversioning-and-modularity-plan.md) 阶段 4 与 [ADR 0211](../adr/0211-workbench-command-catalog-and-stable-identifiers.md)，分三个可独立回滚提交落地**组件化 + 依赖倒置**。命令名、参数、返回 JSON、权限语义、SQLite 库格式、`tests/v561/registry.yaml` 的 34 ACC 状态与前端行为均不变；后端 `v561_*.rs` 模块名与桌面内联的 SQLite 适配类型在本轮一并收敛。

## 1. 三个提交

1. `f65dd22` `refactor(workbench): extract nai-studio domain crate`（34 文件 +818 −694）：
   - 新建 `crates/nai-studio`（`layer = "domain"`），用 `git mv` 将 14 个纯域模块从 `apps/workbench-desktop/src/bin/v561_*.rs` 迁入并去 `v561_` 前缀：`avatar_stage`、`danmaku_bridge`、`faq`（`drill`/`fixture`）、`gift_thanks`、`live_director`、`narrative_library`、`playback_checkpoint`、`scene`、`session_evidence`、`seven_domain_memory`、`storytelling_skill`、`trial`、`unattended_safety`、`viewer_memory`；共 14,000+ 行领域代码可被库、CLI 与单测直接复用。
   - 领域库只依赖 `nai-contracts`、`nai-workbench-host`、`nai-runtime-core` 与 `serde`/`serde_json`/`sha2`/`zeroize`/`socket2`/`httparse`/`tempfile`；不依赖 `tauri`、`rusqlite`、`nai-foundation-sqlite` 或桌面壳。依赖 `nai-llm-openai` 适配器的 `faq/semantic.rs` 与 `tts_settings` 留在桌面适配层，不反向拉入域库。
   - `cargo test -p nai-studio` 不链接 Tauri 即可运行（**105 passed / 0 failed / 0 ignored**）；以 `test-support` feature 显式暴露 4 个测试替身（`Comment::pending`、`Bridge::test_bridge`、`faq::load`、`MemoryStoryStore`），生产构建不启用。
   - `xtask/src/deps.rs` 新增 `domain` 层及传递边界守卫（禁止到达 `adapter`/`plugin`/`app`/`tool` 与 `tauri`/`windows`/`reqwest` 等外部原生/HTTP 依赖）与单测 `studio_domain_cannot_reach_storage_adapter_or_transitive_native_deps`；`xtask/src/lib.rs::workbench_checks` 登记 `cargo test -p nai-studio --locked -- --test-threads 1` 与 clippy `-p nai-studio`。`scripts/check-workbench-architecture.mjs` 既有的 `DOMAIN_CRATES = [..., 'crates/nai-studio']` 边界检查自动生效。
   - 桌面剩余模块同步去前缀：`chat`、`faq_catalog`、`faq/semantic.rs`、`same_room_acceptance`、`tts_settings`、`video_library`、`voice_library`、`visual_settings`。
2. `b5bf29f` `refactor(workbench): move SQLite studio stores into storage adapter`（6 文件 +170 −126）：
   - 新建 `adapters/storage-sqlite/src/studio.rs`：`SqliteLibraryStore`、`SqliteSevenDomainMemoryStore`、`SqliteStoryStore` 实现 `nai-studio` 的三个 `*Store` 端口 trait，并承接 `data_path`/`setting_state`/`persist_setting_state`；`nai-foundation-sqlite` 依赖 `nai-studio`（适配器 → 域库，方向正确）。
   - 从 `workbench.rs` 删除 137 行内联 SQLite 适配代码，桌面壳只做 `Sqlite*Store::new(data)` 装配。
3. `431dbb0` `refactor(workbench): split desktop composition root into command and inbox modules`（12 文件 +6,619 −6,503）：
   - `apps/workbench-desktop/src/bin/workbench.rs` 由 **7,472 行降至 1,224 行**（低于规划目标 1,500 行），保留 `Live`/`SelectedSession`、`invoke_handler!`、38 个 Tauri 命令入口、`setup()` 与 `main()`。
   - 外移 `inbox_runtime.rs`（2,540 行，LiveInbox 状态机、偏好、视图、时钟、审核与互动编排）、`commands/domain.rs`（760 行，故事/记忆/断点/无人值守业务）、`commands/runtime.rs`（762 行，设置/桥回复/试算）、`setup.rs`（645 行，配置/引导/导入），以及 `tests/` 下 7 个内联测试模块（约 1,665 行）。16 个迁出命令在壳层以 `< 10 行` 的 `#[tauri::command]` 薄适配包装调用子模块实现，`invoke_handler!` 与命令目录 38 条保持逐条对应。

## 2. 目标结构与依赖方向（已达成）

```
apps/workbench-desktop/src/bin/workbench.rs   // 1,224 行：composition root + 38 个薄命令入口
  ├── inbox_runtime.rs / setup.rs             // 状态机与宿主配置适配
  ├── commands/{domain,runtime}.rs            // 业务编排适配
  ├── {chat,faq_catalog,faq/semantic,tts_settings,video_library,voice_library,visual_settings}
  ├── crates/nai-studio                       // 纯域状态机 + *Store 端口，无 Tauri/SQLite
  │     └── 依赖 nai-contracts / nai-workbench-host / nai-runtime-core
  └── adapters/storage-sqlite::studio         // *Store 端口的 SQLite 实现
```

`cargo xtask check-deps` 读数由 18 个 workspace 包增至 **19 个**；域 crate 边界检查（`tauri::`/`rusqlite`/`nai_foundation_sqlite`）覆盖 `crates/nai-workbench-host` 与 `crates/nai-studio`。

## 3. 验证读数（2026-12-28 本机）

| 检查 | 读数 |
| --- | --- |
| `cargo xtask schema --check` | 35 capabilities（3 frozen, 32 draft）/ 327 protobuf messages；四语言无漂移 |
| `cargo xtask check-deps` / `deps::tests` | 19 包边界通过；11/0 |
| `node scripts/check-workbench-architecture.mjs` | 命令目录 38 条（注册 38 / manifest 38 / 授权 38 / 前端字面量 37）；域 crate 边界与 29 条退役路径通过 |
| `node scripts/workbench-commands.mjs --check` | 38 条命令、4 组权限无漂移 |
| `cargo test -p nai-studio --locked -- --test-threads 1` | **105 passed / 0 failed / 0 ignored**（不链接 Tauri） |
| 桌面串行 Rust 单测（`--bin nai-workbench`） | **67 passed / 0 failed / 6 ignored**（与 nai-studio 合计 **172/0/6**，与阶段 3 基线一致） |
| 桌面 clippy `--bins -- -D warnings` / 工作区子集 clippy | 通过，0 告警 |
| `cargo test -p nai-workbench-engine --locked -- --test-threads 1` | 147/0/10（lib）+ 14/0 + 6/0 + 25/0/10 等（需 `NAI_AVATAR_PYTHON`） |
| `node --test tests/contracts/*.test.mjs` / `node --test tests/v561/*.test.cjs` | **21/0** / **70/0**（`NAI_CONTRACT_PYTHON` / `NAI_AVATAR_PYTHON` 指向 `target-windows/flashhead-venv`） |
| `cargo test -p nai-foundation-sqlite v561` | **15/0**（本机无 symlink 特权，跳过 `rejects_symlink_escape_when_parent_exists`；CI 完整运行） |
| `node scripts/workbench-frontend.mjs` / `build-workbench-ui.mjs` | 通过（产物 `workbench-rLo-I2Mt.js` 465.86 kB、`workbench-CT3tAG2A.css` 41.20 kB） |
| 双宿主走查 `check-workbench-pages.mjs --host both` | **32/32 clean**（browser 16/16 + WebView2 16/16） |
| 双宿主视口 `check-workbench-viewports.mjs --host both` | **36/36 通过**（`bad 0`，runtime exceptions 0） |
| `cargo xtask check --secrets` / `check-v561-registry.mjs` | 3,984 文件 0 诊断；34 ACC 2/1/31 未改 |
| `openspec validate --all --strict --no-interactive` | 207 passed / 0 failed |
| `git diff --check` | CLEAN |

## 4. 差异与遗留

- 仍留在桌面适配层的模块有明确耦合理由：`faq/semantic.rs` 与 `tts_settings` 直接调用 `nai-llm-openai` 的凭据库与 TTS provider 探测；`visual_settings`/`voice_library` 访问 `Live` 与具体运行时配置路径；`chat`/`faq_catalog`/`video_library` 仍以 `V561DataRoot`/`V561WorkbenchSetting` 为参（若继续下沉需再引入设置端口 trait，留作独立迭代，避免把存储格式耦合带进域库）。
- `V561*` 持久化类型（`V561DataRoot`、`V561WorkbenchSetting` 等）与 `adapters/storage-sqlite::v561` 模块名未改：涉及 SQLite 枚举与跨 9 个 crate 接口，保持格式不变是本阶段约束；后续若改名须附格式兼容核对。
- 本机 `cargo xtask check --profile workbench` 整跑因 symlink 特权测试受限（`Os error 1314`），已按该 profile 的同等分项逐一执行（同上表），并以 CI 双平台 step 12 为准。
- 批量门控须把 `/c/Users/32791/.rustup/toolchains/1.96.0-x86_64-pc-windows-msvc/bin` 放在 `PATH` 首位（Git Bash 下 `C:/...` 形式不会被 PATH 解析），否则 `scripts/contracts/generate.mjs` 的 `rustfmt` 代理报错。

## 5. 提交与 CI

- 功能提交：`f65dd22`（域库抽取）、`b5bf29f`（SQLite 端口下沉）、`431dbb0`（桌面壳拆分）已推送 `7f2d7a5..431dbb0`。
- CI：待回填。

## 6. 后续

- 阶段 5（前端组件化）：拆 `ui/night/panels.tsx`（2,947 行）为按域面板、新增 `ui/night/api.ts` 单一 API 出口与 `usePolling`、CSS 按域拆分。
- 阶段 6（轻量与性能）：收口进程/管道与轮询字面量常量、修读接口写库（1 Hz `UPDATE`）、抽 `scripts/lib/workbench-harness.mjs`。
