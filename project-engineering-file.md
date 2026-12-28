# 项目工程档案：nai（V6.1 夜航工作台）

> 锻码师会话记忆载体，不参与 OpenSpec 校验与 `cargo xtask` 门控；项目执行基线仍以 `docs/design.md`、`AGENTS.md` 与 `tests/v561/registry.yaml` 为准。

## 1. 项目概况
- 一句话目标：在单操作员/单房间/单形象约束下，把 V5.6.1 纯语音直播演进为 V6.1 Harness 自主直播智能体与数字人平台。
- 当前阶段：③ 模块实现收尾（P0–P8 主体代码已落地，非真机界面缺口清零；剩余为操作员真机证据、实施包归档与发布放行）。
- 最后更新时间：2026-12-28（同步至 P3 HTTP 入站监听桥与 `remember_gifters` 送礼记忆欢迎真机证据（本机回环合成载荷）；功能提交与 CI 读数见 §6）。

## 2. 技术栈与版本
- Rust 1.96.0（rustfmt/clippy，已确认）；Tauri 桌面壳 `apps/workbench-desktop` 为独立 workspace；`cargo xtask check --profile workbench` 为现行门控。
- Node 22.23.1、pnpm 8.15.0、Vite 7.1.9（构建输出已确认）；OpenSpec 校验走 `node_modules/@fission-ai/openspec/bin/openspec.js`。
- TTS：本机 audiocpp CosyVoice3（`http://127.0.0.1:8080/v1`），audiocpp / 模型版本待核实；渲染：独立 Python/PyTorch FlashHead Lite worker，版本待核实。
- 数据：`V561DataRoot`（单数据根 + SQLite settings 表 CAS），无新增迁移；单一数据根含 `config.json`/`nai.db`/`assets/`/`logs/`/`recordings/`/`cache/`，启动参数 `--data-root <目录>`，切换不自动迁移。
- 前端：夜航工作台 `apps/workbench-desktop/ui/night/`（React + 深色主题，6 入口 16 页）；旧两页 `ui/v561-voice.tsx` 已退役为 9 行引导入口。改前端后须 `node scripts/build-v561-voice.mjs` 并重编 exe（前端在编译时内嵌）。

