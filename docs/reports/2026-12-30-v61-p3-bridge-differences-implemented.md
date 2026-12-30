# 2026-12-30 V6.1 P3 桥差异落定：欢迎 10 分钟冷却、HTTP 行 `display`、订阅桥 `remember_gifters` 与 ACC 措辞澄清

针对 [2026-12-28 P3 HTTP 真机报告](2026-12-28-v61-p3-bridge-http-real.md) §4 记录的四项差异，按用户决定执行「实现三项 + 澄清 ACC」：实现欢迎 10 分钟冷却、HTTP 入站行 `display`、`remember_gifters` 覆盖订阅桥；ACC-V561-LIVE-03 的 `/api/events` 措辞按已落地的 `POST /api/danmaku` 澄清（不改实现）。本轮未改生产命令名、权限表、proto、故事验收判据与 34 ACC 状态。

## 1. 实现

### 1.1 同一 UID 欢迎 10 分钟冷却（总规格 I01「欢迎排序」）

- `crates/nai-studio/src/danmaku_bridge/mod.rs`：
  - `WELCOME_COOLDOWN = 600 s`（会话级内存表 `welcome_cooldown: HashMap<String, Instant>`，键为既有哈希 `viewer_key(room, uid)`，不落明文、随 `prune` 过期）。
  - `next_joins` 过滤冷却中的 UID：自动欢迎不再选中同一 UID（包含 `remember_gifters` 优先路径与合并问候分组路径）。
  - 新增 `Bridge::note_welcome(&[u32], now)`；`apps/workbench-desktop/src/bin/inbox_runtime.rs::review_live_comment` 在确认（`confirm`）欢迎提交成功后调用，覆盖主事件与合并成员的 UID。
- 手动 `preview_welcome` 仍允许（操作员显式人工例外），与原 HTTP 真机脚本的 `cooldown.manual_review_exception_previewable` 断言一致。
- 边界说明：冷却为会话级（`stop` 重建桥或进程重启后重置），未落库、未做成可配置项（默认 600 s 常量）。订阅桥对同 UID 同 scope 的进房本来有 1 小时 `seen_viewers` 去重，因此冷却主要作用于 HTTP 桥与跨代次/重启后的同 UID；另外 120 s 内同 UID 重复进房还会被 `previous_activity.joins` 条件拦截，600 s 冷却边界由单测 `welcome_cooldown_skips_same_uid_for_ten_minutes_and_keeps_others` 独立验证（599 s 仍冷却、600 s 解除）。

### 1.2 HTTP 入站行补齐 `display`

- `enqueue_chat` / `enqueue_social` 通过 `record_with_display` 写入与订阅适配器同形的 `display`：
  - 聊天：`{platform:"抖音", kind:"Chat", body:content, nick}`；
  - 进房：`{platform:"抖音", kind:"EnterRoom", body:"进入直播间", nick}`；
  - 礼物：`{platform:"抖音", kind:"Gift", body:"送出 {item} × {num}（{value} 钻）", nick}`（`gift_value` 超上限被丢弃时不带钻数）。
- `display.uid` 对 HTTP 路径保持缺省（`uid: None`，并加 `skip_serializing_if` 让空值不再序列化为 `null`），维持行内不暴露原始 UID 的口径；订阅路径既有 `display.uid` 行为不变。
- `Inbox::prune` 的「展示行常驻」仅对订阅模式（`show_direct_comments`）生效，HTTP 行的 30 s TTL 与既有 `recent_rows_keep_expired_comments_without_renewing_review_deadline` 单测保持不变。

### 1.3 `remember_gifters` 覆盖订阅桥

- `inbox_runtime.rs::refresh_gift_memory` 去掉 `&& !bridge.direct()` 过滤，订阅桥（`direct=true`）结算礼物行同样进入 `viewer_gift_memory`。
- 订阅桥结算礼物经 `enqueue_social` 入队（带房间 scope 与 `occurred_at_ms`），`gift_memory_facts` 无需改动即可产出哈希键事实；单测 `subscription_maps_all_kinds_and_thanks_only_settled_gifts` 断言了该事实（键 = `viewer_key("12345","u-2")`、时间 > 0）。

### 1.4 ACC 措辞澄清

- `tests/v561/registry.yaml`：`ACC-V561-LIVE-03.command` 由「向 /api/events 发送…」改为「向 /api/danmaku 发送…」，补 `notes` 记录原因（宿主唯一入站路由为 `POST /api/danmaku`，`/api/events` 仍返回 400 `invalid`），`status` 保持 `pending`，顶层 `updated: 2026-12-30`。34 ACC 汇总仍为 `2 passed / 1 blocked / 31 pending`。

