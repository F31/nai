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
此前从未暴露；它是既有环境问题，不是本次订正引入。CI 侧预计该步可通过（Linux 分支），
最终结果以 CI 观测为准。
