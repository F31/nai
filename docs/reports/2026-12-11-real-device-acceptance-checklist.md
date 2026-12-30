# 真机点验清单（交操作员执行，2026-12-11）

## 用途与边界

- 本清单把 8 个 V5.6.1 change 中**唯一未闭合的真机点验项**整理为可执行步骤，交操作员在真实机器/真实房间执行。
- 本机已完成：全部代码、文档、门控、CI（双平台全绿），生产 audiocpp 服务在线（见「全局前置」）。
- **本清单不修改任何 OpenSpec change 状态、不勾选任何 task、不升级任何 ACC**。每项点验通过并由操作员回填证据后，才由维护者按「证据→勾选→归档」顺序闭合。
- 判据口径来自各 change 的 `docs/reports/2026-12-08-*.md` 实测报告与 `tasks.md`，本清单只做归集与可操作化，不改判据。

## 全局前置（任一不满足则先修复，再开始点验）

| 前置 | 判据 | 当前实测 |
| --- | --- | --- |
| audiocpp CosyVoice3 服务 | `GET http://127.0.0.1:8080/health` → `status:ok`、`backend:cuda`；空 voice 请求 `POST /v1/audio/speech` 返回有效 WAV（`default_voice_preset` 生效）。`/v1/audio/voices` 当前返回 `[]` 属正常，不得据此判服务不可用；D4 注册具名音色后再按 D4 判据核对预设出现 | 2026-12-22 复核通过：systemd `audiocpp-cosyvoice3.service` 使用正式目录 `/opt/audiocpp/bin/audiocpp_server`（PID 874217）；Windows 侧空音色合成 HTTP 200 / 293804 字节 WAV / 8.55s |
| danmaku 采集器 | 进程存活、`logs/.event_port` 指向的端口在监听（本机实测曾为 8797）、房间**实际开播且弹窗可见内容流动** | 需操作员确认；run03/04/06 阻塞即因窗口内无真实评论 |
| Windows 工作台 | `target-windows/build/debug/nai-v561-voice-workbench.exe` 为当前 HEAD 构建（`--smoke` 与 PE GUI 子系统校验通过）；开播页可见「本场状态」语音/画面/OBS 三徽标 | 2026-12-23 复核并补构建：此前默认路径 exe 缺失，仅剩 12-13 及更早的隔离副本（均早于 HEAD）；已从 `apps/workbench-desktop` 重建并冒烟通过（`WORKBENCH_VOICE_SMOKE_READY`，subsystem=2） |
| 音频设备 | 本机默认播放设备可用、非独占占用；试听可直接出声 | 需操作员确认 |
| 测试评论同步 | 操作员能在约定窗口内**同时**操作工作台与房间，按步骤发出指定测试评论 | 需操作员排期；这是 run06 的唯一缺口 |

> 关键历史教训：`v561-tts-audiocpp-backend` 的 run-02 收件/审核已过、run-06 子进程拓扑（生产同款 `nai-v561-audition-control.exe` + `nai-v561-stream-audio-output.exe`）与 600s 阶段窗口均已就绪，事件流窗口内有 840 条事件——**唯独没有操作员测试评论**。所以点验前务必先确认「房间开播 + 操作员就位」，否则Again会是一次空窗超时。

> **2026-12-22 勘误（服务端口与音色判据）**：上表初版写 `50000/health` 与 `voices=["zhizi-ref"]`，那是 12-11 当时的运行面。12-12 起 `audiocpp-cosyvoice3.service` 迁至端口 8080（依据 `2026-12-12-flashhead-round4.md`、`2026-12-12-flashhead-round5.md`、`2026-12-13-segmented-voice-replies.md`），由 `default_voice_preset` 提供默认音色，`/v1/audio/voices` 为空表；12-12～12-16 全部真实房间、音画与 30 分钟抽测均基于 8080。50000 只有正式静态配置 `/opt/audiocpp/config/cosyvoice3.json`（含 `zhizi-ref` 预设），当前未启动。本次同时把 systemd 二进制从旧构建目录切到 SHA256 一致的 `/opt/audiocpp/bin/audiocpp_server`（防缓存清理），端口与配置不变。本勘误只订正执行判据，不修改任何 change/ACC 状态。

> **开跑前门禁（2026-12-23）**：执行 `node scripts/check-real-device-readiness.mjs --seconds 15 --root <预创建的隔离数据根>`，只读核对 8080 TTS、danmaku 端口发现/顺延窗口与事件流有效信封、验收根是否存在。只有输出 `RESULT: READY` 且操作员已就位才启动 A 项执行器；`BLOCKED` 时按逐项缺口修复，避免无评论空窗。
>
> **编译环境处置（2026-12-26 run07 实测）**：若编译报 `frontendDist ... doesn't exist`，先跑 `node scripts/build-v561-voice.mjs` 重建 `target-windows/v561-voice-ui`（勿 `cargo clean`）；若并行 rustc 报 `0xc0000409 STATUS_STACK_BUFFER_OVERRUN`（提交内存不足），加 `-j 1` 单作业重试，不改断言。

