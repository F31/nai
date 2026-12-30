# 2026-12-27 V6.1 自主直播策略：运行中修订、生效点与旧修订拒绝

## 1. 范围与结论

补齐 [P0 1.1 走查记录](2026-12-27-v61-p8-1-1-walkthrough.md) §2 与 §7 登记的缺口「运行中修订对比 / 生效点后端契约」。此前策略页只有只读试验台与保存前字段级差异预览（[策略试验台与差异预览](2026-12-27-v61-policy-trial.md)）：保存立即覆盖本场已应用设置，没有修订号，也没有 `night-studio-shell` UI02「运行中修改」要求的「展示修订差异和生效点，仅显式应用后在安全边界替换，撤权立即生效，旧修订不能覆盖新值」。

本轮在既有 `v561_live_inbox` 命令上补齐修订契约与界面（不新增命令、权限、protobuf 字段或 OpenSpec 需求）：

- **持久化修订**：设置键 `workbench.chat.policy_revisions` 保存 `{"conversation": u32, "gift": u32}`，初始 0；仅当保存的规范化内容相对当前已应用值确有变化时对应修订 +1，原样重复保存幂等不增。两条修订互相独立，改致谢策略不会让互动偏好草稿的修订过期，反之亦然。
- **旧修订不能覆盖新值**：`configure_conversation` / `configure_gifts` 必须携带草稿所基于的 `expected_revision`；缺失返回 `POLICY_REVISION_REQUIRED`；与当前修订不一致返回 `POLICY_REVISION_STALE`，在写入前拒绝，已应用值与持久化内容保持不变。状态视图新增 `conversation_revision` 与 `gift_revision`。
- **显式应用与生效点**：保存即显式应用，替换发生在 `v561_live_inbox` 互斥锁下的已应用快照，从下一次回复/致谢判定起使用，不打断当前在途播放（既有行为保持：语音互动中改主播风格会停用智能处理并清空最近聊天；改致谢策略会清除待确认的礼物/进房/关注/点赞预览）；撤权、静音、接管与停止仍是独立安全动作，立即生效，不受修订影响。
- **界面**：评论互动与互动致谢两个表单的差异块显示「修订 A → A+1」，提示行显示「当前已应用修订 A；保存后立即应用为修订 A+1，生效点：…」；保存反馈带新修订；冲突时保留草稿、只重载最新已应用基线与修订号并提示核对后再保存（差异块按新基线继续显示剩余改动）；实时互动的「回复规则」抽屉同样携带修订，冲突时触发刷新；「已应用规则」卡说明行显示互动修订与致谢修订。
- **未改**：`schemas/v561/*.proto` 与生成物（`cargo xtask schema --check` 仍 35 能力 / 327 消息无漂移）、`tests/v561/registry.yaml`（34 ACC 仍 2 passed / 1 blocked / 31 pending）、OpenSpec 规范与任务勾选、Tauri 命令清单与权限。

## 2. 设计

### 2.1 后端（`apps/workbench-desktop/src/bin/v561_voice_workbench.rs`、`adapters/storage-sqlite/src/v561.rs`、`v561_gift_thanks.rs`）

- `V561WorkbenchSetting::PolicyRevisions` → 键 `"workbench.chat.policy_revisions"`；`PolicyRevisions { conversation: u32, gift: u32 }`（`serde(default)`，缺省 0）。
- `LiveInbox` 增加 `policy_revisions: Option<PolicyRevisions>` 缓存：
  - `load_policy_revisions` 首次读取设置并缓存；
  - `store_policy_revisions` 经 `persist_setting_state`（`compare_workbench_setting` CAS）写入并更新缓存；
  - 在 `live_inbox_action` 入口、`review_live_semantic` 返回前以及两个配置分支的 `apply_*` 中加载，`LiveInboxView` 带出 `conversation_revision` / `gift_revision`。
- `apply_conversation_preferences(live, prefs, expected_revision)` 与 `apply_gift_policy(live, policy, expected_revision)`：
  1. `expected_revision` 缺失 → `POLICY_REVISION_REQUIRED`；
  2. 与对应修订不等 → `POLICY_REVISION_STALE`（先于任何写入）；
  3. 规范化/校验（`ConversationPreferences::normalize`、`Policy::check`）并与当前已应用值比较；
  4. 无变化时仍执行原有保存副作用（如清理社交预览）但不增加修订；有变化时持久化并更新内存快照，再把对应修订 +1 写入 `policy_revisions`；
  5. 返回新修订，视图由调用方照常构建。