## 3. 架构决策记录（ADR）
| 编号 | 场景 → 决策 | 理由 / 代价 / 被否备选 / 状态 |
| --- | --- | --- |
| 0210 | V6.1 六入口与统一播放导演归属 → `implement-v61-night-studio` 仅定义跨阶段约束；每阶段独立实施包只写细化增量；无向前兼容 | 避免与 8 个在途 `v60-*` 一事两处定义；代价是包数量增加。被否：直接修改总规格并一次提交全部阶段（边界不清、无法逐包验证）。已接受 |
| P1 实施包 | `introduce-live-director` → 纯 `LiveDirector` 状态机 + 单调时钟 + 单一许可 + 五态回执；依赖倒置（宿主装配设备） | 可用虚拟时钟覆盖突发/让位/撤权；代价是宿主需显式申报许可与回执。被否：继续在 `narration_ready` 上加布尔条件（不可测、持续饥饿）。已接受 |
| P2 实施包 | `add-narrative-library` → 纯 `NarrativeLibrary` + `LibraryStore` trait + `workbench.narrative_library` CAS；正文归一化内容身份；仅 `Complete` 提交断点 | 同文多路径去重、授权可撤、崩溃后未知位置显式处置。被否：文件名去重 + 内存游标（换路径重复、重启丢失）。已接受并归档（2026-12-27） |
| P3–P7 实施包 | `orchestrate-live-interaction` / `add-storytelling-skill` / `persist-story-and-viewer-memory` / `add-unattended-safety` / `bind-director-to-avatar` → 纯 Rust 领域模块 + 依赖倒置端口 + 宿主接线；自动社交与回复候选统一走 `LiveDirector` 许可；故事段出声复用单一许可；未知/部分位置显式处置 | 可虚拟时钟与注入崩溃点验证；代价是真实混合场/生成/重启需操作员证据。已落地代码与单测，真机项待验证 |
| 策略修订 | 互动/致谢两条独立修订持久化 `workbench.chat.policy_revisions`；保存必须带 `expectedRevision`（缺失 `POLICY_REVISION_REQUIRED`、过期 `POLICY_REVISION_STALE`，先于写入拒绝）；保存即应用，生效点为下一次回复/致谢判定，不中断在途播放；`voice_mode` 会话模式变化同步 `conversation`/`mixed` 路由 | 旧修订不覆盖新值且不改路由；撤权/静音/接管/停止仍立即生效。已落地，真实在途播放/候选下的转换待操作员 |
| 试算与试读 | 策略试验台、致谢草稿试算、角色试读均为纯前端镜像宿主确定性规则（`policy-trial`/`gift-trial-model`/`persona-trial-model`），不调用模型、不保存、不播报、不改已应用修订；保存仍以宿主 `CONVERSATION_PREFS_INVALID`/`GIFT_POLICY_INVALID` 为准 | 界面可先验证草稿且不伪造已应用状态；代价是宿主规则变化需同步镜像与单测。已落地 |
| 设备电平 | 不伪造电平：删除动画电平条与装饰波形；输出峰值/RMS 只取自设备回执 `output_peak_q16`/`output_rms_q16`（回调累计实际写入样本，MAC 覆盖并校验成对/范围/RMS≤峰值），缺失/非法显示「设备电平不可用」；播放中由 `ProgressPump` 从认证回执约 100ms 节流上报并句末 flush | 真实输出设备诊断 1.0s 播放 11 次进度且末条与完成报告一致；全链路实机界面截图待操作员。已落地 |
| 任务分配与系统设置 | 按用途路由尚无后端字段：任务分配占位卡改为只读总览（汇总默认文本模型/默认语音配置/本场肖像与 FlashHead 目录），明示「按用途路由尚未接入」；系统设置新增只读「快捷键」（仅真实绑定的 `Alt+M`）与「数据位置」区块，不提供自定义/迁移/清理假控件 | 不新增命令/权限/契约字段；只读命令顺序 `await` 并在 `BUSY` 时重试一次。已落地 |
| P2 真机连续场 | 真机连续播放修复：`begin_narration` 先起收件再安装 narration/候选；`Controller::status()` 先读 `busy` 再克隆缓存视图；`mark_program_pending` 每句写 pending 断点且保留候选（`Program` 无候选返回 `NARRATIVE_PENDING_COMMIT`）；桌面包 `Cargo.toml` 镜像根 `sha2`/`nai-media-core` `opt-level=2`（workspace exclude 导致 debug 持锁 SHA-256 超设备 4ms 取锁预算） | 不放大任何时限/断言、不新增命令/权限/契约；真机 1800 秒场 `[soak] ok`，196 句全设备 `Complete`、零失败/零未知/零游标错位。已落地 |
| P5 真机收口 | 真实宿主进程强杀/重启验证七域记忆与 D03 四类崩溃点：6 次 `taskkill`/重启、110 项检查全过（记忆跨重启保持、同名异人/跨房/无 UID/纠错/遗忘/过期/预取失效、四类崩溃点归位与显式处置/去重事务） | 隔离数据根 + 真实 Tauri 命令（与 UI 记忆面板同接口）；不改生产代码、不改 34 ACC。已归档（2026-12-27） |
| P6 真机收口 | 真实宿主进程强杀/重启验证 S01 无人值守（五类故障/硬截止/租约/恢复重检/例外与预算出口，3 次 `taskkill`/重启、346 项检查全过）与 S02 复盘证据（13 事件/4 请求/费用/加盐脱敏/终止/跨重启）及 `v561_memory rollback` 跨重启演习；修复两处纯单测覆盖不到的宿主缺陷：S01 预检键 `authorization` 与存储明文密钥守卫冲突改 `authorized`（阻断码不变），七域记忆 `previous` 持久化以支持宿主回滚 | 故障仍经 S01 契约 `fault` 注入、未接入真实声卡/模型/数据库锁/直播管道；静音延迟为真实墙钟「到期→下一次 tick」差值；不改存储守卫、命令名、权限、前端与 34 ACC。已归档（`archive/2026-12-28-add-unattended-safety/`，UTC 2026-12-27T16:40Z） |
| P4 真机举证（部分闭环） | 真实宿主（隔离根仅播种默认根 `workbench.text_models`）3 次启动/3 次强杀（前两次后重启回读）、103 项检查：真实大纲 3 次成功（7/7/8 条）、投票/改票/采纳/平票/活跃/无票/撤销/备用/回滚/持久化/知识隔离全过；`generate-paragraph` 真实调用被激活推理模型 `agnes-2.5-flash` 耗尽 1024 输出上限阻塞（`RESPONSE_TRUNCATED`→`STORY_QUOTA_EXHAUSTED`）；修复段落提示词与既有 20–40 秒/3–8 秒闸门脱节（固定 5 句×64–72 字=320–360 字，未放宽闸门），保留 debug-only `NAI_TRACE_STORY` 诊断 | 2.3/2.4 未勾、实施包保持活动；未改适配器输出上限/配置校验/契约/34 ACC；解除阻塞需授权放宽上限或改配非推理模型后重跑脚本。见 [P4 故事技能真机举证](docs/reports/2026-12-28-v61-p4-story-real.md) |
| P8 基线场 | 真实宿主（隔离 `--data-root`，默认纯语音 audiocpp 会话配置 + 授权 4 文件 80 句文本库，无弹幕/无 LLM/无数字人）执行 600 秒 10 分钟基线：`scripts/check-v561-p8-baseline.mjs` 每秒采样 inbox/catalog、每 5 秒采样进程内存与 GPU，`[p8-baseline] ok`（`elapsed_ms=600005`、`history_delta=83`、`settle_events=83` 全 `Complete`、`problems=[]`）；记录构建/环境/延迟分位（首声估计 2744 ms、句间估计静默 p50 2253.3/p95 3171.3 ms）/队列峰值（0）/内存（宿主 `nai-*` 峰 104.8 MB、WebView2 峰 1095.5 MB、WSL 峰 8504.9 MB）/显存（2204→2362 MB，+158 MB；温度峰 68 °C、功耗峰 117.61 W）/音画偏差未测（未启动数字人，HEAD-01 受 SETUP-01 内存缺口未测）/费用 ¥0（`llm_calls=0`）/失败 0 | 3.1 仅完成第 1 步；30 分钟混合（需真实评论/问答与授权文本模型）、2 小时干预、4–8 小时长稳及 3.2/3.3 待操作员，3.1 保持未勾、实施包保持活动；V5.6.1 ≤300 ms 已备句间预算不作达标宣称；未改生产代码/契约/34 ACC。见 [P8 10 分钟基线](docs/reports/2026-12-28-v61-p8-baseline.md) |