## 2. 验证

### 2.1 离线单测

- `cargo test -p nai-studio danmaku_bridge`：**30 passed**（含新增 `welcome_cooldown_skips_same_uid_for_ten_minutes_and_keeps_others`、`http_ingress_rows_carry_display_shape_without_uid`）。注：并行全量运行时既有 `subscription_reconnect_revokes_stale_candidates` 偶发超时，串行与单独重跑通过，本轮未改该测试。
- `cargo test --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-workbench live_inbox`：**21 passed / 2 ignored / 0 failed**。

### 2.2 真机：HTTP 监听桥（`scripts/check-v561-p3-bridge-http-real.mjs`）

- 复跑命令：`NAI_WEBVIEW2_EXTRA_ARGS="--no-sandbox --disable-gpu" node scripts/check-v561-p3-bridge-http-real.mjs --out target-windows/tmp/v61-p3-bridge-http-real-display-cooldown2`
- 结果：**`[p3-http] ok checks=135 failed=0`**（原 131，`elapsedMs=51485`，2026-12-30T01:05:18Z→01:06:09Z）。
- `display`：`chat.http_rows_have_display`、`social.join_row`、`social.gift_row`、`social.gift_value_over_cap_dropped` 均按新形状通过（`uid` 顶层与 `display` 内均缺省）。
- 欢迎冷却：`cooldown.fresh_uid_welcomed` 通过（新 UID「新鲜观众」被自动欢迎），`cooldown.repeat_uid_not_auto_welcomed` 通过（已问候 UID「送礼常客」保持在 `received`），`cooldown.single_auto_voice` 完播差值 = 1；随后 `cooldown.repeat_join_accepted` + `cooldown.manual_review_exception_previewable` 证明手动预览仍可作为人工例外，`cooldown.preview_cleared_by_same_policy` 通过。`cooldownProbe = {repeatEventId:"m-join-r2", sameUid:true, queued:true, autoSkipped:true, freshEventId:"m-join-fresh", freshWelcomed:true, manualEventId:"m-join-r3", manualPreviewable:true, observedSecondsAfterFirstWelcome:18}`。
- 脚本自身修正：`status()` 对宿主启动导入期瞬时 `BUSY` 做 5 s 有界重试（首轮 124/124 后即因重启初始 `status` 撞 `BUSY` 中断，重试后全绿）。

### 2.3 真机：订阅桥（`scripts/check-v561-p3-bridge-real.mjs`）

- 复跑命令：`NAI_WEBVIEW2_EXTRA_ARGS="--no-sandbox --disable-gpu" node scripts/check-v561-p3-bridge-real.mjs --out target-windows/tmp/v61-p3-bridge-real-remember-cooldown2`
- 结果：**`[p3-bridge] ok checks=177 failed=0`**（原 170，`elapsedMs=82407`，2026-12-30T01:17:13Z→01:18:35Z）。
- 新增 7 项全过：`remember.preference_saved`（`conversation_revision=2`, `remember_gifters=true`）、`remember.setting_persisted`（键 `aeeddb3d…`，`storedAt=1798593483307`）、`remember.raw_is_hashed_only`（`value_json` 无 UID/房间/昵称）；`cooldown.auto_welcome_on`、`cooldown.fresh_uid_welcomed`（新 UID「冷却新观众」`welcomed` 且语音完播）、`cooldown.repeat_uid_skipped`（已问候 UID「自动观众」第 2 代进房保持 `received`）、`cooldown.auto_welcome_off`。
- 既有 170 项（信封矩阵、队列与问句驱逐、断线重连、手动预览/完播、策略修订、自动社交、代次切换撤权、静音/接管、FAQ 回退与屏蔽词、`live_stop` 等）无回归。

## 3. 边界与未变项

- `/api/events` 仍返回 400 `invalid`（只澄清 ACC 文字，未加路由别名）。
- 欢迎冷却不跨重启/不持久化、非可配置项；手动预览绕过冷却属设计内人工例外。
- 两个真机脚本的事件仍为合成载荷/本机回环 TCP 注入，非真实平台房间与评论，不能充当 30 分钟混合场（总规格 4.3）。
- `implement-v61-night-studio` 任务 4.1 与其余活动包（`introduce-live-director`、`orchestrate-live-interaction`、`bind-director-to-avatar`、`qualify-autonomous-live`）保持未勾；34 ACC 保持 `2 passed / 1 blocked / 31 pending`。
- 本轮另一项阻塞如实保留：ACC-V561-TTS-01 同场验收两次 600 s 窗口内均未观测到操作员评论，测试按预期失败，ACC 保持 `pending`。
