# 报告：S2 收口——桌面存储使用改道 engine `shell_storage` 装配层门面（2027-01-01）

对应 [ADR 0231](../adr/0231-shell-storage-engine-facade.md)。执行 ADR 0230 之后例外清单的最后一块，完成后 S2 判据②（桌面去五 crate 直连）达成。

## 实施

- **首试被守卫拦截（记录在案）**：按 ADR 0229/0230 先例建 host `persistence` 门面，架构守卫报「域 crate crates/nai-workbench-host 不得依赖 nai-foundation-sqlite」——`FORBIDDEN_DOMAIN_DEPS`（ADR 0149 分层决策）禁止域 crate 绑存储实现，与 audio-cpal/llm-openai（不在域禁令内）不同。已完整撤销 host 侧改动。
- `apps/workbench-engine/src/shell_storage.rs`（新增约 30 行）：`pub use nai_foundation_sqlite::{studio, workbench_store}` 原样再导出 + TypeId 同源自测；engine `lib.rs` 注册。依据 ADR 0149「engine 负责装配」，桌面本就链接 engine lib，零新增 crate、零守卫禁令改动。
- 桌面 6 文件（chat/mod.rs、faq_catalog.rs、video_library/mod.rs、visual_settings/mod.rs、voice_library/mod.rs、workbench.rs）import 改 `nai_workbench_engine::shell_storage::…`，76 处符号使用零改动。
- 桌面 `Cargo.toml`：移除 `nai-foundation-sqlite` 直连与 `nai-llm-openai` 死声明（上轮代码归零后漏摘的 Cargo 声明）。
- 守卫：`DESKTOP_ADAPTER_EXCEPTIONS = []`（10 文件 44 处 → 0）；红线测试改写为「清单清空冻结」形态（冻结 0 + sqlite/llm 直连样例必须报错）。

## 库存变化

| 指标 | 摘除前 | 摘除后 |
|---|---|---|
| 例外文件 | 6 | **0**（清单清空） |
| 桌面引用总数 | 6 | **0**（`nai_llm_openai` 0 / `nai_foundation_sqlite` 6→0 / `nai_audio_cpal` 0） |
| 桌面适配器 Cargo 直连声明 | 2（sqlite、llm） | **0** |

**S2 判据②达成**：桌面源码零五个底层 crate 直连（判据① studio 零 host 引用已于红线轮达成；判据③双 lock 合并另轮推进）。

## 门控读数

| 门控 | 读数 |
|---|---|
| engine `--lib`（shell_storage 过滤） | 1/0（TypeId 同源自测） |
| 桌面 `cargo test` | **79/0/6** |
| clippy（engine/桌面） | 0 |
| rustfmt | 新文件 clean（engine 既有 31 处遗留与 HEAD 一致，不属本轮） |
| 架构守卫 | 通过（38 命令 / 例外 **0** / 490 历史路径） |
| 红线自测 | 20/20 |
| 依赖边界 | 18 包 |
| ACC | `3 passed / 1 blocked / 30 pending` 未改 |
| OpenSpec | 207/0 |
| 凭据扫描 | 4,001 文件 0 诊断 |
| frontend-gate | 通过 |
| `git diff --check` | 干净 |

桌面 `Cargo.lock` 同步（移除两条适配器直连边）；根 lock 未变（engine 原有 sqlite 边）。

## 残余与未运行

- 残余：S2 判据③双 `Cargo.lock` 合并未做；设置持久化/资产导入的完整 trait 端口化（`SettingStore` 等抽象 + 非 SQL 替代实现）另行记账，不属 S2。
- 未运行：`xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）、验收 Python、`p3-*` 真机、数字人端到端、CI。本轮未做真实 SQLite 数据迁移验证（改动是纯调用路径包装，桌面 79 条离线用例覆盖设置持久化/目录/资产导入行为）。

## 下一步

单 `Cargo.lock` 合并（S2 判据③，最后一项）；随后 S2 收口复核与「storage 端口化」开新账。
