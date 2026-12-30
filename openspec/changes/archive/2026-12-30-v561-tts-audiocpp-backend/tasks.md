## 交付顺序

- [x] 1. `nai-runtime-core::tts` 增 `audiocpp_local` profile 与校验，补单元测试（回环/路径/语言/拒绝面）。
- [x] 2. `adapters/llm-openai`：`tts.rs` 对 audiocpp profile 放宽空 voice；`qwen.rs` 合成兼容空 voices 表；cosyvoice multipart 协议面删除，`cosyvoice.rs` 保留为共享类型宿主（Config 改 tagged `ProviderSpec` 枚举，双 provider 并存/旧形状解析期拒绝）。
- [x] 3. `workbench-engine` 派发切换：voice 准备/流式音频/试听控制在 audiocpp 变体下走一次性合成包装；桩服务器集成测试按 `/v1/audio/speech` 形状。
- [x] 4. 配置面与默认值：workbench-desktop 设置页 Draft/校验/健康检查；两处默认配置写入；旧配置文件拒绝解析的回归测试。
- [x] 5. 验收 harness 与相关夹具同步新配置形状（含 `NAI_SAME_ROOM_PROGRAMS` 真实子进程拓扑修正与 600s 阶段窗口）；`cargo xtask schema --check`、fmt/clippy、前端 typecheck。
- [x] 6. 实机同场验收 run06–run14：audiocpp 合成、设备完播、中途停止两条评论证据。**已闭合：2026-12-30 run14 真实房间评论两阶段通过（`COMPLETED played=121467 samples=121467`、`SOFTWARE_STOPPED stop_ms=86`，1 passed; 0 failed），见 docs/reports/2026-12-30-v61-tts01-run14-passed.md；run06–run13 空窗/夹具缺口记录见同目录 run07/run08/run10/run11 报告。**
- [x] 7. 账本：docs/reports 实测报告 ✓、development-plan.md ✓、AGENTS.md 插条 ✓；`ACC-V561-TTS-01` 已按 run14 实机证据登记 `passed`；变更已归档至 `openspec/changes/archive/2026-12-30-v561-tts-audiocpp-backend/` 并落地主规格 `openspec/specs/tts-audiocpp-backend/spec.md`。

## 约束

- 不保留 cosyvoice multipart 兼容层；回滚方式为 git revert。
- 不修改 ACC 状态预先升级；证据不全的项保持 pending/Blocked。