---

## A. 同场纯语音验收（ACC-V561-TTS-01，优先级最高）

对应 change：`v561-tts-audiocpp-backend`，task 6。前置：全局前置全部满足。

1. 启动验收执行器 `real_same_room_voice_receipt_and_stop`（沿用 12-06/12-08 执行器），使用隔离的 Windows 验收数据根，确认根目录**预先创建**（run01 曾因未预创建在写 `tts.json` 处 `NotFound` 中止）。开跑前门禁输出 `RESULT: READY` 时会同时打印含 `--ignored --exact v561_same_room_acceptance::real_same_room_voice_receipt_and_stop --nocapture` 的确切命令（`--exact` 必须带模块前缀，否则命中 `0 tests` 静默空跑），直接复制执行即可，无需另查代码；执行后须看到 `running 1 test` 与 `waiting_for_operator_comment` 才算真正启动。
2. 执行器进入等待第一条测试评论窗口（600s）。操作员在房间发出**第一条约定测试问题**。
3. 观测：收件入表 → FAQ 精确命中 → audiocpp 合成 → **设备真实完播回执**。核对回执完整（非零样本 + 播放结束确认）。
4. 操作员发出**第二条约定测试问题**。在语音输出进行中（非零样本后）触发「停止」，记录停止耗时与清退结果。
5. 通过判据（两条评论证据齐全）：
   - 第一条：完整设备回执、完播；
   - 第二条：停止生效、耗时记录、无残留播报进程。
6. 证据留存：验收日志（含 event_id、revision、回执、停止耗时）、`target-windows/v60-same-room-acceptance-<run>/` 目录、脱敏事件采样。
7. 结果登记：ACC-V561-TTS-01 由 pending 升级仅在此步完成后进行；TTS-02..04 保持 pending。

---

## B. 一键开播与纯语音降级（`v561-one-click-audio-live`）

对应 task：真机点验（CUDA 失败自动降级、讲稿播报与回复穿插、停止清退）。

| 步骤 | 操作 | 通过判据 |
| --- | --- | --- |
| B1 CUDA 降级 | 在画面准备必然失败的环境（如 CUDA 不可用）点「一键开播」 | 状态轮询捕获白名单失败（`CUDA_PREPARATION_FAILED`/`CUDA_MEMORY_EXHAUSTED`/`HOST_MEMORY_EXHAUSTED`/`MODEL_PREPARATION_FAILED`/`PREPARATION_TIMEOUT`/`PREPARE_FAILED`/`PYTHON_CUDA_UNAVAILABLE`），自动切纯语音，上屏「画面准备失败（原因），已切换纯语音直播（无画面）」。`TTS_PREPARATION_FAILED` **不得**降级 |
| B2 讲稿播报 | 配置讲稿后开纯语音直播 | 按标点切句、上限 64 句（超出合并尾句）、循环；弹幕区显示「讲稿播报中 · 第 x/y 句 · 循环 · 弹幕回复优先」 |
| B3 回复穿插 | 播报期间发一条需回复的评论 | 弹幕回复优先，讲稿延迟至多一句；无回复候选/无审核在途/设备空闲才继续播报 |
| B4 互斥守卫 | 播报句间设备空闲期尝试开 AV / 私有试播 / 切换配置 | 均被拒，错误码 `LIVE_VOICE_ACTIVE` |
| B5 停止清退 | 点「停止纯语音直播」 | 播报立即终止、无残留语音、可再次开播 |

边界：降级只在准备阶段触发；播放期 `VISUAL_UNAVAILABLE` 保持原行为（清场待重备）。讲稿变更为下轮开播生效。

---

## C. 自动回答兜底（`v561-auto-answer-fallback`）

对应 task：开放问题实际回复、模型失败兜底播报、关闭兜底后原行为。

| 步骤 | 操作 | 通过判据 |
| --- | --- | --- |
| C1 默认模式 | 新装或从未保存互动偏好的机器，发一条开放问题（如「有顾客源的情况下用 Codex 可以做一款付费 App 吗？」） | 默认「混合」模式，问题由模型直接回答，不落「需人工」 |
| C2 已保存业务模式 | 若此前保存过「业务问答」 | 该选择被保留；开放问题只查 FAQ，未命中显示「需澄清」；切回「混合」后开放问题才自动回答 |
| C3 模型失败兜底 | 断开/不配置 LLM，发一条开放问题 | `LLM_NOT_CONFIGURED`/`LLM_REQUEST_FAILED`/`LLM_TIMEOUT`/`LLM_INPUT_TOO_LARGE` 时生成拒答话术候选，开启自动播报则下个 tick 播报默认「这个话题不方便回应，我们聊点别的。」；不谎称为真实答案 |
| C4 关闭兜底 | 关闭拒答话术播报，再发同类问题 | 维持原「需人工」静默行为 |