| P3 桥订阅真机证 | 真实宿主订阅模式（默认地址 8796 → `scan_subscription`，`direct=true`、`caps=STREAM_CAPS`）经 `NAI_DANMAKU_EVENT_PORT_FILE` 端口文件契约接入回环 TCP v1 事件源（本机无 danmaku 采集器时的合成注入），脚本 `scripts/check-v561-p3-bridge-real.mjs` 170 项检查全过 `[p3-bridge] ok`：信封矩阵/筛选/队列上限 16 与问句驱逐/断线重连/端口顺延/切房代次/手动与自动社交/策略修订/智能审核 FAQ 与 `LLM_NOT_CONFIGURED` 拒答回退（`ReplyTiming`）/静音接管撤权/停止；8 次完播 667,358 样本≈27.81 s、2 次 `SOFTWARE_STOPPED`、0 `NAI_STREAM_*`/panic | 事件为合成 v1 信封，非真实平台评论、非 30 分钟混合场；未覆盖数字人/真实文本模型；未改生产代码/契约/34 ACC；2.2 与总规格 4.1/4.2/4.3 保持未勾、包保持活动。HTTP 入站与 `remember_gifters` 路径见下条。见 [P3 真实弹幕桥与实时互动真机证据](docs/reports/2026-12-28-v61-p3-bridge-real.md) |
| P3 HTTP 入站真机证 | 真实宿主经 `configure_address` 配到回环非 8796 端口（`http://127.0.0.1:51378`，`direct=false`、`caps=null`），HTTP 监听桥 `POST /api/danmaku`；脚本 `scripts/check-v561-p3-bridge-http-real.mjs` 131 项检查全过 `[p3-http] ok`：请求级 11 项校验（含 `/api/events` 返回 400）、聊天 7 条入列（无 `uid`、无 `display`）与 10 次过滤/去重/范围拒绝、nai_v1 社交 14 `filtered`/3 `stale`/未知字段 400/跨房 `scope_mismatch`/`gift_value` 越界丢弃、16 总与 8 社交容量（满队问句 `full` 无驱逐）、`previous_activity` 聚合、`remember_gifters` 落库 `workbench.chat.viewer_gift_memory`（64 位 hex 键、值=礼物 `occurred_at_ms`、无明文）、已记住送礼者优先且不合并（2 次完播）与普通新访客合并（1 次完播）、重启保持、同 UID 11 s 后再进房被接受并可预览欢迎；L1 3 次 + L2 2 次完播 `played==samples`，0 panic | 载荷为合成 JSON，非真实平台评论、非 30 分钟混合场；**宿主无 10 分钟欢迎冷却**、`remember_gifters` 仅 `direct=false` 生效、HTTP 行无 `display`、路由仅 `/api/danmaku`（与 ACC-V561-LIVE-03 `/api/events` 文字不一致，未改 ACC/registry）；未改生产代码/契约/34 ACC；2.2 与总规格 4.1/4.2 保持未勾、包保持活动。见 [P3 HTTP 入站与送礼记忆欢迎真机证据](docs/reports/2026-12-28-v61-p3-bridge-http-real.md) |

