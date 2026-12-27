## 1. 七域记忆与崩溃断点纯逻辑
- [x] 1.1 新增纯 Rust `v561_seven_domain_memory.rs`：七域闭世界、来源/版本/期限/可用范围、观众三元组隔离与无 UID 临时上下文、CAS `MemoryStore` 端口与显式回滚、已播事实只追加。
- [x] 1.2 实现跨场续讲游标（仅 `Complete` 推进）、纠错/遗忘/过期与 `prefetch_epoch` 递增、范围过滤和旧代次预取失效。
- [x] 1.3 新增纯 Rust `v561_playback_checkpoint.rs`：四类崩溃点注入、清退、`Partial` 部分位置、`Unknown` 显式处置与 `(task_id, epoch)` 去重事务。

## 2. 宿主接线、UI04 与证据
- [x] 2.1 宿主接入本地 CAS 设置持久化与 `v561_memory` 命令面；UI04 增加「记忆」面板，展示七域条目、续讲游标、预取代次与崩溃恢复状态，未知/部分显式禁用自动续播。
- [x] 2.2 运行 clippy、桌面串行回归、`--smoke`、前端检查与构建、schema、secrets、OpenSpec 全量校验与 34 ACC 检查。
- [x] 2.3 获准本机验证 I03 跨场续讲、同名异人、无 UID、跨房、纠错、遗忘与预取失效，并以 D03 四类崩溃点做真实重启/强杀验证；无真实证据时保持待验证，不勾选归档。2026-12-27 实测：`node scripts/check-v561-p5-memory-real.mjs --out target-windows/tmp/v61-p5-memory-real` 在真实桌面宿主（隔离数据根、WebView2/Tauri invoke）**110 项检查全过**；6 次真实 `taskkill`/重启覆盖待合成、合成未播、首采样后、末采样后提交前四类崩溃点（清退、`Partial`/`Partial`、`Unknown` 显式处置、重复回执不重复提交、`restart_epoch=5`），记忆跨重启保持且同名异人/跨房/无 UID/范围过滤/纠错版本/遗忘墓碑/过期清理/预取旧代次失效/仅 `Complete` 推进游标全通过；归档于 `openspec/changes/archive/2026-12-27-persist-story-and-viewer-memory/`。详见 `docs/reports/2026-12-27-v61-p5-memory-real.md`。
