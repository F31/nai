# 2027-01-02 V6.1 S1 第六刀：审核确认、队列提升前置与错误分类迁入 `nai-composer`

范围：`crates/nai-composer/src/inbox.rs`、`apps/workbench-desktop/src/bin/{inbox_runtime,workbench}.rs`；延续 ADR 0215 与 S1 路线图。未改命令面、权限表、proto、前端、锁序、播放许可与 34 ACC。

## 1. 改了什么

| 面 | 之前 | 之后 |
| --- | --- | --- |
| 社交/FAQ 预览前置 | `review_live_comment` 内联语音/占用判断与 `REPLY_NOT_AVAILABLE` | `social_preview_admission(voice_mode, current_active)`、`faq_preview_admission(queue_candidate, blocked_by_preview, conversation, mixed)` |
| 队列提升前置 | `advance_smart_review` 内联音画占用、`spoken_admission_open`、语义/智能在途组合判定 | `smart_review_admission(voice_mode, reviews_occupied, avatar_reply_pending, queue_limit_open, semantic_pending, smart_inflight)` |
| 自动播报派发 | `dispatch_review` 内联 `auto_speak`、播放回报、设备忙与智能托管候选筛选 | `auto_speak_ready` 与 `ReviewQueue::auto_speak_candidate` 返回 `(id, comment_id)` |
| 自动播报失败分类 | 内联 `Err("BUSY")` 重试、其余清理并 `needs_human` | `AutoSpeakFailure::{Busy,NeedsHuman}` + `auto_speak_failure(reason)` |
| 确认来源与前置 | 内联预览匹配、直连事件存在、社交答复一致、FAQ 版本/答复一致、音画轮次与时钟判定 | `confirm_source_admission`、`social_confirm_admission`、`faq_confirm_admission`、`avatar_confirm_admission`、`visual_confirm_admission` |
| 社交合并答复 | 桌面 `social_group_answer` 内联欢迎/关注/点赞/礼物分支与点赞总数校验 | `composer::inbox::social_answer(kind, events, policy)`；桌面仅保留取事件与策略适配 |
| 槽位快照 | 桌面手工拼 `PlaybackView` 三个字段并算 `faq_playing` | `playback_view(round, &Event)`；桌面 `review_live_comment` 槽位准备改为 `then(...).transpose()` 单段 |
| 过期判定 | 多处 `event.expires > now` / `<= now` 与 `is_expired` 混用 | 统一改用 `LiveReview::is_expired(now)` |
| composer 测试 | 35 条 | **41 条**（预览/确认错误码、队列与自动播报闸门、失败分类、来源前置、`PlaybackView` 快照、社交答复委派） |

行为保持：预览顺序仍为「阻塞占用 → `BUSY`，纯会话非混合 → `REPLY_NOT_AVAILABLE`」；智能审核在非语音模式仍因当前候选或音画回复占用而不拉取，队列满/语义在途/审核在途同样不拉取；自动播报仅 `smart_managed` 候选可派发，仅 `BUSY` 留待下一拍重试；确认来源保持「先判预览匹配，只有匹配后才查直连事件」，`FAQ_NO_MATCH` 等错误码与社交合并规则不变。

## 2. 行数变化

- `apps/workbench-desktop/src/bin/inbox_runtime.rs`：**2,079 → 2,061**（−18）
- `apps/workbench-desktop/src/bin/workbench.rs`：**1,371 → 1,374**（+3，仅导入列表）
- `crates/nai-composer/src/inbox.rs`：**1,458 → 1,802**（+344，含 6 条新测试）
- **S1「桌面壳 <1,500 行」仍未达成**：`LiveInbox`/`Live`/`live_inbox_action` 宿主副作用分支/39 命令仍在桌面壳，不宣称 S1 完成。

## 3. 证据

| 项 | 读数 |
| --- | --- |
| `cargo test -p nai-composer --locked` | **41 passed / 0 failed** |
| `cargo test -p nai-workbench-desktop --locked`（带 `NAI_AVATAR_PYTHON`/`NAI_CONTRACT_PYTHON`） | **83 passed / 0 failed / 6 ignored**（与改动前一致） |
| `cargo check -p nai-workbench-desktop --bins --locked` | 通过（0 error / 0 warning） |
| clippy | `-p nai-composer --all-targets`、`-p nai-workbench-desktop --bins` 均 `-D warnings` 0 |
| `cargo xtask check-deps` | `dependency boundaries passed: 19 workspace packages` |
| `node scripts/check-workbench-architecture.mjs` | 通过（命令目录 39 条：注册 39 / manifest 39 / 授权 39 / 前端字面量 38；适配器红线例外 0；历史路径 490） |
| 架构守卫自测 `tests/acceptance/workbench-architecture.test.cjs` | **20/20** |
| `node scripts/workbench-commands.mjs --check` | 39 条命令、4 组权限，无漂移 |
| `node scripts/check-acceptance-registry.mjs` | 34 ACC：**3 passed / 1 blocked / 30 pending**（未改） |
| rustfmt | composer 整包 `--check` 通过；桌面对照 `HEAD` 基准：`inbox_runtime.rs` 77 → 70 处既有差异且与新增行零重叠，`workbench.rs` 11 → 11 处同址（导入块既有重排基线；新导入块单独 `rustfmt --emit stdout` 逐行一致） |

**未验证**（不宣称）：数字人端到端场次、`p3-*` 真机脚本；本轮未改引擎/studio/前端/契约 schema，未重跑对应套件。

## 4. 同时复检

- 上一轮真机就绪门禁结论不变：`danmaku 8796` 已监听但无含 `platform` 的有效信封 → **BLOCKED**；30 分钟混合场仍等待操作员开播并发评论，本轮未伪造事件。
- 既有本机限制不放宽：`cargo xtask check --profile workbench` 的 sqlite 用例仍受 Windows symlink 权限 `os error 1314` 阻断。

## 5. 遗留与下一步

- 桌面壳仍保留：`LiveInbox`/`Live` 状态与锁、`live_inbox_action` 准入后的桥接/候选/播放副作用、`advance_smart_review`/`advance_auto_social` 异步调度、`InboxClock` 与 39 个 `#[tauri::command]`；会话开关状态（`voice_mode`/`conversation`/`mixed`/`smart_review`）待后续刀。
- 下一步候选：① S1 第七刀继续迁出 `live_inbox_action` 的配置/开关策略与审核派发选择；② 操作员开播后启动 30 分钟混合场；③ TTS-02 听感复核与 OBS/平台推流、`agnes-ai` 账户侧 500 验收。
