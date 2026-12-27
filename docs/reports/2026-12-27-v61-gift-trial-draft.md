# 2026-12-27 V6.1 自主直播策略：致谢策略草稿试算与校验提示（补齐「致谢策略无试算入口」遗留）

## 1. 范围与结论

上一轮之前已补「互动模式草稿试算后显式应用为修订」，但登记边界仍写着「致谢策略无单条评论试算入口」：互动致谢表单只有字段级差异预览，操作员在保存礼物/进房/关注/点赞话术后看不到「按当前草稿，这条互动会渲染成什么」以及「草稿有哪些会被后端拒绝的格式问题」。本轮在同表单内补**草稿试算**与**草稿校验提示**（不改 Rust 源码、命令名、权限、protobuf、OpenSpec 与 34 ACC）：

- 新增纯函数模块 `apps/workbench-desktop/ui/night/gift-trial-model.ts`：`renderGiftTemplate` 镜像 `v561_gift_thanks::render`（`{昵称}`/`{礼物}`/`{数量}`、拒绝未知占位符/多余或未闭合花括号/渲染结果超过 256 字、替换后的文本不被二次解释）；`validateGiftPolicy` 镜像 `Policy::check`（窗口/阈值范围、重点礼物名称数量/长度/控制字符、三话术必含 `{礼物}`、进房/关注不得含 `{礼物}`、点赞必含 `{数量}`、96 字上限、样例渲染）；`trialGiftDraft` 按草稿选择规则并渲染一次模拟互动。
- `apps/workbench-desktop/ui/night/panels.tsx` 的 `GiftThanksSettings` 新增「试算草稿」区：模拟互动类型（单条礼物/合并后的普通礼物/进房问候/关注感谢/点赞致谢）、昵称、礼物名、数量/人数/累计点赞数、试算按钮与结果块；草稿有校验问题时实时列出并禁用试算，有校验问题时不再显示旧试算结果；草稿或输入变动即清除上次试算。
- `apps/workbench-desktop/ui/night/policy-trial.tsx` 的预判说明补「表单内含草稿试算」。
- 新增 `tests/v561/gift-trial-ui.test.cjs`（4 项），`scripts/check-v561-pages.mjs` 策略场景第 6 步插入真实 WebView2 的致谢草稿试算、试算不落盘与草稿校验/恢复断言。

## 2. 设计与实现

- 模型 `gift-trial-model.ts`（纯函数，无 React/native/命令依赖，只复用 `policy-trial-model.ts` 的 `splitGiftLabels`）：
  - `renderGiftTemplate(template, {nick, item, units})`：逐段扫描 `{`，字面量含 `}` 报错；无 `}` 报错；字段仅接受 `昵称`/`礼物`/`数量`；剩余文本含 `}` 报错；输出按 Unicode 码点计数超过 256 报错。与 Rust `render` 的 `split_once` 语义一致，替换文本不会再次当作模板解析（`{昵称}` 值里含 `{数量}` 时按字面输出）。
  - `validateGiftPolicy(policy, labelText)`：窗口 `merge_secs`/`welcome_secs` 0–10、`follow_secs` 0–25、`like_secs` 1–25、`like_min` 1–100000（整数）；重点礼物最多 16 个、每个 ≤32 字且无控制字符（按 `splitGiftLabels` 去重/去空后判断）；普通/重点/合并话术非空、≤96 字、无控制字符、必含 `{礼物}`；进房/关注话术不得含 `{礼物}`；点赞话术必含 `{数量}` 且不得含 `{礼物}`；每类话术再按宿主校验用的样例变量渲染一次。返回中文问题列表（宿主保存时仍以 `GIFT_POLICY_INVALID` 为准）。
  - `trialGiftDraft(policy, labelText, event)`：`gift` 按重点礼物名称精确匹配选重点/普通话术（昵称取输入、礼物取输入、数量取输入，至少 1 的整数）；`merged` 用合并话术（至少 2 份、重点礼物不合并、`merge_secs=0` 关闭不触发）；`welcome`/`follow` 单人用输入昵称、多人用「大家」且 `{数量}` 为人数（关注超过 4 人附说明：每组最多 4 人一句由桥侧分组）；`like` 用点赞话术（`{数量}` 为累计点赞数，低于阈值提示仅在窗口到期时致谢、达到阈值提示已达标）。
- 界面 `panels.tsx` `GiftThanksSettings`：
  - 状态：`trialKind`（默认 `gift`）、`trialNick`（默认「观众」）、`trialItem`（默认「鲜花」）、`trialCount`（默认 `1`）、试算结果与错误。
  - 控件：`#gift-trial-kind`、`#gift-trial-nick`、`#gift-trial-item`、`#gift-trial-count`（标签随类型切换为「单条礼物数量（份）」「合并礼物数量合计（份，至少 2）」「进房人数」「关注人数」「累计点赞数」）、`#gift-trial-run`。
  - 校验区 `aria-label="致谢草稿校验"`：列出 `validateGiftPolicy` 的问题并禁用试算；结果区 `aria-label="致谢试算结果"`：命中规则、试算输出、可选说明，并固定注明「草稿尚未生效：仅为试算，不保存、不播报、不修改已应用策略。」；错误区 `aria-label="致谢试算错误"`。
  - 不新增保存路径：表单仍只有 1 处 `configure_gifts`，继续携带 `expectedRevision: revision`，成功反馈「感谢策略已保存为修订 N。生效点：下一次致谢判定起。」与既有差异块/冲突重载不变。