- `ConversationPreferences`、`ConversationMode` 与 `v561_gift_thanks::Policy` 补 `PartialEq` 用于变化判定；`v561_live_inbox` 增加可选参数 `expected_revision`（Tauri 按名映射 JS `expectedRevision`），因参数达 8 个加 `#[allow(clippy::too_many_arguments)]` 并注释原因。
- 回滚/撤销语义不变：`apply_safety`（静音/接管）、`disable_smart_review`、停止与 epoch 递增不依赖修订。

### 2.2 界面

- `apps/workbench-desktop/ui/night/core.tsx`：新增 `POLICY_REVISION_STALE`（策略已被更新，本次保存基于旧修订，未覆盖新值；已载入最新已应用策略，请核对差异后重新保存。）、`POLICY_REVISION_REQUIRED`、`POLICY_REVISION_IO` 文案。
- `apps/workbench-desktop/ui/night/panels.tsx`：
  - `ConversationSettings`（`conversation_revision`）与 `GiftThanksSettings`（`gift_revision`）：`revision` 状态由状态响应写入；保存携带 `expectedRevision`；差异块「待应用修改 N 项（修订 A → A+1；保存后立即替换本场已应用设置）」；提示行「当前已应用修订 A；保存后立即应用为修订 A+1，生效点：下一次回复/致谢判定起（不中断当前在途播放）…撤权、静音与停止立即生效」；成功反馈「…已保存为修订 N。生效点：下一次回复/致谢判定起。」；`POLICY_REVISION_STALE` 时仅 `setBaseline` 最新已应用值并更新修订号，不调用草稿 setter，保留操作员输入，差异块继续按新基线显示剩余改动，再次显式保存才生效。
  - `ReplyRulesDrawer` 增加 `revision` 与 `onStale` 属性：保存携带 `expectedRevision`，成功回传新修订；冲突时调用父级 `read('tick')` 刷新并显示错误文案。
  - `LiveInbox` 的 `InboxWithPreferences` 增加两个修订字段并在状态轮询/操作响应中自然刷新。
- `apps/workbench-desktop/ui/night/policy-trial-model.ts`：`TrialSnapshot.revisions`（非负整数才采用，否则 0）与 `TrialRevisions` 类型。
- `apps/workbench-desktop/ui/night/policy-trial.tsx`：「已应用规则」卡说明行展示「互动修订 N、致谢修订 M，在对应页签显式保存后于下一次回复/致谢判定起生效」。

### 2.3 限界

- 「生效点」是语义说明（保存快照在下一次回复/致谢判定边界被读取），后端没有引入延迟调度队列；在途答案与已生成候选不受影响。
- 修订只覆盖两条持久化策略（评论互动偏好、互动致谢策略）。运行态开关（智能处理、自动播报、自动致谢）仍是即时布尔开关，不参与修订。
- 保存为显式应用；无变化的重复保存不产生新修订。

## 3. 验证

- **Rust 新测例**：`cargo test --offline --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-v561-voice-workbench policy_revisions_reject_stale_writes_and_persist` → 通过（`live_inbox_tests::policy_revisions_reject_stale_writes_and_persist`）。覆盖：初始视图修订 (0,0)；缺修订返回 `POLICY_REVISION_REQUIRED`；互动保存 0→1；相同值保存保持 1；旧修订（0）保存被 `POLICY_REVISION_STALE` 拒绝且持久化值仍为业务问答；新修订（1）保存成功→2；致谢默认值首次保存不增（0），改动→1，相同值保持 1，旧修订被拒绝，改回默认→2；新 `LiveInbox` 重开读回 `{conversation: 2, gift: 2}` 与视图一致。
- **桌面串行**：`cargo test --offline --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-v561-voice-workbench` → **166 passed / 0 failed / 6 ignored**（上一轮 165/0/6，本轮 +1）。
- **前端单测**：新增 `tests/v561/policy-revision-ui.test.cjs` 4 项（修订解析默认与容错；三处策略保存均携带 `expectedRevision` 且全文件仅 3 处；冲突分支只刷新基线/修订且不覆盖草稿、错误文案在 `core.tsx`；两表单修订与生效点文案、试验台修订说明）→ 全量 `tests/v561/*.test.cjs` **42 passed / 0 failed**（上一轮 38）。
- **双宿主走查**：`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-pages.mjs --host both --out target-windows/tmp/v61-pages-rev2` → `pages: 32/32 clean`；WebView2 `policy trial: ok` 的修订相关断言全部为真：
  - `draftRevisionShown`（差异块含「修订 0 → 1」）、`savedRevision`、`savedValue`（持久化普通话术为原值 +「！」）、`savedShown`（卡片含「当前已应用修订 1」与「生效点：下一次致谢判定起（不中断当前在途播放）」且差异块消失）；
  - `staleRejected`（用旧修订直调返回 `POLICY_REVISION_STALE`，修订仍 1、已保存话术未被改写）、`unversionedRejected`（缺修订直调返回 `POLICY_REVISION_REQUIRED`）；
  - `restoredRevision`（经界面改回并保存 → 修订 2）、`restoredText`（持久化值回到原文）、`conversationUntouched`（互动修订仍 0）；
  - `draftDiffText` = 「待应用修改 1 项（修订 0 → 1；保存后立即替换本场已应用设置）：普通礼物话术：谢谢{昵称}送来的{礼物}！ → 谢谢{昵称}送来的{礼物}！！」；
  - 回归：`unsaved-leave guard: ok`、`request ledger: ok`、`skills state: ok`；截图 `target-windows/tmp/v61-pages-rev2/policy-trial.png`。
