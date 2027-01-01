# ADR 0233: 工作台网络代理设置（外部请求可经显式代理访问）

日期：2027-01-01 · 状态：已实施并推送 · 关联：ADR 0230/0231（门面）、ADR 0232（单 lock）

## 背景

当期诊断（报告 2027-01-01-v61-live-loop-offline-readiness.md 与本轮跟进）确认：操作员全机 DNS 被代理 TUN（fake-IP 段 198.18.0.0/16）劫持，到外部模型端点（apihub.agnes-ai.com）的 TLS 建连经中继后为 1.3–3.3 s 波动，正卡在 `llm-openai::run` 硬编码 3 s 连接预算边缘——同一端点、同一配置在不同网络窗口时好时坏（12-31 三场 30/30 vs 今日 9 项全败）。reqwest 客户端默认读环境代理，但本机环境代理指向的 56300 中继并不稳定，且 TUN 在 IP 层拦截使 env 代理形同虚设。操作员需要一个**工作台内的显式代理开关**：开启后外部请求走指定代理（本机代理客户端通常自带稳定出口与真实 DNS）。

## 决策

1. **代理是机级网络设置，不是模型参数**：新增 `WorkbenchSetting::NetworkProxy`（key `workbench.network_proxy`，value `{"enabled":bool,"url":string}`），不进 proto（`LlmWorkerRequest` 在 generated 契约内，冻结不动），以适配器函数签名传递。
2. **适配器新增入口、旧签名零改动**：`llm-openai` 新增 `run_via`/`run_via_connect_budget`（末位 `proxy: Option<&str>` 参数）与 `validate_proxy`（http/https、有 host、无 query/fragment、≤256 B、允许 userinfo）；`run`/`run_with_connect_budget` 委托为 `proxy=None`，engine 与既有调用方零改动。显式代理生效时先 `no_proxy()` 清掉环境代理再 `Proxy::all`，设置即权威；**回环目标（127.0.0.1/::1/localhost 的 http）始终直连**——本机 TTS、本地模型不因全局代理被劫持。
3. **host 门面同构转发**：`llm_provider` 新增 `run_via`/`run_via_connect_budget`/`validate_proxy`，桌面不命名适配器 crate（S2 红线不变）。
4. **桌面命令面**：新增 `network_proxy`（Read/Save），catalog（schemas/workbench/commands.json，38→39 条）、生成权限 `permissions/workbench.toml`、capability 不变（走 `allow-voice-control` 组）；desktop 新增 `proxy.rs`（State/Action + `proxy()` 取值）。LLM 四个出口（test_model/chat/story_completion/search_with）全部穿参，7 个调用点从设置行装载。
5. **UI**：设置 → 模型 → 文本模型页新增「网络代理」卡片（开关 + 地址 + 保存），错误码 `PROXY_URL_REQUIRED`/`PROXY_URL_INVALID` 中文化。

## 实施中拦截与修正

- **守卫拦住权限漂移**：commands.json 更新后守卫报 `workbench.toml` 不一致——按目录工具 `node scripts/workbench-commands.mjs --write` 重新生成（39 条命令），守卫恢复通过。目录即唯一真源的机制有效。
- **clippy 8 参上限**：`chat` 加代理参数后触顶，按代码库既有先例加 `#[allow(clippy::too_many_arguments)]`。

## 端到端验证与两个环境发现

一次性探针（隔离根 + 操作员模型 + 命令面真实调用）验证：`network_proxy` save/read 往返成功；`test_model` 代理开/关产生**不同失败签名**（开：经代理隧道进入预算等待；关：直连即败）——代理链路真实生效。另发现：

1. **WebView2 `LOCALAPPDATA` 重定向 + `--remote-debugging-port` 组合在本机当前状态下稳定触发 0x8007139F**（壳起不来），HEAD 代码同样复现（非本轮回归）。改用官方 `WEBVIEW2_USER_DATA_FOLDER` 隔离后稳定可用——已把 5 个 p3 harness 脚本的隔离方式统一切换，harness 机器面恢复。
2. **网络窗口与服务器侧状态持续波动**：同一时刻直连路径从 DEADLINE_EXCEEDED 变为 HTTP_500（服务端响应到达、被网关拒），假密钥对照为干净 401——500 属 agnes-ai 账户/模型侧问题（密钥有效性、模型 ID、余额），需操作员在其控制台核对；工作台侧错误映射正确（HTTP_500 → LLM_REQUEST_FAILED 兜底）。

## 被否备选

- 把代理字段塞进 `LlmWorkerRequest`：动 generated proto 契约，否。
- 代理设置挂在文本模型 catalog 内：语义错位（网络是机级配置），且 catalog `deny_unknown_fields` 会破坏存量配置兼容，否。
- 引擎侧 `reply_llm`（live/control 直连路径）同步接代理：需动 live-session 配置 schema，**登记为后续项**——当前桌面壳路径（收件箱 chat/FAQ/试听/故事）已全覆盖，引擎路径在下一次 live 会话配置演进时跟进。

## 后果

- 外部请求代理化成为操作员可自助的网络手段；3 s 连接预算不放宽（有界连接设计不变）。
- 新增设置行 `workbench.network_proxy`；存量库无该行为关闭态，零迁移。
- harness 机器面对 WebView2 隔离方式完成一次口径统一（WEBVIEW2_USER_DATA_FOLDER）。
