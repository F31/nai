# 2026-12-27 V6.1 自主直播策略：语音会话互动模式运行中生效（修订生效点闭环）

## 1. 范围与结论

上一轮把互动/致谢两条持久化策略的修订与「生效点：下一次回复判定起（不中断当前在途播放）」写进契约与界面。本轮按「有在途播放/候选时的修订观察」检查实际代码路径时发现：`ConversationPreferences.mode` 只在会话启动（`begin_narration` → `StartVoice`/`StartChat`/`StartMixed`）时读取一次，保存修订后的 `apply_conversation_preferences` 只持久化偏好、递增修订，并不改写运行中的 `inbox.conversation`/`inbox.mixed` 路由标志。因此在已经运行的语音互动会话里修改默认互动模式，界面反馈「生效点：下一次回复判定起」，实际仍沿用旧模式直到重启会话——与已声明的生效点不一致。

本轮修复该缺口（不改命令名、权限、protobuf、OpenSpec 与 34 ACC）：`apply_conversation_preferences` 在模式确有变化且 `voice_mode` 会话进行中时，按新修订同步 `conversation`/`mixed` 两个路由标志；不中断在途播放、不触碰已判定候选与运行态开关（`smart_review`/`auto_speak`/`auto_gifts` 等）、不撤销导演许可；旧修订仍先于写入拒绝；音画自动回复由 `EnableAvatar` 绑定混合路由，不由模式修订改写。并补齐确定性测试与界面文案说明。

## 2. 设计与实现

- 后端 `apps/workbench-desktop/src/bin/v561_voice_workbench.rs`：
  - `apply_conversation_preferences` 在规范化并 `load_conversation_preferences` 后，先记录 `mode_changed`（相对当前已应用偏好）与新旧 `mode`，再调用既有的 `save_conversation_preferences`（持久化 CAS、`remember_gifters`/人设副作用不变）。
  - 若 `mode_changed && self.voice_mode`，按 `Business => (false, false)`、`Chat => (true, false)`、`Mixed => (true, true)` 写入 `conversation`/`mixed`。`voice_mode` 为假（未开语音会话、音画自动回复）时两个标志保持原样，故音画模式沿用 `EnableAvatar` 绑定的混合路由。
  - 生效边界：写入发生在 `v561_live_inbox` 互斥锁内，下一次 `advance_smart_review` 判定按新标志选择 FAQ/闲聊/混合路径；在途的 `spoken_event`、`automatic_voice`、待播候选 `review`、`queued_reviews`、导演许可与 `smart_review`/`auto_speak` 均不被触碰；在一次判定途中切换模式时，旧判定按原修订结束（切换为业务模式时在途闲聊 `review_live_chat` 会因 `!conversation` 返回 `LIVE_REVIEW_STALE` 不播报），不另造队列。
  - `ConversationMode` 补 `Debug` 供测试断言。
- 界面 `apps/workbench-desktop/ui/night/panels.tsx`：「评论互动」提示行补一句「语音互动会话中修改默认模式自下一次回复判定起生效，已判定候选与在途播报保持不变；音画自动回复沿用混合路由。」其余修订/差异块/冲突提示不变。
- 测试：
  - 新增 Rust 测例 `live_inbox_tests::policy_revision_mode_applies_to_next_decision_without_interrupting_in_flight`：构造真实数据根；无会话时应用 Business 不改标志；音画绑定（`voice_mode=false`、`conversation=mixed=true`）保存模式修订（→Chat）不改写绑定；随后进入语音会话（Chat 路由、`smart_review`/`auto_speak` 开、`spoken_event`+`automatic_voice`+`automatic_gift_in_flight`+`narration` 在途、1 条待播候选+1 条排队候选、已授予导演许可）：
    1. 保存 Business 修订：路由标志变为 `false/false`，修订 +1 且持久化；在途播报、候选、队列、导演许可与 `epoch`、运行态开关全部不变；
    2. 用旧修订提交 Mixed：返回 `POLICY_REVISION_STALE`，路由标志与持久化模式保持 Business，修订不变；
    3. 用当前修订提交 Mixed：路由恢复 `true/true`，在途状态与许可仍不变；
    4. 致谢策略修订：清除待确认的礼物预览（避免旧话术），不清除在途播放、不换路由、不动许可，致谢修订 +1；
    5. 修改主播表达风格：沿用已披露行为（停用智能处理、清空最近聊天与智能候选、停用自动语音），已应用路由保持不变；
    6. 重开 `LiveInbox` 读回 `PolicyRevisions { conversation: 5, gift: 1 }` 与持久化偏好（`mixed`、新风格）。
  - `tests/v561/policy-revision-ui.test.cjs` 补断言新提示文案。