## 4. 模块清单与进度
| 模块 | 状态 | 说明 |
| --- | --- | --- |
| `implement-v61-night-studio` 总规格 | 进行中（整包验收未勾） | 15 需求 / 33 场景 / 22 任务；1.1 走查、9.1 视口、3.2 真机连续 30 分钟场、6.1/6.2 真机记忆/断点、7.1/7.2 真机无人值守/复盘证据与 9.2 的 10 分钟纯语音基线已形成，任务按整包验收保持未勾 |
| `add-narrative-library` | 已归档（2026-12-27） | 3.1 已勾并归档至 `openspec/changes/archive/2026-12-27-add-narrative-library/`，主规格 `openspec/specs/narrative-library/spec.md`；3.2 真机 30 分钟由总规格承载 |
| P2 3.2 真机连续场 | 已完成证据（本机真机，总规格任务未勾） | `scripts/check-v561-p2-soak.mjs` 真机 1800 秒场 `[soak] ok`（`history_delta=196`、`device_completed_samples=115`、`cursor_mismatch_samples=0`、`problems=[]`）；证据在 `target-windows/tmp/v61-p2-soak-1800/`（不入库）；详见 [P2 3.2 真机连续场](docs/reports/2026-12-27-v61-p2-soak.md) |
| `introduce-live-director` | 进行中 | 1.1/1.2/2.1 已勾；2.2 已于 2026-12-28 取得本机真机部分证据（真实桥订阅链 + HTTP 入站 + 自动社交/回复候选经单一导演许可与 `ReplyTiming`：`[p3-bridge] ok 170`、`[p3-http] ok 131`），但非真实混合场，2.2 保持未勾；2.3 待门控/CI |
| `orchestrate-live-interaction` | 进行中 | 1.1/1.2/2.1 已勾；2.2 已于 2026-12-28 在本机以合成 v1 信封/合成 HTTP 载荷取得部分真机证据（`[p3-bridge] ok 170`、`[p3-http] ok 131`），30 分钟真实混合场待操作员，2.2 保持未勾 |
| `add-storytelling-skill` | 进行中 | 1.1–1.3、2.1、2.2 已勾；2026-12-28 真机 103 项检查（真实大纲/投票/撤销/备用/回滚/重启/知识隔离）通过，但 `generate-paragraph` 被推理模型 `agnes-2.5-flash` 的 1024 输出上限截断（`RESPONSE_TRUNCATED`→`STORY_QUOTA_EXHAUSTED`）；2.3/2.4 保持未勾、待授权放宽上限或改配非推理模型后重跑 |
| `persist-story-and-viewer-memory` | 已归档（2026-12-27） | 2.3 真机验证已勾并归档至 `openspec/changes/archive/2026-12-27-persist-story-and-viewer-memory/`，主规格 `openspec/specs/seven-domain-memory/spec.md`；`scripts/check-v561-p5-memory-real.mjs` 110 项检查（6 次强杀/重启） |
| `add-unattended-safety` | 已归档（`archive/2026-12-28-add-unattended-safety/`，UTC 2026-12-27T16:40Z） | 2.3 真机验证已勾并归档；主规格 `openspec/specs/unattended-safety/spec.md`（4 需求）与 `openspec/specs/session-evidence-review/spec.md`（3 需求），Purpose 已手写；`scripts/check-v561-p6-safety-evidence-real.mjs` 346 项检查（3 次强杀/重启）；真机修复 2 处宿主缺陷（预检键 `authorized`、记忆 `previous` 持久化） |
| `bind-director-to-avatar` | 进行中 | 1.1/1.2/2.1/2.2 已勾；2.3 真机场次待操作员 |
| `qualify-autonomous-live` | 进行中 | 1.1/1.2、2.1–2.3 已勾；3.1 的 10 分钟纯语音基线已于 2026-12-28 真机执行（`scripts/check-v561-p8-baseline.mjs`，600 秒 `[p8-baseline] ok`、`history_delta=83`、`problems=[]`）；3.1 其余三步（30 分钟混合/2 小时干预/4–8 小时长稳）与 3.2/3.3 待操作员 |
| 夜航工作台 UI（`ui/night/`） | 已完成 | `core/session/nav/ui/shell/live/pages-*/panels` 与纯函数模型；深色 6 入口 16 页；统一未保存离开守卫（7 面板 + 页签切换）；双宿主走查 32/32、视口 36/36 |
| 策略修订与试算 | 已完成（非真机验证） | 运行中修订/生效点/旧修订拒绝、互动模式运行中生效、草稿试算→显式应用、致谢草稿试算与校验、角色试读与回复规则编辑 |
| 设备电平与采样 | 已完成 | 输出回执峰值/RMS、`ProgressPump` 约 100ms 进度、界面静态电平与设备采样进度；无回执显示不可用 |
| 观察与只读界面 | 已完成 | 逐请求台账（`v561_session_evidence` status/trace）、技能管理 7 卡、任务分配总览、系统设置快捷键/数据位置 |
| 34 ACC / 真机 A–H | 未开始（2 passed / 1 blocked / 31 pending） | `tests/v561/registry.yaml` 未改；等操作员同场点验，不以单测冒充 |

