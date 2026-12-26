## 1. 纯导演模块
- [x] 1.1 新增 `v561_live_director.rs`：归一化 `DirectorPolicy`、`DirectorRequest`/`Permit`、`PlaybackState` 与纯 `LiveDirector` 状态机，单一许可、幂等请求、epoch 与撤权。
- [x] 1.2 虚拟时钟单测覆盖 257 条突发、第三次互动、60 秒边界、30 秒保护、过期、接管、截止、迟到结果与部分/未知回执。

## 2. 宿主接线与回归
- [x] 2.1 将 `narration_ready`、`advance_narration` 与回执结算接入导演仲裁，更新饥饿判据对应测试，保持设备取消与租约语义。
- [ ] 2.2 将自动社交与回复候选接入导演许可（待 P3 实施包补齐并做真实混合场证据）。
- [ ] 2.3 运行 fmt/clippy、桌面定向与回归、`--smoke`、`cargo xtask check --profile workbench` 与 `node scripts/check-v561-registry.mjs`，记录真实读数并观测 CI 后勾选、归档。
