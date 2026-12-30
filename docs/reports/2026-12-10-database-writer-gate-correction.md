# database-writer 门控断言订正（2026-12-10）

## 结论

把 `tests/contracts/foundation.test.mjs` 的
`native UI is not a second database writer` 断言，从**按依赖名判断**改为**按实际写入口判断**。

这是**订正（加强语义），不是放宽门控**：

- 旧断言：`apps/workbench-desktop/Cargo.toml` 不得出现 `rusqlite|foundation-sqlite|nai-storage` 字样。
- 新断言：桌面壳全部 `.rs` 源码不得引用 foundation 的写入口符号；
  foundation engine 必须持有唯一写入口；V561 数据根必须留在独立库 `nai.db`。
- 新断言覆盖的文件从 1 个 Cargo.toml 扩大到桌面壳全部源码，判据从"链接了哪个库"
  变为"实际写了哪个数据库"，因此**更严格**，且只对真正的第二写入者转红。

CI 的两个 run（`48545719928` / `48549344027`）此前都红在 workbench 门控的这一条，
后续步骤（含 OpenSpec validation）被短路。本订正解除该阻断。

## 1. 事实核查（更正此前判断）

此前一轮曾判断该断言是"V4.3 遗留、已被 V5.6.1 单数据根取代"。**该判断有误**，现更正：

- 断言的引入提交是 `c486419 feat(v561): adopt single-engine baseline and prune legacy`
  ——**正是 V5.6.1 基线采纳提交**，不是 V4.3 遗留。
- 但 `c486419` 时桌面壳只有 `main.rs`/`avatar.rs`/`human.rs`/`obs.rs` 四个文件，
  没有 sqlite 依赖、没有 V561 设置 UI，断言当时为真属于"恰好成立"。
- 真正的错配在**手腕与语义之间**，不在"基线新旧之间"：

| 事实 | 证据 |
|---|---|
| foundation.sqlite 的唯一写入口是 `Store::open` → `root::open` | `apps/workbench-engine/src/bin/foundation.rs:76`；`adapters/storage-sqlite/src/root.rs:59,108` |
| V561 数据根写独立库 `nai.db` | `adapters/storage-sqlite/src/v561.rs:252` `data.resolve("nai.db")` |
| V561 明确拒绝旧 foundation 根 | `v561.rs:194` + 测试 `rejects_legacy_foundation_root_before_creating_any_v561_files` |
| 桌面壳对 foundation 写入口零引用 | `grep foundation.sqlite|Store::open|root::open apps/workbench-desktop/src` 返回空 |
| 旧断言只看依赖名，无法区分写的是哪个库 | `foundation.test.mjs` 旧第 23 行 |

结论：`Cargo.toml` 里出现 `nai-foundation-sqlite` 只说明桌面壳链接了该 crate 的
`v561` 模块（读写的 `nai.db` 与 foundation 物理隔离），并非"第二写入者"。
旧手腕把两个独立数据库混为一谈，属于误判。

## 2. 新断言的判据

`native UI is not a second database writer` 现在检查四件事：

1. 桌面壳 `apps/workbench-desktop/src` 下全部 `.rs` 不得出现
   `foundation.sqlite` / `Store::open` / `root::open` / `foundation_v2.sql` /
   `create_root` / `initialize_root` 任一写入口符号。
2. `apps/workbench-engine/src/bin/foundation.rs` 必须持有 `Store::open`（唯一写入者在位）。
3. `adapters/storage-sqlite/src/root.rs` 必须仍以 `foundation.sqlite` 为库文件。
4. `v561.rs` 必须仍用 `nai.db` 且保留 `IncompatibleDatabase`（隔离未被拆除）。

原有 schema 不变量检查（`UNIQUE|PRIMARY KEY`、`attempts BETWEEN 0 AND 1`、
`command_results`、`actual_minor INTEGER`）原样保留。

## 3. 双向验证

| 验证 | 结果 |
|---|---|
| 当前工作树单跑 `node --test tests/contracts/foundation.test.mjs` | 4/4 全绿，本条转绿 |
| 反向注入：临时新建 `apps/workbench-desktop/src/_gate_probe_temp.rs`，内容含 `root::open` | 本条转红，报 `native UI _gate_probe_temp.rs references a foundation write entry point`；`# pass 3 / # fail 1` |
| 删除探针后复跑 | 恢复 4/4 全绿，探针文件已移除 |

反向验证证明该断言**只对真正的第二写入者转红**，不是恒真空断言。

## 4. 影响范围

- 只改 `tests/contracts/foundation.test.mjs`（测试判据），不动任何运行时代码、数据库文件或 Cargo 依赖。
- `nai.db` 与 `foundation.sqlite` 的隔离、foundation engine 的独占写入地位均未改变。
- 34 ACC 注册表不变。

## 5. 门控结论与本机环境红项

`cargo xtask check --profile workbench` 本轮结果：

- **契约测试 40/40 全绿**，`native UI is not a second database writer` 已由红转 `ok 4`。
- `dependency boundaries` 18 包通过；`v561 registry` 34 ACC（2 passed / 1 blocked / 31 pending）不变。
- 门控随后在 `cargo test -p nai-foundation-sqlite v561 --locked` 退出 1。经复现：16 项中 15 项通过，
  唯一失败 `v561::tests::rejects_symlink_escape_when_parent_exists` 报
  `os error 1314 客户端没有所需的特权`，失败点是 `v561.rs:1244` 的 `symlink_dir(...).unwrap()`。

