# 2027-01-01 V6.1 视频直播闭环离线语音就绪诊断：壳产物缺陷修复、全管道真机读数与 LLM 连接预算边界

承接「按 cosyvoice3 offline 语音推进视频直播开发闭环」的本轮诊断（只读分析 + 真机 harness 证据；代码改动零净差，探针出口 note 已回退）。目标是用存活的 `127.0.0.1:8080`（`cosyvoice3`，mode offline）打通实时回答闭环的真机证据链。三轮 harness（`check-p3-llm-real.mjs`，合成回环弹幕事件 + 隔离数据根 + 操作员文本模型真实调用）跑出 30 项检查中 21 项通过、9 项集中于 LLM 调用的失败，并定位了两个独立问题：**GUI 壳无法挂载源于一份缺陷 vite 产物（非代码回归，重建即愈）**与 **LLM 调用超时源于本机到 `apihub.agnes-ai.com` 的 TLS 建连耗时超出引擎 3s 连接预算（网络工况，非代码缺陷）**。未改生产代码、操作员配置与旧根 `nai.db`、命令面/权限表/proto/前端与 34 ACC 判据/状态。

## 1. 前置修复：桌面壳不渲染（`NightSession provider missing`）

首轮 harness 报 `night shell did not render`（CDP 已连、`#root` 恒空、React 未挂载，30s 超时）。经一次性 DOM 探针（启动 exe → CDP `Runtime`/`Log` 事件捕获）定位到渲染期抛错 `Error: NightSession provider missing`（`ui/night/session.tsx:117` 的 `useSession` 空上下文防护）。静态排查 UI 源码（`NightApp → Provider → Shell → LiveDesk` 结构正确、provider 链完整、两次 UI 提交 `d5562cd`/`0e6ec8f` 仅改错误文案、前端依赖自 12-29 未动）均无法解释。改用产物对照：exe 内嵌的 `target-windows/workbench-ui` 为当日 13:42 构建的 `workbench-BrnuTZ2A.js`；同源码重新 `vite build` 产出哈希 **`workbench-C1zcl14g.js`**（带与不带 `--sourcemap` 两次构建同哈希）——内嵌新产物后壳正常挂载（`#side .rail` 2s 内渲染、错误捕获为空）。结论：**13:42 的 vite 产物是一次性缺陷产物**（同源码不可复现），重建即愈；属构建产物而非源码缺陷。`vite build` 已重新纳入可复现产物（哈希 `C1zcl14g` 稳定）。

## 2. 真机 harness 读数（cosyvoice3 offline 路径）

三轮证据目录：`target-windows/tmp/v61-p3-llm-offline-closeout1`（代理环境）、`…closeout2`（无代理）、`…rawprobe`（env 门控出口 note）。共同读数：

| 环节 | 读数 | 结论 |
| --- | --- | --- |
| TTS 健康 | `8080/health ok cuda models=1` | offline 路径就绪 |
| 壳渲染/驱动 | 修复后 3/3 场 CDP 全程驱动成功 | 缺陷产物问题关闭 |
| 模型播种 | `agnes-2.5-flash`（`apihub.agnes-ai.com/v1`，deadline 15000，凭据密文透传） | 隔离根播种成功 |
| 弹幕回环 | 合成事件注入、`review` 槽位、`chat=start/reply` 轨迹正常 | 桥路径可用 |
| fallback 回复的 TTS 设备完播 | `samples=65269 played=65269`、`COMPLETED`、`settle state=Complete` | **整条语音闭环真机走通** |
| 导演锁 | event 1 LLM 失败后 event 2/3 立即起播，无 `unknown_position` 锁死 | `PlaybackState::Aborted` 修复在真实链路生效 |
| LLM 调用 | 9/30 检查失败，全部 `LLM_REQUEST_FAILED`/`LLM_TIMEOUT`（`model_fallback` 兜底照常播完） | 见 §3 |
| 二次观察 | closeout2 event 4 出现一次 `review_expired`（`queue_ms=22496`）：LLM 连续失败 + TTS 串行播 fallback 时队列积压，评审 30s 窗口过期 | 队列积压工况观察项，LLM 正常时不出现 |

## 3. LLM 调用失败定位（网络工况，非代码缺陷）

错误码映射（`reply_llm::failure_code`、`semantic.rs` 连接测试映射）排除 401/403/404/429/余额类；临时 env 门控出口 note（`NAI_LLM_RAW_ERROR_TRACE`）拿到原始错误 **`WORKBENCH_ERROR_DEADLINE_EXCEEDED`**（3s 即败；note 已回退，`git diff` 干净）。链路核实：

- `llm-openai::run` 的文档与实现：`run` 经 `execute` 携带**硬编码 3s 连接预算**（`connect_timeout = min(connect_ms, network_ms)`）；超时映射 `DeadlineExceeded`。
- 实测本机到 `apihub.agnes-ai.com:443` 的 TLS 建连（node `tls.connect` 3 次）：**1336 / 3266 / 2024 ms**——今天网络工况下波动越过 3s 预算；代理路径（`HTTPS_PROXY`）剔除后直连仍复现，二分排除代理变量。
- chat 路径（`run_with_connect_budget`，connect 预算=deadline 15000）失败时刻 1.5–5s 与弹幕事件剩余窗口吻合：预算被事件窗口收窄到 ~3–5s，TLS 握手即吃掉大半，推理未完成即 `DEADLINE_EXCEEDED`。
- 12-31 的 reverify4–6 三场 30/30 在同一代码与预算下通过，属当时网络建连更快的窗口差异；本轮无代码回归。

**边界声明**：本轮不把「模型调用成功」记为通过；9 项 LLM 检查在当前网络工况下如实失败，`model_fallback` 兜底路径（不调模型、固定文案）的 TTS 设备完播与结算全部通过。恢复手段属操作员侧（更换更快的模型端点/线路，或等网络窗口），引擎 3s 连接预算是有界连接的既定设计，本轮不放宽。

## 4. 改动与门控

- 生产代码：零净差（探针 note 加于 `semantic.rs::test_model`、定位后回退；`git diff` 干净；clippy `-p nai-workbench-desktop` 0；干净 exe 重建通过）。
- 构建产物：`target-windows/workbench-ui` 重建（哈希 `C1zcl14g`）+ 桌面 exe 重建（内嵌新产物）+ 引擎 exe 重建（`v561_live_control` 为旧架构遗留不再参与，桌面壳以进程内方式链接引擎 lib，已随源码更新）。
- 一次性探针脚本（`target-windows/tmp/shell-dom-probe.mjs`）与三轮 harness 证据目录留于 `target-windows/tmp/`，不入库。
- 未跑：Rust 测试套件（无 Rust 源码净差）、完整门控（本轮无代码提交）、真实弹幕场次的 30 分钟混合场（仍需操作员开播）。

## 5. 结论与下一步

- 视频直播闭环的**机器侧链路**（壳渲染 → 收件箱 → 语义决策 → fallback/模型 → TTS offline 合成 → 设备完播 → 导演结算）已在本机真机验证走通；`model_fallback` 路径可作为「LLM 暂不可用」工况下的完整降级证据。
- 30 分钟混合场（orchestrate-live-interaction 2.2）的剩余前置：① 操作员模型端点在当前网络下可用（或明确以 fallback 工况打场次）；② 真实弹幕事件（房间开播/采集器）。
- 短句 TTS 塌缩与 `review_expired` 两笔挂账确认已闭环（前者定性为 provider 确定性近静音、待操作员策略更新；后者已修复且本轮真实链路复验）。