## 3. 语义与限界

- 语音互动会话（`StartVoice`/`StartChat`/`StartMixed`，含讲稿播报带起的会话）中修改默认互动模式：保存即生效于下一次回复判定，已判定候选与在途播报保持原样（不打断）。
- 音画自动回复（`EnableAvatar`）始终使用混合路由，模式修订不改变它；界面已注明。
- 在途判定按原修订收尾（不中途改写）：切到业务模式时在途闲聊判定返回过期不播报；切到闲聊/混合时在途业务 FAQ 预判若已完成仍可能作为已判定候选等待播报。
- 未引入延迟调度队列；未在有真实 TTS/声卡与在途语音的真实直播场次中运行（仍属操作员真机场次）。

## 4. 验证读数

| 项 | 结果 |
| --- | --- |
| `cargo test --bin nai-v561-voice-workbench policy_revision` | 2 passed / 0 failed（新测例通过） |
| 桌面串行 `cargo test --bin nai-v561-voice-workbench -- --test-threads=1` | **167 passed / 0 failed / 6 ignored**（上轮 166/0/6，+1 新测例；15.57s） |
| `tests/v561`（带 `NAI_CONTRACT_PYTHON`） | **43 passed / 0 failed** |
| `node scripts/build-v561-voice.mjs` | 69 模块，css `v561-voice-CT3tAG2A.css` 41.20 kB / js `v561-voice-DqZRHXdH.js` 428.88 kB（1.72s） |
| `node scripts/workbench-frontend.mjs` | 通过（2.12s） |
| 重编 exe `cargo build --offline --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-v561-voice-workbench` | 20.78s |
| `cargo clippy --offline --manifest-path apps/workbench-desktop/Cargo.toml --all-targets -- -D warnings` | 通过（7.43s） |
| 双宿主走查 `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-pages.mjs --host both --out target-windows/tmp/v61-pages-mode1` | **pages 32/32 clean**；`policy trial: ok`（`revisionOk:true`、`draftOk:true` 全真）；`unsaved-leave guard: ok`、`request ledger: ok`、`skills state: ok`；两宿主运行期异常 0 |
| 双宿主视口 `--host both --out target-windows/tmp/v61-night-ui-both13` | **36/36 场景、90/90 断言**，异常 0 |
| `cargo xtask schema --check` | 35 capabilities（3 frozen / 32 draft）、327 protobuf messages，无漂移 |
| `cargo xtask check --secrets` | 4058 文件、0 诊断工件携带凭据 |
| OpenSpec `validate --all --strict --no-interactive` | 205 passed / 0 failed |
| `node scripts/check-v561-registry.mjs` | 34 ACC，blocked 1 / passed 2 / pending 31（未改） |
| `git diff --check` | CLEAN |

## 5. 提交与 CI

- 功能提交 `32fbacb`（`fix(v61): apply conversation mode revisions to live voice routing`，7 文件 +293 −5）已推送 `c030ad8..32fbacb`。
- CI run `52086918896`（head `32fbacb0bf4aa47496807139b26b72e913008da0`）双平台 `completed/success`：`created_at=2026-12-27T09:17:29Z`、`updated_at=2026-12-27T09:45:07Z`；Ubuntu `09:17:33Z→09:28:07Z`、Windows `09:17:32Z→09:45:06Z`，两 job 各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success（Ubuntu `09:18:51Z→09:26:42Z`、Windows `09:19:22Z→09:35:38Z`）。
- 观测窗口 `09:17:35Z→09:45:57Z`：4 分钟稀疏轮询共 8 次，其中 `09:21:37Z`、`09:25:39Z` 两次匿名 API 配额提示不据此判态，`09:45:53Z` 读到完成态后直接查询 run 与 jobs 确认。

## 6. 遗留与下一步

- 真实直播场次中有在途语音/待播候选时的模式切换观察（需真实 TTS/声卡与平台场次）仍属操作员真机场次。
- 操作员真机证据项（总规格 3.2、4.x、5.x、6.x、7.x、8.2、9.2、9.3、v60 房间证据、故事/无人值守真机场次）、TTS/数字人全链路实机界面截图、实施包归档仍未关闭；34 ACC 仍为 2/1/31。
