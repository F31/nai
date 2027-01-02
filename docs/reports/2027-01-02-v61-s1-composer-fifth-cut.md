# 2027-01-02 V6.1 S1 第五刀：`LiveInboxAction` 状态判定、准入与失败分类迁入 `nai-composer`

范围：`crates/nai-composer/src/{inbox,reply}.rs`、`apps/workbench-desktop/src/bin/{inbox_runtime,workbench}.rs`；延续 ADR 0215 与 S1 路线图。未改命令面、权限表、proto、前端、锁序、播放许可与 34 ACC。

## 1. 改了什么

| 面 | 之前 | 之后 |
| --- | --- | --- |
| 动作枚举 | 桌面 `inbox_runtime.rs` 内定义 `LiveInboxAction`（30 个 wire 变体） | `composer::inbox::LiveInboxAction` 承接枚举与 `serde` 形状；桌面只导入 |
| 动作语义 | 桌面按动作 `matches!` 判断开播模式、试听锁范围、预览/社交类别 | `start_for(mode)`、`mode()` → `InboxMode`、`takes_trial()`、`is_preview()`、`is_social_preview()`、`social_kind()` |
| 开播准入 | `live_inbox_action` 内联 `trial.opened`/`voice_busy`/`trial.audio.busy` 判定 | `start_admission(trial_opened, voice_busy, voice_mode, trial_audio_busy)`，保持 `TRIAL_ACTIVE > LIVE_VOICE_ACTIVE > TRIAL_ACTIVE` 顺序 |
| 开启类准入 | `EnableAvatar` 七条件与 `EnableSmart`/`EnableAutoSpeak` 的 `TRIAL_ACTIVE > BRIDGE_DISABLED` 内联判定；自动社交的 `GIFT_AUTO_UNAVAILABLE` 与礼物能力检查 | `avatar_enable_admission`、`smart_enable_admission`、`auto_social_enable_admission`（礼物能力仍仅对 `EnableAutoGifts` 生效） |
| 预览/确认准入 | 内联 `trial.opened` 与「非确认遇语义/智能在途即 `BUSY`」 | `review_action_admission(action, trial_opened, semantic_pending, smart_inflight)` |
| 预览占用 | 内联 `(gift||welcome||follow||like||smart_managed) && expires > now` | `LiveReview::blocks_preview(now)` |
| 自动社交失败 | 内联匹配 `BUSY`/`LIVE_REVIEW_STALE`/`BRIDGE_COMMENT_STALE` 与 `review.gift||…` | `auto_social_failure(&reason)` → `AutoSocialFailure::{Contended,NeedsHuman}` 与 `LiveReview::is_social()` |
| LLM 兜底判定 | `advance_smart_review` 内联四类模型错误码 | `reply::llm_fallback_eligible(reason)` |
| `social_kind` | 桌面自建动作到 `SocialKind` 映射 | 删除桌面函数，改用 `LiveInboxAction::social_kind()` |
| 开播模式映射 | `workbench.rs::begin_narration` 内联 `match mode` | `LiveInboxAction::start_for(mode)` |
| composer 测试 | 26 条 | **35 条**（动作 wire/模式/试听锁、预览与社交类别、失败分类、五类准入优先级、`blocks_preview`、LLM 兜底错误码） |

行为保持：`Start` 为全关闭，`StartVoice` 语音无会话，`StartChat` 语音+会话，`StartMixed` 再加混合；`takes_trial` 不覆盖 `ConfigureGifts`/`ConfigureConversation`/`Stop`/`Status`/`Tick` 与关闭类动作；`EnableSmart`/`EnableAutoSpeak` 仍先报 `TRIAL_ACTIVE` 再报 `BRIDGE_DISABLED`；自动社交开启失败统一 `GIFT_AUTO_UNAVAILABLE`；`Confirm` 仍可在语义/智能在途时进入；`llm_fallback_eligible` 仅四类模型不可用/失败错误码。

## 2. 行数变化

- `apps/workbench-desktop/src/bin/inbox_runtime.rs`：**2,137 → 2,079**（−58）
- `apps/workbench-desktop/src/bin/workbench.rs`：**1,372 → 1,371**（−1，导入与开播映射）
- `crates/nai-composer/src/inbox.rs`：**928 → 1,458**（+530，含 8 条新测试）
- `crates/nai-composer/src/reply.rs`：**353 → 381**（+28，含 1 条新测试）
- **S1「桌面壳 <1,500 行」仍未达成**：`LiveInbox`/`Live`/`live_inbox_action` 宿主分支/39 命令仍在桌面壳，不宣称 S1 完成。

## 3. 证据

| 项 | 读数 |
| --- | --- |
| `cargo test -p nai-composer --locked` | **35 passed / 0 failed** |
| `cargo test -p nai-workbench-desktop --locked`（带 `NAI_AVATAR_PYTHON`/`NAI_CONTRACT_PYTHON`） | **83 passed / 0 failed / 6 ignored**（与改动前一致） |
| `cargo check -p nai-workbench-desktop --bins --locked` | 通过（0 error / 0 warning） |
| clippy | `-p nai-composer --all-targets`、`-p nai-workbench-desktop --bins` 均 `-D warnings` 0 |
| `cargo xtask check-deps` | `dependency boundaries passed: 19 workspace packages` |
| `node scripts/check-workbench-architecture.mjs` | 通过（命令目录 39 条：注册 39 / manifest 39 / 授权 39 / 前端字面量 38；适配器红线例外 0；历史路径 490） |
| 架构守卫自测 `tests/acceptance/workbench-architecture.test.cjs` | **20/20** |
| `node scripts/workbench-commands.mjs --check` | 39 条命令、4 组权限，无漂移 |
| `node scripts/check-acceptance-registry.mjs` | 34 ACC：**3 passed / 1 blocked / 30 pending**（未改） |
| `node --test tests/contracts/doc-links.test.mjs` | **22/22** |
| rustfmt | composer 整包 `cargo fmt --check` 通过；桌面两文件未整包重排，对照 `HEAD` 基准：`inbox_runtime.rs` 83 → 77 处既有差异且与新增行零重叠，`workbench.rs` 11 → 11 处同址平移 |

**未验证**（不宣称）：数字人端到端场次、`p3-*` 真机脚本；本轮未改引擎/studio/前端/契约 schema，未重跑对应套件。

## 4. 同时复检

- 上一轮真机就绪门禁结论不变：`danmaku 8796` 已监听但无含 `platform` 的有效信封 → **BLOCKED**；30 分钟混合场仍等待操作员开播并发评论，本轮未伪造事件。
- 既有本机限制不放宽：`cargo xtask check --profile workbench` 的 sqlite 用例仍受 Windows symlink 权限 `os error 1314` 阻断。

## 5. 遗留与下一步

- 桌面壳仍保留：`LiveInbox`/`Live` 状态与锁、`live_inbox_action` 准入后的桥接/候选/播放副作用、`advance_smart_review`/`advance_auto_social` 调度、`InboxClock` 与 39 个 `#[tauri::command]`；会话开关状态（`voice_mode`/`conversation`/`mixed`/`smart_review`）待后续刀。
- 下一步候选：① S1 第六刀继续迁出纯策略（如审核确认/队列提升的副作用前置判定或提示/错误码映射表）；② 操作员开播后启动 30 分钟混合场；③ TTS-02 听感复核与 OBS/平台推流、`agnes-ai` 账户侧 500 验收。