- **双宿主视口**：`NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-viewports.mjs --host both --out target-windows/tmp/v61-night-ui-both11` → **36/36**（browser 18 + webview2 18，全部 expectations 为真，溢出/越界/遮挡/异常 0）。
- **门控**：`node scripts/build-v561-voice.mjs` 69 模块（css 41.12 kB / js 425.25 kB，`v561-voice-DVlC1bIK.js`，5.92s）；`node scripts/workbench-frontend.mjs` 通过（tsc + vite 8.55s）；重编 exe（首轮 1m15s，clippy 允许属性调整后增量重建 37.36s）；桌面 clippy `--all-targets -- -D warnings` 通过（23.92s）；`cargo clippy -p nai-foundation-sqlite --all-targets -- -D warnings` 通过（32.31s）；`cargo test -p nai-foundation-sqlite` **214 passed / 1 failed**（仅本机已知 `rejects_symlink_escape_when_parent_exists`，`os error 1314`「客户端没有所需的特权」，与本次改动无关，CI 以同参校验）；`cargo xtask schema --check` **35 capabilities / 327 protobuf messages 无漂移**；`cargo xtask check --secrets` **4056 个文件 0 凭据、0 诊断工件**；OpenSpec `validate --all --strict` **205 passed / 0 failed**；`check-v561-registry` **34 ACC 2 passed / 1 blocked / 31 pending 未改**；`git diff --check` CLEAN。
- **未验证**：未在有在途语音/待播候选的真实直播场次中记录保存修订后的实际转换（属操作员真机场次）；本轮证据为单测、界面源码测试、真实 WebView2 宿主走查与视口；不升级任何 ACC。

## 4. 遗留与下一步

- 操作员真机证据项不变（总规格 3.2、4.x、5.x、6.x、7.x、8.2、9.2、9.3、v60 房间证据、故事/无人值守真机场次）；TTS/数字人全链路实机界面截图；有在途播放/候选时的真实场次修订观察；实施包归档；34 ACC 仍 2/1/31。

## 5. 提交与 CI

- 提交 `df82537`（`feat(v61): version saved policies with explicit apply point and stale rejection`，13 文件 +498 −39：后端 `v561_voice_workbench.rs`/`v561_gift_thanks.rs`/`storage-sqlite v561.rs`，界面 `core.tsx`/`panels.tsx`/`policy-trial-model.ts`/`policy-trial.tsx`，走查脚本 `scripts/check-v561-pages.mjs`，新增 `tests/v561/policy-revision-ui.test.cjs` 与本报告，走查 §2/§4/§7、runbook §8、计划顶部）已推送 `b364af8..df82537`，远端 `main` 与本地一致（`df8253730af238eb8dc6402d7d6af21f47e5bbb1`）。
- CI run `52077290367` 双平台 `completed/success`：40 位 `head_sha=df8253730af238eb8dc6402d7d6af21f47e5bbb1` 与本地一致；Ubuntu `07:49:12Z→07:57:48Z`、Windows `07:49:12Z→08:23:24Z`，两 job 各 22 步全绿（`BAD []`），step 12「Workbench engineering scope」双平台 `success`（Ubuntu `07:50:19Z→07:56:45Z`、Windows `07:51:14Z→08:11:38Z`）；run `created_at=2026-12-27T07:49:09Z`、`updated_at=2026-12-27T08:23:25Z`。观测窗口 `07:49:32Z→08:26:13Z`（4 分钟稀疏轮询 10 次），其中 `08:05:47Z`、`08:17:58Z`、`08:22:02Z` 三次匿名 API 配额缺失不据此判态，`08:26:07Z` 读到完成态、随后直查 run 与 jobs 确认。
