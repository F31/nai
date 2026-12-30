# nai development instructions

本文件只保留长期有效的规则、环境事实与索引。逐轮进展、验收证据、D/W/V48 编号历史一律写入
`docs/development-plan.md` 与 `docs/reports/`，**不要回填本文件**（防止再次膨胀）。
旧版全文已归档到 `docs/agents-history.md`，只供追溯，不构成当前指令。

## 项目与基线

- 项目英文名 `nai`，仓库 https://github.com/F31/nai；命名映射见
  `docs/adr/0001-project-name-and-design-baseline.md`。
- 唯一执行基线以 `docs/design.md` 与 `openspec/config.yaml` 为准：当前为 **V5.6.1 单引擎**
  （FlashHead Lite + audiocpp CosyVoice3 本机服务 + 预录动作 + 本机窗口/OBS；ADR 0193/0195/0209，
  其中 ADR 0209 只替换 TTS 部署实现，ADR 0195 其余约束不变）。
  历史版本只作参考，不拼接覆盖当前基线；基线/架构变更须记录 ADR。
- 实际验收唯一来源是 `tests/acceptance/registry.yaml`（34 ACC，检查器
  `node scripts/check-acceptance-registry.mjs`）；旧 `tests/registry.yaml`（V4.8/164 ACC）是只读归档，
  不构成本基线门槛。局部实测不授予整项通过。
- 不向前兼容旧数据库/配置/协议/ABI/形象与动作包；旧资产只经显式手动导入。
  单数据根、单操作员、单直播间、单当前形象。
- 非主线：多工作区/多用户/角色/审批/预算账本/outbox/审计哈希链；LiveAct、双引擎/热备、
  平台官方 connector、RTMP/虚拟摄像头主线、3D/全身。

## 工程铁律

- 保持统一稳定内核；能力预设（Lite/Standard/Pro）与部署配置（Local/Hybrid/Distributed）分离，
  不创建多套核心实现。
- LLM 使用 API；TTS 为本机 audiocpp CosyVoice3 常驻服务（GGUF Q8，ADR 0209）；数字人渲染为独立 Python/PyTorch worker
  （FlashHead），这是有意的跨进程设计，未测量前不得强行改 ONNX/TensorRT。模型/服务不可用时
  如实 Unavailable/Blocked，不以假数据或本地替代掩盖。
- 契约先行：先改 `schemas/` 并生成契约，再改消费者。跨语言消息用 Protobuf，配置/清单用
  JSON Schema，HTTP 用 OpenAPI；生成代码不得手工修改。
- kernel 不依赖具体插件、Tauri 或平台 SDK；插件实现之间禁止直接依赖；composition root 负责装配。
- 所有队列有界，调用有 deadline/cancellation；播放复检 session、epoch、审批对象哈希、事实版本
  和租约。未知平台能力不可视为已授权；守门缺失拒绝外发，模板与缓存同样须门控。
- 控制与媒体分离；PCM/帧不经 JSON/Base64 控制总线。P0 静音不等待普通网络、数据库或模型锁；
  媒体独立执行失联租约静音。
- 进程内模块没有原生故障隔离；SDK/GPU/第三方代码按声明宿主隔离。签名不等于安全，路径、凭据、
  IPC 与宿主权限必须实际执行。
- 程序/模型升级仅在维护窗口激活；迁移须有一致备份、journal、兼容范围与崩溃恢复；
  回滚不得静默丢弃提交后的新事实和审计。
- mock 仅用于 tests 或明确演练；SDK/模型/授权/凭据缺失时保留显式 Unavailable/Blocked，
  不可用假数据给真实集成或认证标 Passed。
- Local 不要求云主机、Redis/NATS、独立向量服务或 Kubernetes；新增常驻依赖须记录需求、
  资源/维护成本及适用部署 profile。
- 自动回复须走合规基线 + 运营者规则 + 输出守门；屏蔽词/违规/超限如实标记，
  不以“已回复”掩盖。
- 不提交密钥、许可不明的权重/素材、生产观众数据或大型生成产物。

## 流程与验证

- OpenSpec SDD：每轮先建 proposal/specs/design/tasks，`pnpm exec openspec validate <change> --strict`
  通过后实施；验证后勾选、归档。格式校验不替代编译、测试或认证。`openspec/config.yaml`
  为项目上下文，`openspec/specs/` 为已归档增量规格。
