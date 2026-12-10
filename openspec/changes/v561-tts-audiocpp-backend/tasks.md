## 交付顺序

- [x] 1. `nai-runtime-core::tts` 增 `audiocpp_local` profile 与校验，补单元测试（回环/路径/语言/拒绝面）。
- [x] 2. `adapters/llm-openai`：`tts.rs` 对 audiocpp profile 放宽空 voice；`qwen.rs` 合成兼容空 voices 表；cosyvoice multipart 协议面删除，`cosyvoice.rs` 保留为共享类型宿主（Config 改 tagged `ProviderSpec` 枚举，双 provider 并存/旧形状解析期拒绝）。
- [x] 3. `workbench-engine` 派发切换：voice 准备/流式音频/试听控制在 audiocpp 变体下走一次性合成包装；桩服务器集成测试按 `/v1/audio/speech` 形状。
- [x] 4. 配置面与默认值：workbench-desktop 设置页 Draft/校验/健康检查；两处默认配置写入；旧配置文件拒绝解析的回归测试。
- [x] 5. 验收 harness 与相关夹具同步新配置形状（含 `NAI_SAME_ROOM_PROGRAMS` 真实子进程拓扑修正与 600s 阶段窗口）；`cargo xtask schema --check`、fmt/clippy、前端 typecheck。
- [ ] 6. 实机同场验收 run06：audiocpp 合成、设备完播、中途停止两条评论证据。**当前状态：基础设施全部就绪并实测（run-02 收件/审核已过，子进程拓扑修正后独立冒烟通过），run-03/04/06 三个窗口事件流充盈但无操作员测试评论——Blocked 于操作员同步，见 docs/reports/2026-12-08-v561-tts-audiocpp-backend.md。**
- [ ] 7. 账本：docs/reports 实测报告 ✓、development-plan.md ✓、AGENTS.md 插条 ✓；ACC-V561-TTS-01 保持 pending（无实机证据）；**归档待任务 6 闭合后进行**。

## 约束

- 不保留 cosyvoice multipart 兼容层；回滚方式为 git revert。
- 不修改 ACC 状态预先升级；证据不全的项保持 pending/Blocked。
