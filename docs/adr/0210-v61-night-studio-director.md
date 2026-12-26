# ADR 0210：采纳 V6.1 夜航工作台与统一播放导演架构

日期：2026-12-26。状态：Accepted（实施架构与 v60-* 归属）；执行基线与 34 ACC 的切换不在本 ADR 授权范围。

依据：[V6.1 完整设计方案](../nai-V6.1-Harness自主直播智能体与数字人平台完整设计方案.md)、[夜航原型](../nai-studio-night.html)、[总规格](../../openspec/changes/implement-v61-night-studio/proposal.md)、[实现设计](../../openspec/changes/implement-v61-night-studio/design.md) 与 [P0 走查](../reports/2026-12-26-v61-p0-review.md)。

## 决策

1. **信息架构**：以场控、方案、智能体、内容、复盘、设置六个入口承载设计表的 16 页；V6.1 方案 §4 的全称是同一六入口的产品命名（直播工作台/直播方案/Harness 智能体/内容中心/运营分析/设置）。同一配置只保留一处编辑器，场控展示摘要与深链。未实现动作禁用并说明原因，不以原型模拟态冒充真实能力。
2. **执行架构**：把「是否应推进主线」与「此刻谁可占用播放器」拆开。`narration_ready` 的审核队列空条件由可测试的仲裁替代：单一有效播放任务、有界连续互动（默认 3 次或 60 秒）后保护主线 30 秒、安全控制始终可抢占、过期/撤权/旧 epoch 零出声、迟到结果只记诊断。
3. **依赖倒置与组件化**：纯 Rust 导演状态机只接收单调时钟与事件快照，输出带截止时间的动作与许可；不依赖 Tauri、WebView、具体设备或模型。宿主装配 `nai-workbench-host::v561_live` 的许可、`apps/workbench-engine` 的讲述/媒体执行与音频设备。各阶段策略参数归一到单一策略结构，避免阈值散落。
4. **契约与证据**：新增快照、命令、许可、取消与回执先改 `schemas/v561/` 源定义并生成，再改 Rust/TS；播放回执归一为已提交、播放中、部分、完整、未知，仅同任务设备正采样数与预期一致且终态成功才记完播。P1–P6 默认纯语音（本机 audiocpp CosyVoice3，127.0.0.1:8080），不加载 FlashHead 视频模型。
5. **与在途 `v60-*` 的归属**：`implement-v61-night-studio` 是跨阶段约束包，不重复定义单项需求；`v60-harness-first-loop`、`v60-live-interaction`、`v60-authorized-room-and-replies`、`v60-live-conversation-modes`、`v60-knowledge-and-memory`、`v60-model-catalog-storage`、`v60-video-settings-and-library`、`v60-release-qualification` 保留各自未结实施项与验收证据边界。每个实施包独立建立 OpenSpec 四件套、严格校验、只写细化增量并引用本包与对应 `v60-*` 编号；一件事只在一处定义。
6. **无向前兼容**：按用户指令不保留旧配置/协议/数据库/ABI 兼容层；切换在空闲且无有效许可时进行，数据库变更先备份并记 journal，回退先停播撤权且保留新增事实与复盘。禁止自动导入旧配置。

## 边界

- V5.6.1 单引擎仍为现行执行基线，`tests/v561/registry.yaml` 34 ACC（2 passed / 1 blocked / 31 pending）不变；产品验收切换需另立 ADR 与实测证据，不以本 ADR 或原型替代。
- ADR 0207（语音优先）、0208（统一桌面入口）、0209（audiocpp 正式 TTS 后端）继续有效；冲突时以现行契约、权限与这三条 ADR 为准。
- 不新增平台直连、云依赖、独立移动端或第二套内核；模拟故障不升级真实设备或平台结论；当前可用提交内存低于 FlashHead 加载前提，音画路径保持显式阻断。