- 语义与限界：试算与校验是界面侧预判/提示，宿主 `apply_gift_policy` 的 `policy.check()` 与模板渲染仍是权威（不一致时保存会被拒绝并回显 `GIFT_POLICY_INVALID`）；试算不保存、不播报、不改场次与已应用策略；不涉及在途播放与真实场次；未引入新命令、权限或 protobuf 字段。

## 3. 验证读数

| 项 | 结果 |
| --- | --- |
| `node --test tests/v561/*.test.cjs`（带 `NAI_CONTRACT_PYTHON`；新增 `gift-trial-ui.test.cjs` 4 项） | **47 passed / 0 failed**（上轮 43） |
| `node scripts/build-v561-voice.mjs` | 70 模块，css `v561-voice-CT3tAG2A.css` 41.20 kB / js `v561-voice-CnTlW2kL.js` 436.71 kB（5.14s） |
| `node scripts/workbench-frontend.mjs` | 通过（6.04s） |
| 重编 exe `cargo build --offline --manifest-path apps/workbench-desktop/Cargo.toml --bin nai-v561-voice-workbench` | 28.17s |
| `cargo clippy --offline --manifest-path apps/workbench-desktop/Cargo.toml --all-targets -- -D warnings` | 通过（11.80s） |
| 双宿主走查 `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-pages.mjs --host both --out target-windows/tmp/v61-pages-gift1` | **pages 32/32 clean**（browser + webview2 `completed`，运行期异常 0）；WebView2 `policy trial: ok`，新增 `giftTrialOk:true`、`giftTrialShown:true`、`giftTrialNotApplied:true`、`giftValidationOk:true`，`giftTrialText` =「命中规则：普通礼物话术（未命中重点礼物名称 未指定）试算输出：谢谢观众送来的鲜花！！草稿尚未生效：仅为试算，不保存、不播报、不修改已应用策略。」，`giftProblemsText` =「当前草稿有 1 项校验问题（保存将被拒绝，请先修正）：普通礼物话术必须包含 {礼物}。」；`revisionOk`/`draftOk`、`guard`/`ledger`/`skills` 回归通过 |
| 双宿主视口 `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-viewports.mjs --host both --out target-windows/tmp/v61-night-ui-both14` | **36/36 场景、90/90 断言**，溢出/越界/遮挡/异常 0 |
| `cargo xtask schema --check` | 35 capabilities / 327 protobuf messages，无漂移 |
| `cargo xtask check --secrets` | 4061 文件、0 诊断工件携带凭据 |
| OpenSpec `validate --all --strict --no-interactive` | 205 passed / 0 failed |
| `node scripts/check-v561-registry.mjs` | 34 ACC，blocked 1 / passed 2 / pending 31（未改） |
| `git diff --check` | CLEAN |

未改 Rust 源码，桌面串行 Rust 单测沿用上轮 **167 passed / 0 failed / 6 ignored**。

## 4. 遗留与下一步

- 试算/校验为界面侧镜像，未通过后端命令出预判结果；若后续 `v561_gift_thanks` 规则变化，需要同步 `gift-trial-model.ts` 及其单测（当前样例与 Rust 默认值、占位符语义一致）。
- 真实直播场次中在途语音/待播候选下应用致谢修订的运行转换仍属操作员真机场次；操作员真机证据项（总规格 3.2、4.x、5.x、6.x、7.x、8.2、9.2、9.3、v60 房间证据、故事/无人值守真机场次）、TTS/数字人全链路实机界面截图、实施包归档仍未关闭；34 ACC 仍为 2/1/31。

## 5. 提交与 CI

- 功能提交 `c960c2b`（`feat(v61): trial gift thanks drafts with inline validation hints`，9 文件 +472 −5）已推送 `c36376c..c960c2b`。
- CI run `52091517212`（head `c960c2bb4e14eeb11b6748a0137ca60e6b453c91`）双平台 `completed/success`：`created_at=2026-12-27T09:58:38Z`、`updated_at=2026-12-27T10:25:28Z`；Ubuntu `09:58:41Z→10:08:10Z`、Windows `09:58:41Z→10:25:27Z`，两 job 各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success（Ubuntu `09:59:57Z→10:06:53Z`、Windows `10:00:21Z→10:16:14Z`）。
- 观测窗口 `09:58:47Z→10:27:08Z`：4 分钟稀疏轮询共 8 次，其中 `10:02:49Z`、`10:06:51Z`、`10:10:54Z` 三次匿名 API 配额提示不据此判态，`10:27:04Z` 读到完成态后直接查询 run 与 jobs 确认。