边界：屏蔽词命中仍直接跳过、输出违规仍标异常（安全守门，非人工队列）。

---

## D. 音色克隆 UI 点击链（`v561-voice-clone`）

对应 task 6：UI 点击链与录制真机验证。命令层与 E2E（上传→注册→重启→合成→删除回收）已由 ignored 测试两轮实测通过，本项只验真机交互。

| 步骤 | 操作 | 通过判据 |
| --- | --- | --- |
| D1 面板 | 语音配置音色行点「音色库」 | 右侧抽屉打开，列表可加载服务端音色 |
| D2 上传 | 上传授权参考音频（PCM16、24kHz、2–60s、≤20MiB），勾选权属确认 | 入库，元数据完整；未勾权属时拒绝且不写文件 |
| D3 录制 | 真机点「录制」→ 说话 → 停止 → 试听 | 有界录制 ≤60s，生成 16kHz PCM16 单声道 WAV，试听可播放；设备缺失/占用如实报 `VOICE_RECORD_UNAVAILABLE`；半成品不落盘 |
| D4 注册 | 点「注册」 | 合并 `voice_presets` 并重启服务，轮询 `/health`+`/v1/audio/voices` 确认预设出现后标「已生效」；失败如实标「待重启」不谎报 |
| D5 联动 | 注册生效后 | 音色下拉自动刷新并选中新音色 |
| D6 删除 | 删除被 TTS 配置引用的音色 | 返回 `VOICE_IN_USE`，操作员确认后才删；同步移除服务端预设并轮询确认消失 |

---

## E. 弹幕 v0.4 通用事件流（`v561-danmaku-adapter`）

对应 task 6：真实结算礼物、端口顺延后重连、UI 统计展示。

| 步骤 | 操作 | 通过判据 |
| --- | --- | --- |
| E1 结算礼物 | 房间发真实结算礼物（`settled=true`） | 映射为社交礼物行（event_id=danmaku id、昵称、uid、礼物名、数量、diamond 价值、分组）并可自动感谢；`settled=false` 连击只展示不感谢 |
| E2 其他事件 | 真实进房/关注/点赞 | EnterRoom/Follow 进社交行（同用户一次），Like 聚合单行计数求和；Chat 仅抖音进回复管线；Subscribe/SuperChat/EndLive 展示；LiveStatus 只更新房间状态 |
| E3 幂等/代次 | 重复 id、切换场次代次 | 512条/120s 去重；generation 前进时撤下旧代次待致谢行、拒绝迟到旧代次结算礼物 |
| E4 端口顺延 | 修改 `logs/.event_port` 到新端口后观察重连 | 每次重连重读端口文件，失败回退配置端口起 11 端口顺延扫描；首行须合法信封（拒绝冒名端口）；坏行只丢该行并计数；断开 3s 退避重连 |
| E5 UI 统计 | 查看弹幕卡 | 显示事件流统计行与开播状态；礼物自动感谢开关不再因直连置灰（标注「仅结算」）；日志 `danmaku-bridge.log` 只记连接/断开与计数，不含昵称/uid/内容 |

边界：事件流 best-effort，无回放/ACK，断线可漏结算礼物，不承诺零漏。非抖音礼物/关注/进房只展示不致谢。旧格式（v0.3.x `event.Chat`）不再解析。

---

## F. 点赞/关注/进房空闲致谢（`v561-social-ack`）

对应 task：真实流字段摄取、空闲插入一句、设备完播回执、关闭开关停发。

| 步骤 | 操作 | 通过判据 |
| --- | --- | --- |
| F1 字段摄取 | 真实房间发关注/点赞/进房 | 昵称/uid/count 正确入社交行；同昵称未回应同类行去重；点赞合并计数累加（上限 999999）；礼物不从直连摄取 |
| F2 优先级与插入 | 同时产生礼物/关注/进房/点赞 | 优先级 礼物 > 关注 > 进房 > 点赞；每次 tick 至多一句，设备空闲才开口；发言后 5s 冷却 |
| F3 批次 | 多名关注、多次点赞 | 关注最早未回应起合并，窗口内最多 4 人一句；点赞达 `like_min`（默认 20）或最老行超 `like_secs`（默认 20s，上限 25s）即返回 |
| F4 开关 | 开启/关闭「空闲时自动感谢关注」「点赞攒够或超时后致谢」「自动问候进房」 | 开启时按策略播报并有设备完播回执；关闭即停发；礼物自动感谢在直连下仍要求非 HTTP 结算并如实拒绝 |
| F5 话术 | 预览/编辑关注点赞话术 | 占位符白名单、≤96 字、渲染 ≤256 字；非法输入被拒 |