## 5. 接口约定
- `v561_live_inbox` 的 `configure_conversation`/`configure_gifts` 必须携带 `expectedRevision`；状态视图含 `conversation_revision`/`gift_revision`；无变化重复保存幂等不增修订。
- `v561_live_status` 的 `samples`/`played_samples`/`output_peak_q16`/`output_rms_q16` 来自设备认证回执；`ProgressPump` 在回执交换后取快照、去重并节流 100ms、句末 flush，经 `v561_live_control` 以 `Starting`+`busy` 事件沿用当前播放 code 上报。
- `v561_live_safety`（`Mute`/`Takeover`）与 `Alt+M` 全局静音语义不变；静音后须结束本场重开才恢复输出，未收到回执显示「状态未知」。
- `v561_narrative_library(request)` → `CatalogView`：`list / set-config / add-reference / remove-reference / relocate-reference / refresh / rollback / clear-unknown`；错误码 `NARRATIVE_*`；写入走 `compare_workbench_setting` CAS，拒绝未知 `schema_version`。`v561_live_begin_library()` → 选授权库下一段并设置 `pending_candidate`；`mark_pending` 仅在 `commit_grant` + 设备 `start` 成功后落盘。
- 断点语义：仅 `PlaybackState::Complete` 调用 `commit_sentence` 同时更新游标与播放历史；`Partial`/`Unknown`/`NARRATIVE_SOURCE_CHANGED` → `mark_unknown()` 并禁止自动续播，须显式 `clear-unknown`。
- P5 命令面：`v561_memory`（`status/check-prefetch/query/summary/remember/correct/forget/temporary-context/purge-expired/record-played-fact/commit-resume/rollback`）与 `v561_playback_checkpoint_command`（`status/prepare/synthesized/sample/device-complete/crash/restart/resolve-unknown/cancel`）均持久化到独立数据根 `workbench_setting` CAS；真机证据走同一 Tauri 命令接口。
- 真机连续播放修复：内容库每句开播前 `mark_program_pending` 克隆 `pending_candidate` 写 `mark_pending(index)` 且不清空候选（同内容多句共用），内容末句 `commit_program_receipt` 成功后由 `next_program_candidate` 换候选；`NarrationSource::Program` 无候选或写失败返回 `NARRATIVE_PENDING_COMMIT` 拒绝开播。空会话 `begin_narration` 先 `StartVoice`/`StartChat`/`StartMixed`（及 `EnableSmart`/`EnableAutoSpeak`）再在锁内复核安装 narration/候选；`Controller::status()` 先读 `busy` 再克隆缓存视图；`apps/workbench-desktop` 被根 workspace exclude，其 `Cargo.toml` 镜像根 `[profile.dev.package.sha2]`/`[profile.dev.package.nai-media-core]` 的 `opt-level = 2`（勿移除，否则 debug 设备取锁超时）。
- 选择策略：`sequential`（按来源路径稳定排序）、`random_without_replacement`、`interest_weighted`（按条目权重加权无放回）；耗尽按 `on_exhaustion: rotate | end`。
- `v561_tts_settings`/`v561_semantic_settings` 的 `read` 短暂持有宿主导入锁：并发读会返回 `BUSY`，界面改为顺序 `await` 并在 `BUSY` 时重试一次。
- 试算/试读模型：`ui/night/policy-trial.tsx`、`gift-trial-model.ts`、`persona-trial-model.ts` 镜像宿主 `ConversationPreferences::normalize`/`reply_permitted`（字数上限默认 96、屏蔽词跳过 `rule_blocked`、出口 `reply_blocked`）/致谢模板校验；角色页 `ConversationSettings` 保存只有 1 处带 `expectedRevision` 的 `configure_conversation`。
- 弹幕桥：默认地址 `{port:8796}` 走 `scan_subscription`（订阅模式 `direct=true`、`caps=STREAM_CAPS`、`allow_social/show_direct_comments=true`），端口文件优先 `NAI_DANMAKU_EVENT_PORT_FILE`、否则 `NAI_DANMAKU_ROOT/logs/.event_port`，候选为端口文件端口 + `8796..8806`；非 8796 端口走 HTTP 监听（`direct=false`、`caps=None`，`smart_admission` 为 no-op；`remember_gifters` 的 `refresh_gift_memory` 仅在桥 `running() && !direct()` 时生效，`workbench.chat.viewer_gift_memory` 以 `SHA-256("nai:viewer-gift:v1\0douyin\0<room>\0<uid>")` 为键存礼物 `occurred_at_ms`、30 天保留/256 位上限，**当前无 10 分钟欢迎冷却**；HTTP 入站行无 `display` 字段、路由仅 `POST /api/danmaku`）。订阅链断开后 `pending/seen` 清空、未处置候选行回 `received`、`generation+1` 退避 1s→5s 重连；同房新 `generation` 经 `adopt_stream_scope` 撤销旧社交待审行（`expired`），旧代次事件计 `stale_generation`；`v561_live_stop` 使导演 `epoch+1`，`terminated` 在进程内无重置入口。
- 2026-12-27 的界面收尾未新增命令、权限、protobuf 字段或 OpenSpec 需求；策略修订轮未改 protobuf/OpenSpec。

