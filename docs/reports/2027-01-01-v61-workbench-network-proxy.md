# V6.1 报告：工作台网络代理设置（ADR 0233）

日期：2027-01-01 · 范围：桌面壳 + 适配器 + UI · 结论：功能落地并端到端验证；操作员侧剩余卡点已转移到 agnes-ai 服务端 500

## 交付面

| 层 | 改动 |
|---|---|
| `adapters/llm-openai` | 新增 `run_via`/`run_via_connect_budget`（proxy 参数）与 `validate_proxy`；显式代理先 `no_proxy()` 再 `Proxy::all`（设置即权威）；回环目标始终直连；+4 测试（校验、无效代理不发起、回环绕过直连——死代理端口下回环请求仍成功） |
| `nai-workbench-host::llm_provider` | 门面新增三个转发函数，桌面零适配器直连（红线不变） |
| `nai-foundation-sqlite::workbench_store` | `WorkbenchSetting::NetworkProxy` → `workbench.network_proxy`（存量库零迁移） |
| 桌面 | 新模块 `proxy.rs`；`network_proxy` 命令（Read/Save）+ 校验；7 个 LLM 调用点全部从设置行装载代理 |
| 命令目录 | `schemas/workbench/commands.json` 38→39 条；`permissions/workbench.toml` 由目录工具再生（守卫拦下一次漂移后修正） |
| UI | 设置 → 模型 → 文本模型页新增「网络代理」卡片；`PROXY_URL_REQUIRED`/`PROXY_URL_INVALID` 错误文案 |

## 门控读数

适配器 43/0（+4）、host --lib 24/0、桌面 81/0/6（+2）、clippy 0、架构守卫通过（命令目录 39：注册/manifest/授权三面对齐）、红线自测 20/20、依赖边界 19 包、OpenSpec 207/0、凭据扫描 4,007 文件 0 诊断、ACC `3 passed / 1 blocked / 30 pending` 不变、`git diff --check` 干净。engine 142/2（缺 `NAI_AVATAR_PYTHON` 既有边界）、sqlite 212/1（符号链接测试需 Windows 特权 code 1314，既有环境边界，均与本轮无关）。

## 端到端验证（一次性探针：隔离根 + 操作员模型 + 命令面真实调用）

- `network_proxy` save/read 往返：`{"enabled":true,"url":"http://127.0.0.1:7890"}` 持久化成功；
- `test_model` 代理开/关出现**不同失败签名**（开：`LLM_TIMEOUT`——请求经代理隧道进入 3 s 预算等待；关：`LLM_REQUEST_FAILED`——直连即败）：代理链路真实生效；
- 本轮早些时候的窗口里两条路径都拿到过服务器 **HTTP_500**（假密钥对照为干净 401，1.9 s）——网络通路已恢复过、服务端在拒：**剩余卡点在 agnes-ai 账户/模型侧**（密钥有效性、模型 ID、余额），需操作员控制台核对。

## 两个环境发现（非代码回归，均已在 HEAD 复现）

1. **WebView2 隔离方式切换**：`LOCALAPPDATA` 重定向 + `--remote-debugging-port` 在本机当前状态下稳定触发 `0x8007139F`（壳起不来）；改官方 `WEBVIEW2_USER_DATA_FOLDER` 后稳定。已把 5 个 p3 harness 脚本统一切换。
2. **DNS fake-IP 中继波动**依旧（1.3–3.3 s vs 3 s 连接预算）；代理设置正是给操作员的对策——在本机代理客户端的出口稳定时开启即可绕开 fake-IP 直连的不稳定中继。

## 遗留与后续

- 引擎侧 `reply_llm`（live/control 路径）代理支持：待 live-session 配置 schema 下一次演进时跟进（ADR 0233 已登记）。
- agnes-ai 500：操作员侧核对后，用设置里的「测试模型连接」或探针复验即可转绿。
