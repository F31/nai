## 1. 无人值守安全与证据台账纯逻辑
- [x] 1.1 新增纯 Rust `v561_unattended_safety.rs`：五项启动前闭世界校验、固定硬截止与媒体租约、注入时钟驱动、故障注入到期静音与延迟记账。
- [x] 1.2 实现静音后恢复重检（前提与 epoch）、核验通过仍保持静音与显式重新武装递增 epoch、硬截止终态不可恢复、心跳续租不能推迟硬截止。
- [x] 1.3 实现人工例外超时与预算耗尽预设出口（跳过/备用/结束）、本场批量授权、禁止自动付费重试、调用完成/失败/未知费用分别记录。
- [x] 1.4 新增纯 Rust `v561_session_evidence.rs`：场次与策略版本、请求事件阶段、五层闭世界、单条请求追踪、调用与失败分别计数、未知费用形态与脱敏导出。

## 2. 宿主接线、UI04 与证据
- [x] 2.1 宿主接入两项本地 CAS 设置持久化与 `v561_unattended_safety`、`v561_session_evidence` 命令面；UI04 增加「无人值守」与「复盘证据」分区，未授权与终态动作显式禁用。
- [x] 2.2 运行 clippy、桌面串行回归、`--smoke`、前端检查与构建、schema、secrets、OpenSpec 全量校验与 34 ACC 检查。
- [x] 2.3 获准本机验证 S01 设备时钟停止、模型卡死、数据库锁、无人响应、硬截止与恢复重检的真实场次并记录静音延迟；完成 S02 复盘核对实际调用、失败、费用、脱敏与证据范围，并以回滚演习确认新增事实不丢失；无真实证据时保持待验证，不勾选归档。2026-12-27 实测：`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-p6-safety-evidence-real.mjs --out target-windows/tmp/v61-p6-safety-real` 在真实桌面宿主（隔离数据根、WebView2/Tauri invoke、真实墙钟、3 次 `taskkill`/重启）**346 项检查全过**；S01 五类故障注入静音延迟 242–265 ms、硬截止 439 ms 终态、租约 301 ms、过期心跳 297 ms、重启后过期武装租约 4714/2547 ms、恢复重检与显式武装递增 epoch、例外 `end`（331 ms）/`skip` 与预算 `fallback`/`end`、未授权批量与付费重试拒绝、调用完成/失败/未知费用分别计数；S02 场次 `ev-p6-1` 13 事件 4 请求、五层仅 `simulated,local` 认证、`req-1` 归位 115200 样本与混合费用、`req-2` 失败于 `sampled`、`req-3` 待定、调用 4 笔（¥1.450000 + 2 未知）从不归零、加盐脱敏导出无原始身份且跨重启稳定、`operator-stop` 终止后拒绝新证据；回滚演习以 `v561_memory rollback` 确认撤销最近条目同时已播事实、S01/S02 事实不丢失并跨重启回滚通过；期间修复预检键 `authorization` 与存储明文密钥守卫冲突、记忆 `previous` 快照未持久化两处宿主缺陷。归档于 `openspec/changes/archive/2026-12-28-add-unattended-safety/`。详见 `docs/reports/2026-12-27-v61-p6-unattended-real.md`。