- 每轮选择完整可验证的任务，运行匹配范围的检查，并更新 `docs/development-plan.md` 顶部与
  `docs/reports/`。状态区分实现/实测/Blocked/NotApplicable；未实现保持未开始，不能冒充外部阻塞。
- 状态机、迁移、IPC、媒体取消须有有意义的测试；发布组合执行完整 T/E/U 门槛。
  Linux/WSL 逻辑检查不替代 Windows 安装、设备、SDK 或 GPU 验收。
- 性能优化先写 Amdahl 上限，<5% 差异按噪声处理；profiling/探针实验只产 `docs/reports/` 报告，
  触及 34 ACC 的切片才走完整 OpenSpec。
- 真实付费调用：记录实际调用/失败与 known/unknown 费用，不自动重试；高额或批量付费另行确认。
  用户已授权常规开发/验收直接调用已配置的 LLM/TTS（优先本地服务），须遵守预算与有界调用。
- 图谱/静态分析（Graphify/CodeGraph）只作导航；结论回到源码、契约与定向测试，不据此升级验收。

## 本机环境（Windows + WSL）

- 构建缓存与产物统一放 `E:\projects\nai\target-windows`；先 dot-source
  `scripts/use-project-build-cache.ps1`；`live-auto-build`、`live-auto-runtime`、`tool-cache`
  不得被清理任务删除。工具链固定 Rust 1.96.0（含 rustfmt/clippy）、Node 22.23.1、pnpm 8.15.0。
- 契约生成需 protoc 3.21.12；完整 C++ suite 另需同版 libprotobuf。
- 桌面工作台只能在 Windows 构建/测试（webkit/rfd）；WSL 只能跑主 workspace crate。
  WSL 里 `pnpm run build`（vite）因 rollup native 绑定失败属正常，UI 构建走 Windows 脚本。
- 测试/构建 exe 偶发 `LNK1104`（宿主/杀软瞬时占用）：先重试，不要改代码；必要时先结束残留
  `nai*` 进程。Windows 可用提交内存不足时并行 rustc 会崩（0xc0000409），改单作业。
- Windows bin 串行测试脚本：`target-windows/tmp/win-desktop-serial.ps1`（日志 UTF-16LE，
  `iconv -f UTF-16LE` 读取）；PowerShell 全路径
  `/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe`。
- danmaku 直连：事件流默认 `127.0.0.1:8796`，端口被占用时顺延；端口文件经
  `NAI_DANMAKU_EVENT_PORT_FILE` 或 `NAI_DANMAKU_ROOT/logs/.event_port` 发现，失败回退顺延窗口。
  NAI 只消费 danmaku v1 信封，礼物仅 `settled=true` 结算事件致谢；不修改 danmaku 仓库。

## 常用命令

```bash
cargo xtask check-deps
cargo xtask check --profile workbench     # 现行工程门控；portable/windows-local/full 已退役
cargo xtask check --golden [--dir <path>]
cargo xtask check --secrets
cargo xtask schema [--check]
cargo xtask test --suite contracts|kernel|hosts|session
cargo test --workspace --offline
pnpm check:workbench-frontend
node scripts/check-acceptance-registry.mjs
pnpm exec openspec validate <change> --strict
```

`check --profile portable|windows-local|full` 返回 `LEGACY_PROFILE_RETIRED`：不要引用为可用门控。
其他 suite/认证/打包任务未实现，执行前核实 `cargo xtask help`；不可添加空成功占位。

## 文档索引

- 滚动账本与状态：`docs/development-plan.md`；逐轮证据：`docs/reports/`。
- 工具链与门控：`docs/engineering.md`；契约：`docs/contracts/README.md`；内核：`docs/kernel.md`；
  宿主/IPC：`docs/hosts.md`；会话/媒体：`docs/session.md`、`docs/media.md`；控制：`docs/control.md`；
  知识：`docs/knowledge.md`；Provider：`docs/provider.md`；升级/部署：`docs/upgrade.md`、
  `docs/deployment.md`；平台/模型：`docs/platform.md`、`docs/models.md`；
  图谱：`docs/codegraph.md`；性能预算：`docs/performance-budget.md`。
- 历史轮次明细（D01–D15、W02–W108、V48 及更早）：`docs/agents-history.md`（只追溯）。
- 进行中的 change 见 `openspec/changes/`：未归档 = 未验收；不要以报告代替登记。