## 6. 验证基线（2026-12-28，P3 HTTP 入站与送礼记忆欢迎真机证据）
| 检查 | 结果 |
| --- | --- |
| `tests/v561/*.test.cjs`（`NAI_CONTRACT_PYTHON` 指向本机 venv、`CARGO_TARGET_DIR=target-windows/build`） | **54 passed / 0 failed**（12.61s） |
| 双宿主走查 `check-v561-pages.mjs --host both` | **32/32 clean**（沿用 2026-12-27 读数，本轮未改前端） |
| 双宿主视口 `check-v561-viewports.mjs --host both` | **36/36 场景、90/90 断言**（沿用 2026-12-27 读数，本轮未改前端） |
| 桌面串行 Rust 单测 | **171 passed / 0 failed / 6 ignored**（20.59s） |
| host `cargo test -p nai-workbench-host --lib` | **21 passed / 0 failed**（0.66s） |
| 引擎 `--lib` | 147 passed / 0 failed / 10 ignored（沿用，上轮读数） |
| `cargo clippy --offline --manifest-path apps/workbench-desktop/Cargo.toml --all-targets -- -D warnings` | 通过（`Finished dev` 2.42s） |
| host clippy | 通过（沿用上轮读数） |
| `cargo xtask schema --check` | 35 capabilities（3 frozen, 32 draft）/ 327 protobuf messages，无漂移（PATH 须指向 rustup 工具链 rustfmt） |
| `cargo xtask check --secrets` | 4085 文件 0 诊断 |
| `openspec validate --all --strict --no-interactive` | **206 passed / 0 failed** |
| `node scripts/check-v561-registry.mjs` | 34 ACC，2 passed / 1 blocked / 31 pending |
| 真机 P2 3.2 连续场（`check-v561-p2-soak.mjs --seconds 1800`，`v61-p2-soak-1800/`） | **[soak] ok**：`elapsed_ms=1800005`、`samples=1735`、`history_delta=196`、`final_round=3`、`distinct_contents=4`、`max_history_step=1`、`device_completed_samples=115`、`cursor_mismatch_samples=0`、`problems=[]`；196 条 settle 全 Complete、0 条 `NAI_STREAM` 诊断 |
| 真机 P5 6.1/6.2（`check-v561-p5-memory-real.mjs`，`v61-p5-memory-real/`） | **`[p5] ok 110 checks`**：6 次 `taskkill`/重启、四类崩溃点归位、显式处置/去重、记忆跨进程保持（`prefetch_epoch=12`、2 墓碑、1 已播事实、`resume night-01/main/v1/4800/2`） |
| 真机 P6 7.1/7.2（`check-v561-p6-safety-evidence-real.mjs`，`v61-p6-safety-real/`） | **`[p6] ok 346 checks`**：3 次 `taskkill`/重启；S01 五类故障静音延迟 250/265/248/247/242 ms、硬截止 439 ms、租约 301/297 ms、重启后过期租约 4714/2547 ms、恢复重检不自动出声；S02 13 事件/4 请求、费用「已知 ¥1.450000 + 2 笔未知」、加盐脱敏、跨重启保持；回滚演习撤销 `scratch` 保留已播事实且跨重启回滚成功 |
| 真机 P4 故事技能（`check-v561-p4-story-real.mjs`，`v61-p4-story-real/`） | **`[p4] ok 103 checks`**：3 次启动/3 次强杀（前两次后重启回读）；真实大纲 3 次成功（7/7/8 条，3255/4989/3001 ms）；`generate-paragraph` 阻塞 `STORY_QUOTA_EXHAUSTED`（跟踪 `RESPONSE_TRUNCATED out_tokens=1024 text_len=0`）；投票/改票/采纳/平票/活跃/无票/撤销/备用/回滚/重启逐字段保持/记忆与 FAQ 零写入全过；sqlite `workbench.story_skill` `revision=22`、`previous=null`；2.3/2.4 未勾、包仍活动 |
| 真机 P8 3.1 10 分钟基线（`check-v561-p8-baseline.mjs`，`v61-p8-baseline-600/`） | **`[p8-baseline] ok`**：`elapsed_ms=600005`、`samples=582`、`sys_samples=118`、`history_delta=83`、`settle_events=83`（全 `Complete`）、`device_completed_samples=40`、`problems=[]`；首声估计 2744 ms、句间估计静默 p50 2253.3/p95 3171.3/p99 3397.1 ms；宿主 `nai-*` 峰 104.8 MB、WebView2 峰 1095.5 MB、WSL 峰 8504.9 MB；显存 2204→2362 MB（+158）、温度峰 68 °C、功耗峰 117.61 W；队列峰值 0；费用 ¥0；音画偏差未测（未启动数字人）；3.1 保持未勾、包仍活动 |
| 真机 P3 桥订阅链与互动（`check-v561-p3-bridge-real.mjs`，`v61-p3-bridge-real/`） | **`[p3-bridge] ok 170 checks`**（`elapsedMs=64140`，2026-12-28T03:26:07Z→03:27:11Z）：端口文件接入（58618→63503）、信封矩阵 18 行、队列满 16 `chat_full` 与问句驱逐 `chat_displaced`、断线重连（`reconnecting`、`pending/seen` 清空）、手动 `preview/confirm` 完播、策略修订 0→1 与 `REQUIRED/STALE/INVALID`、自动欢迎/关注/合并礼物/点赞出声、`generation 1→2` 撤销旧社交、静音/接管打断（`SOFTWARE_STOPPED`）并拒新许可、FAQ `answered` 与 `LLM_NOT_CONFIGURED` 拒答回退 `model_fallback` 带 `ReplyTiming`（39/41）、屏蔽词 `rule_blocked`、`live_stop` 清空并使 epoch 3→4；8 次完播 667,358 样本≈27.81 s、0 `NAI_STREAM_*`/panic；**事件为本机回环 TCP 合成注入，非真实平台评论/非混合场**；2.2 与总规格 4.1/4.2 保持未勾、包保持活动 |
| P3 HTTP 入站证据提交 CI（`ed08c91`，run `52226093712`） | 双平台 `completed/success`，两个 job 各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success（Ubuntu `04:43:50Z→04:50:21Z`、Windows `04:43:49Z→04:58:29Z`；Ubuntu `04:42:20Z→04:51:32Z`、Windows `04:42:21Z→05:06:08Z`；稀疏观测 `04:46:48Z→05:07:06Z`，`04:42:34/04:54:55` 两次匿名配额提示不判态，`05:07:06Z` 读到完成态、`05:07:18Z` 核对 jobs） |
| P3 HTTP 入站与送礼记忆欢迎真机（`check-v561-p3-bridge-http-real.mjs`，`v61-p3-bridge-http-real/`） | **`[p3-http] ok 131 checks`**（`elapsedMs=34407`，2026-12-28T04:36:53Z→04:37:27Z）：`http://127.0.0.1:51378`（`direct=false`、`caps=null`、`stream_stats` 全 0、不写桥日志）；请求级 11 项 400 `invalid`（含 `/api/events`、`Content-Length:20000`）；聊天 7 条入列（无 `uid`、无 `display`）、10 次拒绝；社交 14 `filtered`/3 `stale`/未知字段 400/跨房 `scope_mismatch`/`gift_value>1e8` 丢弃；8 社交 + 8 聊天 = 16、第 9 社交/第 17 聊天/满队问句 `full`；`previous_activity` 聚合；`remember_gifters` 落库 `viewer_gift_memory` 单键 `9bbf427c…`（值=礼物 `occurred_at_ms`、无明文）；已记住送礼者优先不合并（2 次完播）vs 普通对合并（1 次完播）；L2 重启保持并复现优先（2 次完播）；同 UID 11 s 后再进房被接受且可预览欢迎（无 10 分钟冷却）；L1 6 行/L2 4 行 `voice-check`，5 次完播 `played==samples`、0 panic；**合成载荷，非真实平台评论/非混合场**；2.2 与总规格 4.1/4.2 保持未勾、包保持活动 |
| P3 桥订阅证据提交 CI（`79ad1c7`，run `52217717471`） | 双平台 `completed/success`，两个 job 各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success（Ubuntu `03:34:55Z→03:43:03Z`、Windows `03:35:30Z→03:55:26Z`；Ubuntu `03:33:29Z→03:44:30Z`、Windows `03:33:29Z→04:07:00Z`；稀疏观测 `03:33:32Z→04:07:53Z`，`03:47:34/03:55:41` 两次匿名配额提示不判态，`04:07:53Z` 读到完成态并核对 jobs） |
| P8 基线提交 CI（`d5a565a`，run `52206994425`） | 双平台 `completed/success`，两个 job 各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success（Ubuntu `02:07:56Z→02:16:01Z`、Windows `02:08:15Z→02:23:21Z`；Ubuntu `02:06:34Z→02:17:26Z`、Windows `02:06:35Z→02:31:50Z`；稀疏观测 `02:06:37Z→02:43:01Z`，`02:34/02:38` 两次匿名配额提示不判态，`02:43:01Z` 读到完成态并核对 jobs） |
| P5 归档提交 CI（`553018a`，run `52132305387`） | 双平台 `completed/success`，各 22 步全绿，step 12「Workbench engineering scope」双平台 success（Ubuntu `15:45:01Z→15:52:35Z`、Windows `15:45:03Z→16:13:05Z`；稀疏观测 `15:45:11Z→16:21:47Z`，完成态三次读到）；docs 回填仅观测 1 次，不宣称完成态 |
| P6 归档提交 CI（`e54dc00`，run `52139994537`） | 双平台 `completed/success`，各 22 步全绿，step 12「Workbench engineering scope」双平台 success（Ubuntu `16:47:01Z→16:56:10Z`、Windows `16:47:03Z→17:15:58Z`；稀疏观测 `16:47:02Z→17:16:29Z`，7 次轮询无配额提示） |
| P4 真机举证提交 CI（`f1578dd`，run `52199377598`） | 双平台 `completed/success`，各 22 步全绿（`BAD []`），step 12「Workbench engineering scope」双平台 success（Ubuntu `01:04:57Z→01:11:30Z`、Windows `01:05:35Z→01:25:54Z`）；Ubuntu `01:03:27Z→01:12:35Z`、Windows `01:03:27Z→01:37:56Z`；稀疏观测 `01:03:24Z→01:40:04Z`，两次匿名配额提示不判态，01:40:01Z 读到完成态并核对 jobs |
| 本机 `cargo xtask check --profile workbench` | 停在 `nai-foundation-sqlite` symlink 特权测试 `os error 1314`（无特权），断言未放宽，以 CI 同参结果为准 |