边界：仅抖音直连事件；直连无 event_id，去重限「同昵称未回应行」，昵称缺失回退「朋友」。

---

## G. 回复规则守门（`v561-reply-rules`）

对应 task 5 的真机部分：屏蔽词跳过、超长/命中回复不播报、拒答话术播报、抽屉保存生效。此 change 的 5 个 task 已全勾，但归档绑定本点验，registry 无对应 ACC——**点验通过后才可归档**。

| 步骤 | 操作 | 通过判据 |
| --- | --- | --- |
| G1 输入预过滤 | 发一条命中屏蔽词的评论 | 直接 `skipped`，不调用文本模型 |
| G2 输出守门 | 令模型回复超字数上限（16–96，默认 96）或命中屏蔽词 | 不播报，评论标记需人工 |
| G3 拒答话术 | 开启拒答话术，令模型决策 human | 以固定话术（默认「这个话题不方便回应，我们聊点别的。」）经语音链播报；关闭则维持需人工静默 |
| G4 抽屉保存 | 弹幕卡右上「回复规则」→ 抽屉编辑 rules(≤480)/blocked_words(≤64×32)/max_reply_chars/refusal(≤96)/speak_refusal → 保存 | 合规基线只读展示在前、运营规则从属；保存即生效；非法输入被 normalize 拒绝并说明 |

边界：守门为启发式（关键词+长度+分流），不构成内容合规证明；平台虚拟人标识/许可仍属既有验收项。

---

## H. 直播页重组全流程走查（`v561-workbench-live-dashboard` 同日修复）

对应报告「未做/待验」：人工跑一遍 写稿 → 彩排 → 开播 → 弹幕回复 → 停止，确认呈现与交互（结构性重组 + 两轮人工走查反馈后的修复）。

| 步骤 | 操作 | 通过判据 |
| --- | --- | --- |
| H1 Tab 结构 | 打开工作台 | 一级仅「直播/设置」；备播并入直播、复盘回执在直播页内嵌；无内容从设置页下方漏出 |
| H2 本场状态 | 查看常驻栏 | 语音/画面/OBS 三徽标；依赖有问题时展开清单并给「前往设置检查」；全通过时只占一行 |
| H3 弹幕区 | 事件增多时 | 宽屏弹幕卡不撑高页面、表格区内部滚动；列宽固定、内容列换行其余省略 |
| H4 审批交互 | 智能审核开启时看弹幕操作列 | 「预览 FAQ」隐藏；礼物/进房预览保留；有自动管线/未开审核的情境提示 |
| H5 纯语音 | voiceOnly 模式 | 不显示肖像与高级音画折叠区，弹幕与讲稿保留 |
| H6 全流程 | 写稿→彩排→开播→弹幕回复→停止 | 各步交互与呈现正确，无报错 |

---

## 归档与证据回填顺序（点验完成后，由维护者执行）

1. 操作员按 A–H 执行并把证据（日志/截图/回执/耗时）回填到本清单对应项。
2. 维护者核对证据齐全 → 逐 change 勾选对应 task（只勾真机点验项，不预先升级 ACC）。
3. `openspec validate --all --strict` + workbench 门控复跑。
4. 需要归档的 change（A 完成后的 `v561-tts-audiocpp-backend`、G 完成后的 `v561-reply-rules` 等）按 `archive -y` 流程；**不做「无证据先归档」**。
5. ACC 状态只按实证升级；当前基线 34 ACC = 2 passed / 1 blocked / 31 pending，本清单不改动。

## 本机验证状态（清单为纯文档新增）

| 检查 | 结果 |
| --- | --- |
| `git diff --check` | 干净 |
| `node scripts/check-v561-registry.mjs` | 34 ACC（2 passed / 1 blocked / 31 pending），未改动 |
| `cargo xtask check --profile workbench` → dependency boundaries | 18 workspace packages 通过 |
| 同上 → v561 registry | 通过（计数同上） |
| 同上 → `nai-foundation-sqlite v561` symlink 测试 | 本机红：`os error 1314` 客户端无 symlink 特权（已知本机限制，CI 走 `#[cfg(unix)]` 通过），与纯文档清单无关，不放宽断言 |
| 门控首次 `LNK1104`（`nai_xtask` 测试 exe） | 瞬时链接错误（无 `error deleting lock file`），仅重试一次即消失，未删 incremental / 未清 target |

清单不修改任何 change 状态、task 勾选或 ACC；门槛计数经权威脚本复核仍为 34（2/1/31）。

## 当前状态

全部 8 项均为 **Blocked（待操作员真机点验）**，非实现缺陷。A 项 run06 已确认「基础设施就绪、无操作员测试评论」为唯一缺口。本清单交付后，本机侧无可自主推进项。
