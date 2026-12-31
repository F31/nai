# 架构守卫补强：`unsafe` 单叶收敛与解释器命名禁令

日期：2026-12-31　·　范围：`scripts/check-workbench-architecture.mjs`、`tests/acceptance/workbench-architecture.test.cjs`
前驱：[R1 第三刀：`BackendSpec` 取代 `python` 字段](2026-12-31-v61-r1-backend-spec.md)、[ADR 0214](../adr/0214-in-process-frame-mapping-and-unsafe-adapter.md)

## 1. 动机

R1 前两刀先后引入了两条「只存在于文档与代码评审里」的架构结论：

1. ADR 0214 规定 `adapters/shared-memory` 是全仓唯一允许 `unsafe` 的叶子适配器——但 workspace lints 的 `unsafe_code = "forbid"` 可以通过单个 crate 的 `[lints] workspace = false` 或 `#![allow(unsafe_code)]` 局部绕过，且守卫此前不检查。
2. R1 第三刀把引擎与桌面的解释器定位收敛到 `BackendSpec` 与 `scripts/avatar-backend.json` 描述符——但守卫不拦回归，下一次改动重新写 `"python.exe"` 或 `worker.py` 路径字面量不会被发现。

本轮把两条结论写成可执行判据（守卫第 6、7 组），不新增第二套守卫框架。

## 2. 新增判据

| 组 | 判据 | 允许面 | 违规示例（自测夹具） |
|---|---|---|---|
| 6 `unsafe` | 任一被跟踪 `.rs` 去掉注释/字符串后出现 `\bunsafe\b` 或 `\bunsafe_code\b`；任一 `Cargo.toml` 出现 `unsafe_code = "allow"/"warn"` 或 `[lints] workspace = false` | `adapters/shared-memory/` | `apps/workbench-engine/src/a.rs` 的 `unsafe { … }`；`crates/nai-studio/src/lib.rs` 的 `#![allow(unsafe_code)]`；`crates/nai-studio/Cargo.toml` 脱管 lints |
| 7 interpreter | 生产代码（剔除 `#[cfg(test)]` 项）出现独立解释器记号 `\bpython(?:3)?(?:\.exe)?\b`（不区分大小写）或 `.py` 路径字面量 `\.py\b` | 测试项；`PYTHONPATH`/`PYTHONUTF8`/`PYTHONDONTWRITEBYTECODE`/`PYTHONFAULTHANDLER` 环境变量名；`packages/contracts-python/src/generated` 目录名 | 引擎 `Command::new("python.exe")`、桌面 `"scripts/flashhead_stream_worker.py"` |

判据覆盖的路径前缀：`apps/workbench-engine/src/`、`apps/workbench-desktop/src/`、`crates/nai-studio/src/`、`crates/nai-workbench-host/src/`。`crates/nai-runtime-core` 不在范围内——其 `dependency_probe` 仍按运行期事实探测 Python/torch，等到 R2 去掉 Python 再纳入。

## 3. 实现要点

- **`rustMask(text, blankStrings)`**：同长度 Rust 掩码。注释（含嵌套块注释）恒抹空；字符串、原始字符串 `r#"…"#`/`br#"…"#`、字符字面量在 `blankStrings` 为真时抹空；`'a` 生命周期按原样保留（不当作字符字面量起点）。这是 `unsafe` 判据不误报「注释里提到 unsafe」也不被字符串藏匿的关键。
- **`withoutRustTestItems(text)`**：用掩码后的副本定位 `#[cfg(test)]`，按花括号配对跳过其后的项（`mod tests { … }`、单个 `#[cfg(test)] fn …`、以及 `#[cfg(test)] use …;`）；测试夹具中模拟 Python worker 的字符串不再触发禁令。
- **`unsafeErrors` / `unsafeManifestErrors` / `interpreterErrors`**：均为纯函数，接受 `[{path, text}]`，供真实仓库检查与合成自测共用。
- **显式保留记号**：`INTERPRETER_ALLOWANCES` 只登记 `packages/contracts-python/src/generated`（契约包目录名，R2 之后移除）。环境变量名因 `_` 是词字符不会命中 `\bpython\b`，无需逐个列举——这一点由自测明示。
- **管线接线**：`checkRepository` 在既有 `git ls-files` 遍历里额外读取 `.rs` 与 `Cargo.toml` 文本（不重复调用 git），追加两组错误；摘要行追加「unsafe 仅限 `adapters/shared-memory/`，引擎/桌面/领域库生产代码不得命名解释器」。

## 4. 证据

| 项 | 读数 |
|---|---|
| 架构守卫（真实仓库） | 通过（38 命令 / 490 历史路径）；新增两组判据在当前树上 **0 违规** |
| 守卫自测 | **16/16**（新增 `unsafe is confined to the shared-memory leaf adapter`、`production engine and desktop code cannot name an interpreter`，较上刀 14/14 +2） |
| 契约 + 平台矩阵 | **306/306** |
| 验收脚本 | **98 pass / 0 fail / 3 skip**（较上刀 96 +2，来自守卫自测新增用例） |
| 34 ACC | **3 passed / 1 blocked / 30 pending**（未改） |
| OpenSpec | **207 passed / 0 failed** |
| Rust 构建面 | 零 Rust 改动；未重跑 clippy / cargo 单测（沿用上一刀读数） |

自测覆盖的豁免面：`adapters/shared-memory/src/lib.rs` 的 `unsafe`、注释与字符串中的 `unsafe`、嵌套块注释；`PYTHONPATH`/`PYTHONUTF8` 环境变量、`NAI_AVATAR_PYTHON`（源码中的字符串常量，在 `crates/nai-contracts` 未被扫描前缀覆盖且即便扫描也不命中）、`#[cfg(test)] mod tests` 内的 `"python"`/`"python3"`/`"x.py"`；以及原始字符串 `r#"python"#` 之后紧跟 `#[cfg(test)]` 模块时掩码不错位。

## 5. 未做 / 残余

- **桌面 `packages/contracts-python` 目录依赖**：`setup.rs::worker_assets_ready` 仍检查该目录存在，已作为判据显式保留项登记；它随 R2 去 Python 一起移除。
- **`dependency_probe` 与旧设置面**：`crates/nai-runtime-core/src/dependency_probe.rs` 仍读 `/avatar/worker_python`、探测 `python --version` 与 torch；`adapters/storage-sqlite::workbench_store::default_config` 仍写 `"worker_python": "python"`；前端 `PYTHON_*` 错误文案保留。它们不在本轮判据范围（见 §2 末）。
- **R1 判据「隔离 worker 下逐帧对齐」、数字人端到端场次、`p3-*` 真机脚本**：仍未运行，不宣称通过。
- **下一步候选**：S1 抽 `nai-composer`（`inbox_runtime.rs` 2,616 行、`workbench.rs` 1,273 行、38 个 `#[tauri::command]` 命令体业务）；S2 依赖倒置收口；S4 R2 推理 Rust 化（`BackendSpec` 增加变体、`avatar-backend.json` 描述符改指向）。