## 7. 已知风险
- 本机 `cargo xtask check --profile workbench` 受无 symlink 特权阻塞；CI unix 分支通过，不放宽断言，以 CI run 同参为准。
- 可用提交内存约 6.24 GiB 低于 FlashHead 独立加载约 18.45 GiB 峰值 ⇒ P7/P8 与 M0 验收受阻。
- 真机 A–H、总规格 4.1–4.3/5.1–5.2/8.2/9.2/9.3、v60 房间证据、故事真机场次依赖操作员；run06/run07 曾因 600s 窗口内无精确评论空窗失败。总规格 3.2（真机 1800 秒场）、6.1/6.2（真机 110 项记忆/断点检查）与 7.1/7.2（真机 346 项无人值守/复盘/回滚检查）已有 2026-12-27 证据；故事真机场次已有 2026-12-28 部分真机证据（真实大纲/投票/撤销/备用/回滚/重启/知识隔离 103 项，`[p4] ok`），但 `generate-paragraph` 被已激活推理模型 `agnes-2.5-flash` 的 1024 输出上限截断（`RESPONSE_TRUNCATED`→`STORY_QUOTA_EXHAUSTED`，同场三次大纲调用均成功），2.3/2.4 与总规格 5.1/5.2 均未勾；解除阻塞需授权放宽输出上限（适配器 `OutputLimit`/配置校验/schema/测试）或改配非推理模型后重跑脚本。以上总规格任务按整包验收保持未勾；总规格 9.2 的 10 分钟纯语音基线已于 2026-12-28 真机执行（[P8 10 分钟基线](docs/reports/2026-12-28-v61-p8-baseline.md)：600 秒 `[p8-baseline] ok`，无弹幕/无 LLM/无数字人，音画偏差未测、V5.6.1 ≤300 ms 已备句间预算未达标宣称；30 分钟混合、2 小时干预、4–8 小时长稳与 9.3 仍未做）；S01/S02 故障经契约注入，未接入真实声卡/模型/数据库锁/直播管道；4.1/4.2 相关链路已于 2026-12-28 在本机取得部分真机证据：订阅路径 `[p3-bridge] ok 170`（真实桥订阅链/筛选/队列/重连/切房/切端口/手动与自动社交/策略修订/智能审核/静音接管/停止）与 HTTP 入站路径 `[p3-http] ok 131`（`direct=false` 的 `/api/danmaku` 请求级校验、聊天/社交过滤与容量、`remember_gifters` 哈希记忆与优先/合并欢迎、重启保持）；但两者均为合成载荷，非真实平台评论、非 30 分钟混合场，且实测宿主无 10 分钟欢迎冷却、`remember_gifters` 仅 HTTP 入站路径生效、HTTP 行无 `display`、路由仅 `/api/danmaku`（ACC-V561-LIVE-03 的 `/api/events` 文字不一致，待评审），4.1/4.2/4.3 仍按整包口径保持未勾。
- 桌面包 `apps/workbench-desktop` 被根 workspace exclude：媒体路径的 `sha2`/`nai-media-core` `opt-level=2` 必须在 `apps/workbench-desktop/Cargo.toml` 镜像保留，否则 debug 宿主设备取锁超时导致 `AUDIO_PLAYBACK_IO_FAILED`；30 分钟真机场证据只在本机 `target-windows/tmp/`（不入库）。
- 试算/试读为界面侧镜像：宿主 `normalize`/`reply_permitted`/`GIFT_POLICY_INVALID`/`CONVERSATION_PREFS_INVALID` 规则变化需同步模型与单测；人设/规则语气仅在模型判定时生效，试读不调用模型、不覆盖模型语气。
- 按用途路由（任务分配）尚无后端字段；界面只读总览，不能按用途选模型。
- 根与桌面 workspace 存在存量 rustfmt 差异与偶发 `LNK1104`（无 lock 报错，重试即过）；本机 `target-windows/tool-cache/cargo/bin/rustfmt.exe` 为 0 字节会导致 Node spawnSync `EFTYPE`，`schema --check` 需 PATH 指向 rustup 工具链 rustfmt 与 `protoc-review/bin`。
- WebView2 走查需 `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox`；改前端后未重编 exe 会测到旧内嵌前端。
- 后台全仓 `grep` 会挂起（曾 2m17s），检索须用 Grep 工具或精确路径。

