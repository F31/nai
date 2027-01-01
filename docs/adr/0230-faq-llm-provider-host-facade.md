# ADR 0230：S2 第三块摘除——FAQ 语义的 LLM 运行与凭据保险库进 host `llm_provider` 门面

- 日期：2027-01-01
- 状态：已采纳
- 关系：继续 [ADR 0229](0229-tts-provider-host-facade.md) 的例外清单摘除；沿用 [ADR 0227](0227-desktop-adapter-redline.md) 的红线与只减不增清单

## 背景

例外清单 7 文件 19 处中，`faq/semantic.rs` 独占 `nai_llm_openai` 13 处，是桌面直连适配器的最后一个 LLM 簇，用法分三类：

1. **LLM 运行入口**：`run`（模型连通性测试，固定 3 秒连接预算 + 256 token 上限）与 `run_with_connect_budget`（直播对话、FAQ 选择、故事续写，调用方自定连接预算）——共 4 处。请求/结果形状 `LlmWorkerRequest`/`LlmWorkerResult` 来自 `nai-contracts`，桌面本就不经适配器命名。
2. **凭据保险库**：`credential::{parse, store, load, delete}`（keyring 引用解析与 OS 凭据存取）与 `vault::{seal_model_key, open_model_key}`（按 base_url+model 封装的本地密文）——共 8 处，全部是纯函数转发，桌面自己决定错误码映射。
3. **URL 校验**：`endpoint(base_url, allow_loopback)` 1 处——桌面只用返回 Url 的 `.path()` 判断是否误填了完整 `/chat/completions` 端点。

## 决策

1. **host 新增 `llm_provider` 门面**：
   - `pub use nai_llm_openai::{credential, vault}`：两个子模块原样再导出——凭据与保险库没有需要镜像的数据形状，逐字转发即保持单一来源，桌面调用路径换成 host 名字而已。
   - `endpoint_path(value, allow_loopback) -> Result<String, WorkbenchError>`：转发适配器 URL 校验，返回归一化路径字符串，桌面不再命名适配器的 `reqwest::Url` 类型。
   - `run` / `run_with_connect_budget`：逐参数转发，返回形状保持 `LlmWorkerResult`，桌面原有的错误串映射（`HTTP_401`→`LLM_AUTH_FAILED` 等）逐字不变。
2. **桌面替换**：`faq/semantic.rs` 顶部 `use nai_workbench_host::llm_provider as llm;`，13 处全部改走门面；`validate` 里 `url.path()` 改读 `endpoint_path` 返回值，判断逻辑与 `LLM_URL_INVALID`/`LLM_URL_NEEDS_BASE` 语义不变。
3. **例外清单收紧**：`faq/semantic.rs` 摘出（7 → 6 文件，19 → 6 处）；红线测试冻结值 7 → 6。
4. **剩余 sqlite 6 处单独记账**：`nai_foundation_sqlite` 的 `DataRoot` 持久化句柄穿透与三个 Store 装配点需要整套端口设计，不在本轮范围。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| host 镜像 `credential`/`vault` 的函数签名逐个重写 | 纯转发函数做镜像只制造两处维护点，`pub use` 模块再导出已达目的且零漂移 |
| `endpoint` 直接再导出 `reqwest::Url` 返回类型 | 桌面只需路径字符串；再导出 Url 会把 reqwest 类型泄进桌面签名，门面反而变宽 |
| 把 run 入口包成 host 侧错误映射（返回 `&'static str`） | 错误码映射是桌面命令面的策略（chat/story/faq 各自不同），留在桌面保持职责清晰 |

## 后果

- 桌面源码对 `nai_llm_openai` 的引用归零；例外清单 6 文件 6 处（全部为 `nai_foundation_sqlite`）。
- host 增 `nai-runtime-core` 依赖与 `llm_provider` 模块；模型测试、直播对话、FAQ 选择、故事续写、凭据存取的对外行为（错误码、JSON 形状、请求预算）全部不变；host `--lib` 24/0（新增 `endpoint_path` 校验转发测试）。
- `credential`/`vault` 再导出意味着 host 与适配器同生命周期演进；若未来凭据能力下沉，再导出点单处可改。
