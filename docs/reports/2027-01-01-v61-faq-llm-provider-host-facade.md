# 报告：S2 第三块摘除——FAQ 语义的 LLM 运行与凭据保险库进 host `llm_provider` 门面（2027-01-01）

对应 [ADR 0230](../adr/0230-faq-llm-provider-host-facade.md)。执行 ADR 0229 之后例外清单的第三块摘除，完成后桌面源码对 `nai_llm_openai` 的直连归零。

## 实施

- `crates/nai-workbench-host/src/llm_provider.rs`（新增约 60 行）：
  - `pub use nai_llm_openai::{credential, vault}`——凭据与保险库子模块原样再导出，单一来源零漂移；
  - `endpoint_path(value, allow_loopback) -> Result<String, WorkbenchError>`——转发引擎 URL 校验，返回归一化路径，桌面不再命名适配器 Url 类型；
  - `run` / `run_with_connect_budget`——逐参数转发，返回形状保持 `LlmWorkerResult`；
  - 自测：`endpoint_path_forwards_engine_validation`（回环地址、完整 completions 路径、4 类非法 URL）。
- 桌面 `faq/semantic.rs`：`use nai_workbench_host::llm_provider as llm;`，13 处替换——`credential::{parse×2, store, load, delete×2}`、`vault::{seal_model_key, open_model_key}`、`run×1`、`run_with_connect_budget×3`、`endpoint×1`（改 `endpoint_path`，`url.path()` 改读返回值）；错误码映射与请求预算逐字不变。
- 守卫：`faq/semantic.rs` 摘出例外清单（7 → 6 文件）；红线测试冻结值 7 → 6（注释同步）。
- host `Cargo.toml` 增 `nai-runtime-core` path 依赖（`Operation` 类型转发所需）。

## 库存变化

| 指标 | 摘除前 | 摘除后 |
|---|---|---|
| 例外文件 | 7 | **6**（摘出 `faq/semantic.rs`） |
| 桌面引用总数 | 19 | **6**（`nai_llm_openai` 13 → **0**，`nai_foundation_sqlite` 6，`nai_audio_cpal` 0） |

## 门控读数

| 门控 | 读数 |
|---|---|
| host 编译 + `--lib` | **24/0**（新增 1 条 `endpoint_path` 转发测试） |
| 桌面 `cargo test` | **79/0/6**（faq/semantic 的目录、凭据、聊天决策等离线用例经门面逐字通过） |
| clippy（host/桌面） | 0 |
| 改动文件 rustfmt | 新文件 clean；既有 9 处遗留与 HEAD 完全一致（`audition_supervisor`/`live_supervisor`/tests 等，不属本轮） |
| 架构守卫 | 通过（38 命令 / 例外 **6** / 490 历史路径） |
| 红线自测 | 20/20 |
| 依赖边界 | 18 包 |
| doc-links | 22/22 |
| ACC | `3 passed / 1 blocked / 30 pending` 未改 |
| OpenSpec | 207/0 |
| 凭据扫描 | 3,998 文件 0 诊断 |
| frontend-gate | 通过 |
| `git diff --check` | 干净 |

两份 `Cargo.lock` 同步（host 依赖列表增 `nai-runtime-core` 边，传导桌面 lock）。

## 残余与未运行

- 残余：例外清单 6 文件 6 处，全部为 `nai_foundation_sqlite`（`DataRoot` 持久化句柄穿透 + 三个 Store 装配点，需端口设计单独记账）；双 lock 未合并；ADR 0226 的真实机器 warmup 场次、ADR 0225 的慢速工况复采仍遗留。
- 未运行：`xtask test --suite contracts`、`schema --check`（缺 protoc 3.21.12）、`--suite kernel`（缺 `NAI_AVATAR_PYTHON`）、验收 Python、`p3-*` 真机、数字人端到端、CI。本轮未对真实 LLM 服务点按（改的是调用路径包装，桌面离线用例覆盖错误码映射与目录/凭据行为）。

## 下一步

`nai_foundation_sqlite` 6 处的端口设计（`DataRoot` 门面 + `SqliteLibraryStore`/`SqliteSevenDomainMemoryStore`/`SqliteStoryStore` 装配注入点），摘出后例外清单清零；随后单 lock 合并（S2 判据③）。