## 8. 待办
1. 操作员真机证据（主阻塞）：3.2 与 6.1/6.2 已于 2026-12-27 在本机真机执行并留证据（[P2 3.2 真机连续场](docs/reports/2026-12-27-v61-p2-soak.md)、[P5 真机记忆与归档](docs/reports/2026-12-27-v61-p5-memory-real.md)），7.1/7.2 已以宿主注入口径验证（[P6 真机无人值守与复盘证据](docs/reports/2026-12-27-v61-p6-unattended-real.md)，未接入真实声卡/模型/数据库锁），故事真机场次于 2026-12-28 完成可闭环部分（[P4 故事技能真机举证](docs/reports/2026-12-28-v61-p4-story-real.md)，103 项通过，段落生成被推理模型 1024 上限阻塞），总规格任务按整包口径未勾；按 [发布核对口径与操作员清单](docs/reports/2026-12-27-v61-release-qualification-runbook.md) §4 逐项执行其余项并落证据到 `docs/reports/`，按 `tests/v561/registry.yaml` 的 `environment`/`evidence` 更新 ACC，再跑 registry 与 OpenSpec 校验后勾任务：总规格 4.1–4.3、5.1–5.2、8.2、9.2、9.3；v60 房间证据；故事段落生成解除阻塞后重跑 `check-v561-p4-story-real.mjs`；总规格 9.2 的 10 分钟纯语音基线已于 2026-12-28 执行（[P8 10 分钟基线](docs/reports/2026-12-28-v61-p8-baseline.md)），余 30 分钟混合、2 小时干预、4–8 小时长稳待做；总规格 4.1/4.2 与 P3 2.2 已以本机合成注入取得部分证据（[P3 真实弹幕桥与实时互动真机证据](docs/reports/2026-12-28-v61-p3-bridge-real.md)、[P3 HTTP 入站与送礼记忆欢迎真机证据](docs/reports/2026-12-28-v61-p3-bridge-http-real.md)：订阅路径 170 项 + HTTP 入站/`remember_gifters` 131 项），真实平台场次仍待补；若需满足总规格 I01「同一 UID 默认 10 分钟冷却」与 ACC-V561-LIVE-03 `/api/events` 措辞，须先评审实现/规格修订（本轮未改），HTTP 行 `display` 与 `remember_gifters` 仅 HTTP 路径生效同样待评审。
2. 5 个活动实施包按真机证据逐项勾选并归档：`introduce-live-director` 2.2/2.3、`orchestrate-live-interaction` 2.2、`add-storytelling-skill` 2.3/2.4（待放宽输出上限或改配非推理模型后重跑）、`bind-director-to-avatar` 2.3、`qualify-autonomous-live` 3.1 其余三步与 3.2–3.3。
3. TTS/数字人全链路实机界面截图待补。
4. 34 ACC 放行（2/1/31）需按 T/E/U 组合核查；任何越权、双播、错分支、重复结算、部分冒充完播、泄露或停后复活均阻断放行。

## 约束锚（防漂移）
- 不切换 V5.6.1 执行基线、不改 34 ACC、无向前兼容、不新增云依赖或第二套内核；安全控制（静音/接管/结束）始终可抢占；仅 `Complete` 提交播放游标与历史。
- 不伪造界面控件或已应用状态：试算/试读只读、不保存、不播报、不改已应用修订；无后端契约的字段不造假表单、不伪造数据根路径/迁移/改键。
- 真实证据与测试/CI 分开陈述：未观测到 CI 绿不得宣称绿；操作员真机项不单测/走查冒充。