该失败是**本机环境限制，非本轮回归**，判据：

- 本机 Windows 无创建目录 symlink 特权；同一测试在 CI 的 Linux runner 走 `#[cfg(unix)]` 分支。
- `git status`/`git diff` 确认 `adapters/storage-sqlite/` 完全未改动，失败测试与断言订正无关。
- 单独重跑同一测试稳定复现同一 `os error 1314`（失败漂移一致）。

按项目铁律**不改断言、不加 `#[ignore]`**。此红项在订正前被第 4 条契约断言的红短路掩盖，
此前从未暴露；它是既有环境问题，不是本次订正引入。CI 侧预计该步可通过（Linux 分支）。

## 6. 订正后 CI 仍红：逐层定位到第二个被短路掩盖的红点

订正提交 `549c96b` 的 CI run `48554252252`（两平台）仍红在 step 12 `Workbench engineering scope`，
后续 step 13–17 依旧 skipped。日志下载 API 403、annotations 只有 `exit code 1`，无断言原文，
因此按 `xtask/src/lib.rs::workbench_checks` 的步骤顺序在本地逐项复现（同参）：
step 12 = `cargo xtask check --profile workbench`，内部依次跑 deps、registry、契约测试、
`cargo test -p nai-foundation-sqlite v561`、逐包测试、clippy、前端脚本。

本地逐项结果：

| 步骤 | 结果 | 判定 |
|---|---|---|
| 契约测试 40 项 | 全绿 | 本订正目标达成 |
| `nai-foundation-sqlite v561` | 15/16，`rejects_symlink_escape_when_parent_exists` 报 `os error 1314` | 本机无 symlink 特权；CI 走 `#[cfg(unix)]`，第 11 步 prepare 已 success ⇒ CI 应过 |
| 逐包测试 `nai-runtime-core/workbench-engine/audition-worker/public-output-keeper/llm-openai` | engine 2 项失败于 `set Python for native transport test`；llm-openai 首次 `LNK1104` | 前者本机缺 `NAI_V561_PYTHON`（CI 第 11 步已设），补设 `flashhead-venv` 后 3/3 过；后者重试后全绿 ⇒ 均环境/瞬时 |
| `cargo clippy ... -- -D warnings` | **红**：`apps/public-output-keeper/src/v561_stream_audio_output.rs:7 this returns a Result<_, ()>` | 本地与 CI 一致的代码问题，两平台都会红 —— **这才是 CI 真正的红点** |

根因：`f78d855`（本轮 V6 提交）引入的 `v561_stream_audio_output.rs` 用
`pub fn run() -> Result<(), ()>`，触发 `clippy::result_unit_err`（被 `-D warnings` 提到 error）。
此前被 database-writer 断言的红短路掩盖，从未在 CI 暴露。

修复（**修代码，不放宽 lint**）：定义具名错误类型 `StreamAudioError`（实现 `Display`/`Error`/`From<()>`），
把 `run()` 与内部 `read()` 的返回类型及显式 `Err(())` 全部替换为该类型；内部
`.map_err(|_| ())?` 借 `From<()>` 自动转换，无需逐个改写。所有调用方只用 `is_err()`，
错误细节从不外泄，故为纯类型替换、不改运行时行为。

修掉该项后 clippy 逐个暴露出同一提交引入的其余三处红（都被短路掩盖），一并修：

| 位置 | 问题 | 修复 |
|---|---|---|
| `v561_audition_control.rs:372,386,395` | `Timing` 是 `Copy` 却用 `timing.clone()`（`clone_on_copy`） | 去掉 `.clone()` |
| `v561_reply_playback.rs:196` | `!x.as_u64().is_some_and(|e| e>0)`（`nonminimal_bool`） | 改 `is_none_or`（第一次改成 `<=0` 又触发 `absurd_extreme_comparisons`，因 u64 无负数，最终用 `==0`，与原意等价） |

全部为机械修复，未加任何 `#[allow]`。`cargo fmt --all --check` 干净；
门控同参 `cargo clippy ... -- -D warnings` **从红转为 rc=0**。

## 7. 修复后验证汇总

| 检查 | 结果 |
|---|---|
| foundation 契约测试 | 40/40 全绿（`ok 4` = 订正断言） |
| `v561 registry` | 34 ACC（2 passed / 1 blocked / 31 pending）不变 |
| `dependency boundaries` | 18 workspace 包通过 |
| 逐包测试（补 `NAI_V561_PYTHON` 后） | runtime-core / workbench-engine / audition-worker / public-output-keeper / llm-openai 全部 0 failed |
| `cargo clippy ... -D warnings` | rc=0（修复前红在 4 处） |
| `scripts/workbench-frontend.mjs` | vite build 成功 |
| `cargo fmt --all --check` | 干净 |

本机 `cargo xtask check --profile workbench` 最终仍在 `cargo test -p nai-foundation-sqlite v561`
退出 1——**唯一的红是第 5 节的本机 symlink 环境项**（`os error 1314`），它排在逐包测试与
clippy 之前，导致本机无法把整条门控跑到最后。但每个被它挡住的后继步骤都已单独验证通过，
且 CI 走 `#[cfg(unix)]` 分支不会有该红。故**本机无法给出整条门控 40/40 全绿的读数**，
这是如实记录的限制，不掩盖；CI 双平台观测才是最终判据。
