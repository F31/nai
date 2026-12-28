# 2026-12-27 V6.1 P8 发布核对口径与操作员执行清单（9.3 预核对）

本轮补建夜航总规格缺失的 P8 实施包 `qualify-autonomous-live`（记录 2026-12-26 已交付的视口脚本与 UI01 外壳修复、登记剩余操作员任务），并整理 9.3 面向 `tests/v561/registry.yaml` 的发布核对口径。**本轮不改生产代码、不改 34 项 ACC 状态、不勾选任何操作员任务**；核对表只陈述现状与缺口，不代表验收通过。

## 1. 本轮结果

- 新增 `openspec/changes/qualify-autonomous-live/`（proposal/design/tasks/specs）：将 P8 的 9.1–9.3 纳入独立实施包，任务 1.1、2.1、2.2 已按前轮实测勾选，1.2、2.3、3.1–3.3 保持未勾。
- 9.1 WebView2 宿主复测仍失败，判据与两种配置探测见 §2；9.1 保持未勾。
- 34 项 ACC 仍 **2 passed / 1 blocked / 31 pending**（`tests/v561/registry.yaml` 未改），无任何一项满足放行条件，发布组合 T/E/U 未通过。

## 2. 本轮实测读数

| 检查 | 结果 |
| --- | --- |
| `./node_modules/.bin/openspec validate qualify-autonomous-live --strict --no-interactive` | `Change 'qualify-autonomous-live' is valid` |
| `./node_modules/.bin/openspec validate --all --strict --no-interactive` | **205 passed / 0 failed**（204 → 205，仅新增本包） |
| `node scripts/check-v561-registry.mjs` | `v561 registry OK: 34 ACC, stages=M0/M1/M2/M3, blocked=1, passed=2, pending=31`（未变） |
| `node scripts/check-v561-viewports.mjs --host webview2 --out target-windows/tmp/v561-p4-2-4-webview2 --json` | `[webview2] FAILED: CDP timeout: Page.enable` |
| WebView2 探测 A：隔离 `LOCALAPPDATA` + `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9377` + 隔离 `--data-root` | 数据根已初始化（`config.json`/`nai.db`/`logs`/`recordings` 出现，应用启动越过初始化）；`/json/list` 在 3 秒内返回单个 `page` 目标但 `url=""`/`title=""`；`Runtime.evaluate` 12 秒超时、`Page.enable` 12 秒超时；30 秒后目标仍为空 `url` |
| WebView2 探测 B：默认 `LOCALAPPDATA` + 端口 9378 + 隔离 `--data-root` | 同签名：`page` 目标 `url=""`/`title=""`，`Runtime.evaluate` 10 秒超时，进程存活未退出 |

结论：失败点不在数据根初始化或本地配置（探测 A/B 均越过启动初始化），而在本会话的 WebView2 页面导航/渲染无响应（`page` 目标始终未导航、CDP 命令无回包），与 P8 首轮判断一致；属宿主环境限制，未改生产代码掩盖，未以浏览器结果替代宿主测量。9.1 的 WebView2 部分需在可交互 Windows 桌面重跑。

## 3. 34 项 ACC 发布核对表（只读 `tests/v561/registry.yaml` 现测）

### 3.1 分组汇总

| 组 | 总数 | passed | blocked | pending |
| --- | --- | --- | --- | --- |
| SETUP | 4 | 2 | 1 | 1 |
| TTS | 4 | 0 | 0 | 4 |
| HEAD | 5 | 0 | 0 | 5 |
| PIPE | 4 | 0 | 0 | 4 |
| LIVE | 5 | 0 | 0 | 5 |
| OUT | 3 | 0 | 0 | 3 |
| REL | 3 | 0 | 0 | 3 |
| RES | 3 | 0 | 0 | 3 |
| UX | 3 | 0 | 0 | 3 |
| **合计** | **34** | **2** | **1** | **31** |

### 3.2 逐项现状与操作员下一步

| ACC | 状态 | 环境 | 现测缺口 / 操作员动作 | 已有实现检查（不改变 ACC） |
| --- | --- | --- | --- | --- |
| ACC-V561-SETUP-01 | blocked | windows-target | 可用提交内存仅约 6.24 GiB，低于 FlashHead 加载组合约 16 GiB 前提；释放内存后按首次使用引导复验 5 分钟内进入待机 | 安装与首次窗口已验（registry blocked_reason） |
| ACC-V561-SETUP-02 | passed | windows-target | 无 | 2026-12-03 同一 Windows MSI 逐项验证 |
| ACC-V561-SETUP-03 | passed | windows-target | 无 | 2026-12-03 默认数据根与逃逸拒绝实测 |
| ACC-V561-SETUP-04 | pending | windows-target | 执行卸载并选择保留数据根，重装后启动验证数据根可再用且不导入旧数据库 | 无真机证据 |
| ACC-V561-TTS-01 | pending | real-local-tts | 用已部署 Fun-CosyVoice3-0.5B 合成中文短句并试听，记录采样率/声道/模型版本 | 本机 TTS 服务可用性有运行记录，未形成本项证据 |
| ACC-V561-TTS-02 | pending | real-local-tts | 合成含长句、数字、型号、英文缩写文本，记录实际文本/音频/耗时 | 无本项证据 |
| ACC-V561-TTS-03 | pending | real-local-tts | 播放中停止/静音并注入一次超时，核对旧音频不续播、超时如实报告 | 取消与旧音频阻断有单测（实现检查） |
| ACC-V561-TTS-04 | pending | real-local-tts | 重复同一句并连续多句，核对同键缓存命中、参数不同不复用、预取不串句、队列有界 | 缓存/预取有单测（实现检查） |
| ACC-V561-HEAD-01 | pending | windows-target | 合法肖像+CosyVoice 音频运行 FlashHead Lite 10 分钟，记录 VRAM/RAM/温度/功耗/FPS/首帧/首音 | 受 SETUP-01 内存缺口影响，未测 |
| ACC-V561-HEAD-02 | pending | windows-target | 连续中文 30 分钟（数字/型号/停顿），人工盲评口型与身份保持 | 无本项证据 |
| ACC-V561-HEAD-03 | pending | windows-target | 交替长句/静音/待机，核对停顿不张嘴、待机稳定、停止后无旧嘴型 | 无本项证据 |
| ACC-V561-HEAD-04 | pending | windows-target | 侧脸/手遮嘴/超出认证角度素材，核对拒绝或切静默并记录原因 | 静态资源检查已有，非本项证据 |
| ACC-V561-HEAD-05 | pending | windows-target | 目标机运行 FlashHead Pro 10 分钟；未达 ≥15–20 FPS 与温控则标不可用/实验 | 未测 |
| ACC-V561-PIPE-01 | pending | windows-target | 播放 30 分钟含停顿与长句语音，记录 AV 偏差样本，判据 ≤120ms | 音画绑定有虚拟时钟单测（实现检查） |
| ACC-V561-PIPE-02 | pending | windows-target | 1280×720@25fps 连续输出 30 分钟，实际 FPS ≥20、掉帧 <5% 并记录原因 | 无本项证据 |
| ACC-V561-PIPE-03 | pending | simulated | 注入 >200ms 帧延迟、worker 停顿与停止，核对丢弃旧帧并显示安全帧 | 导演/安全帧单测（实现检查） |
| ACC-V561-PIPE-04 | pending | simulated | 停止/切段/接管后投递旧 epoch 帧与音频，核对拒绝且不计完成 | `v561_live_director`/`v561_avatar_stage` 旧 epoch 单测（实现检查） |
| ACC-V561-LIVE-01 | pending | real-local-tts | 输入主题/资料连续讲解 30 分钟，核对段衔接、暂停/继续/跳过、停止与资料不足说明 | 讲稿循环有宿主单测（实现检查） |
| ACC-V561-LIVE-02 | pending | real-local-tts | 讲解中提出 5 个问题，核对回答后归位检查点、不重复已播段落、停止/接管可取消 | 单一许可虚拟时钟单测（实现检查） |
| ACC-V561-LIVE-03 | pending | simulated | 向 `/api/events` 发送合法/红线/超量弹幕，核对入队/丢弃/限流计数且停止不被阻塞 | 导演队列有界单测（实现检查） |
| ACC-V561-LIVE-04 | pending | windows-target | 触发挥手/点头/微笑等已授权片段，核对 ≤300ms 插播、播完回实时流、未知动作拒绝 | 无本项证据 |
| ACC-V561-LIVE-05 | pending | windows-target | 直播中执行停止/静音/接管/恢复，记录停止 ≤200ms 与各动作语义 | 安全命令单测（实现检查）；真实测量未做 |
| ACC-V561-OUT-01 | pending | windows-target | 打开/隐藏本机预览，核对 1280×720@25fps 且隐藏不影响 OBS/停止 | 无本项证据 |
| ACC-V561-OUT-02 | pending | real-obs | OBS 捕获预览窗口与音频录 30 分钟，核对录像含画面与音频、音频路由真实 | 未接入真实 OBS 证据 |
| ACC-V561-OUT-03 | pending | real-obs | 结束本场回放录像并打开报告，核对时长/大小可校验与报告字段 | 复盘证据有纯逻辑单测（实现检查） |
| ACC-V561-REL-01 | pending | simulated | 直播中停止 CosyVoice 或注入超时，核对当前句失败提示、可进文字模式、不播替代音频 | 失败终止有单测（实现检查） |
| ACC-V561-REL-02 | pending | simulated | 杀死/挂起 avatar worker，核对切安全帧、最多重启 2 次/场、失败降级/停止 | 资源阻断单测（实现检查） |
| ACC-V561-REL-03 | pending | windows-target | 直播中断开输出设备，核对立即静音提示、不自动切默认设备、不伪造成功 | 无本项证据 |
| ACC-V561-RES-01 | pending | windows-target | FlashHead Lite + CosyVoice + OBS 运行 30 分钟，无 OOM、温度 <87°C、记录曲线 | 未测 |
| ACC-V561-RES-02 | pending | windows-target | 连续运行 2 小时，无持续掉帧/泄漏/降频，温度曲线可接受 | 未测 |
| ACC-V561-RES-03 | pending | windows-target | 连续运行 4–8 小时，记录失败/降级/温度，未通过不发布 | 未测 |
| ACC-V561-UX-01 | pending | real-user | 新用户完成选形象、试听、预览，3 步内完成并记录步骤/耗时/错误/求助 | 无真实用户证据 |
| ACC-V561-UX-02 | pending | windows-target | 制造依赖缺失/降级/未知状态，核对五态文案不用绿色「已连接」覆盖未知 | 视口与阻断展示有检查，非本项证据 |
| ACC-V561-UX-03 | pending | windows-target | 未确认许可时尝试开始须拒绝；UI 卡顿时全局停止热键可用、关键操作可键盘完成 | 浏览器测过 851/850、安全键与 `Alt+M` 未知回执，仅布局/交互检查 |

## 4. 剩余操作员任务清单（夜航总规格与实施包未勾项）

- 总规格 3.2（无弹幕真实本机语音连续 30 分钟，逐句比对选材序列、许可、设备回执和游标，无重复、无双播）已于 2026-12-27 在本机真机执行并留下证据：`node scripts/check-v561-p2-soak.mjs --seconds 1800 --out target-windows/tmp/v61-p2-soak-1800`，`[soak] ok`（`elapsed_ms=1800005`、`samples=1735`、`history_delta=196`、`device_completed_samples=115`、`cursor_mismatch_samples=0`、`problems=[]`；30 分钟内 3 轮 4 内容选材顺序一致、第 3 轮为未满轮前缀、逐句断点/设备回执/许可采样全通过，详见 [P2 3.2 真机连续场](2026-12-27-v61-p2-soak.md)）。按整包验收口径总规格任务仍保持未勾，待其余总规格项齐备后统一验收。
- 总规格 6.1（跨场续讲、同名异人、无 UID、跨房、纠错、遗忘、预取失效）与 6.2（D03 四类崩溃点真实重启/强杀与去重事务）已于 2026-12-27 在本机真机验证：`node scripts/check-v561-p5-memory-real.mjs --out target-windows/tmp/v61-p5-memory-real` 在真实桌面宿主（隔离数据根、WebView2/Tauri invoke）**110 项检查全过**，6 次真实 `taskkill`/重启覆盖四类崩溃点（待合成/合成未播清退、首采样后 `Partial`、末采样后 `Unknown`、显式处置与重复回执去重、`restart_epoch=5`），记忆跨重启保持且同名异人/跨房/无 UID/范围过滤/纠错/遗忘/过期/预取旧代次失效/仅 `Complete` 推进游标全通过，详见 [P5 真机记忆与归档记录](2026-12-27-v61-p5-memory-real.md)；总规格任务按整包验收保持未勾。
- 总规格 7.1（设备时钟停止、模型卡死、数据库锁、无人响应、硬截止、恢复重检并记录静音延迟）与 7.2（复盘实际调用/失败/费用/脱敏/证据范围；回滚演习确认新增事实不丢失）已于 2026-12-27 在本机真机验证：`node scripts/check-v561-p6-safety-evidence-real.mjs --out target-windows/tmp/v61-p6-safety-real` 在真实桌面宿主（隔离数据根、WebView2/Tauri invoke，3 次真实 `taskkill`/重启）**346 项检查全过**——五项预检逐项拒绝、五类故障真实墙钟静音 242–265 ms、硬截止终态 439 ms、租约静音 301/297 ms、强杀重启后过期武装租约静音 4714/2547 ms、重启后故障 249 ms、恢复重检不自动出声且显式武装递增 epoch、人工例外 `end` 331 ms/`skip` 与预算 `fallback`/`end`、调用完成/失败/未知费用分别记账；S02 场次 `ev-p6-1`（策略版本 7）13 事件/4 请求、`req-1` 115200 样本、4 笔调用「已知 ¥1.450000 + 2 笔未知」、五层仅 `simulated,local` 确认、加盐脱敏导出不含原始身份、终止后拒绝写入、两次重启保持；回滚演习撤销最近条目保留已播事实且跨重启回滚成功（详见 [P6 真机无人值守与复盘证据](2026-12-27-v61-p6-unattended-real.md)）；总规格任务按整包验收保持未勾。
- 总规格待操作员：4.1（真实桥与筛选：端口顺延、断线重连、切房、欢迎冷却、礼物结算去重、冷场上限）、4.2（人设/技能权限/策略试算/无 FAQ 聊天/业务缺依据/注入/撤权/迟到回复/人工例外超时）、4.3（获准本机 30 分钟混合场：随机讲述、真实问题、句末插播、设备完播、归位、停止、复盘）、5.1（大纲→逐段审查→点题改票→平票→撤销→旧分支零出声）、5.2（额度耗尽与生成失败→备用授权/正常收尾/知识隔离）、8.2（真实插播、归位、静音、画面丢失、旧 epoch 拒绝，保留帧序列与采样时钟）、9.2（10 分钟基线→30 分钟混合→2 小时干预→4–8 小时长稳）、9.3（本核对表落地为操作员勾选与放行记录）。（9.1 的 WebView2 与浏览器视口/缩放测量已于 2026-12-27 完成，见 [9.1 WebView2 记录](2026-12-27-v61-p8-9-1-webview2.md)；总规格任务按整包验收保持未勾。）
- 各实施包：`introduce-live-director` 2.2/2.3、`orchestrate-live-interaction` 2.2、`add-storytelling-skill` 2.3/2.4、`bind-director-to-avatar` 2.3、`qualify-autonomous-live` 1.2/2.3/3.1–3.3。（`add-narrative-library` 3.1 已于 2026-12-27 勾选并归档为 `openspec/changes/archive/2026-12-27-add-narrative-library/`，见 [P2 归档记录](2026-12-27-v61-p2-archive.md)；`persist-story-and-viewer-memory` 2.3 已于 2026-12-27 勾选并归档为 `openspec/changes/archive/2026-12-27-persist-story-and-viewer-memory/`，见 [P5 真机记忆与归档记录](2026-12-27-v61-p5-memory-real.md)；`add-unattended-safety` 2.3 已于 2026-12-27 勾选并归档为 `openspec/changes/archive/2026-12-28-add-unattended-safety/`（UTC 2026-12-27T16:40Z，本地 2026-12-28），主规格 `openspec/specs/unattended-safety/spec.md` 与 `openspec/specs/session-evidence-review/spec.md`，见 [P6 真机无人值守与复盘证据](2026-12-27-v61-p6-unattended-real.md)；`add-storytelling-skill` 2.3/2.4 已于 2026-12-28 在本机真机完成可闭环部分并定位阻塞：`scripts/check-v561-p4-story-real.mjs` 103 项检查通过（真实大纲 7/7/8 条、投票/改票/采纳/平票/活跃/无票/撤销/备用/回滚/3 次启动重启保持/记忆与 FAQ 零写入），但真实段落生成被已激活推理模型 `agnes-2.5-flash` 的 1024 输出上限截断（`RESPONSE_TRUNCATED`→`STORY_QUOTA_EXHAUSTED`，同场三次大纲调用均成功），2.3/2.4 保持未勾、实施包保持活动，待授权放宽输出上限或改配非推理模型后重跑；总规格 5.1/5.2 仍按整包口径未勾，见 [P4 故事技能真机举证](2026-12-28-v61-p4-story-real.md)。）

## 5. 放行判据与收口

- 阻断放行：任一项出现越权、双播、错分支、重复结算、部分冒充完播、泄露、停后复活，即阻断放行；实施包保持活动未归档。
- 操作员每完成一项：把证据（截图/录像/日志/报告）落 `docs/reports/`，按 `tests/v561/registry.yaml` 的 `environment`/`evidence` 要求更新对应 ACC；执行 `node scripts/check-v561-registry.mjs` 与 `openspec validate --all --strict --no-interactive` 后，再勾选对应任务并更新计划顶部。
- 本机自动化回归（桌面串行 165 passed / 0 failed / 6 ignored 等）只作实现检查，不替代真实环境证据，不升级 ACC。

## 6. 提交与 CI

- 本轮提交 `2b893e2`（`docs(openspec): add qualify-autonomous-live change and release runbook`，6 文件 +198）已推送 `eb405dd..2b893e2`，跟踪引用已更新。
- 推送后 12 秒查询 `actions/runs?head_sha=2b893e2…` 返回 `API rate limit exceeded for 104.28.167.64`（匿名配额打满、无 run 信息）；按约定配额打满不轮询，**本轮未确认 CI 触发，也未宣称 CI 结果**；待配额恢复后补观测并回填。

## 7. 更新（2026-12-27）：WebView2 阻塞已定位，9.1 测量通过

- 上一轮 §2 判定的「非交互桌面 WebView2 导航/渲染无响应」根因是当前会话中 WebView2 渲染进程在默认沙箱下无法启动：在 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` 追加 `--no-sandbox` 后页面正常导航到 `http://tauri.localhost/v561-voice.html` 且 CDP 可驱动（`--disable-gpu` 单独无效）。
- 真实 WebView2 宿主（`Edg/159.0.4402.78`）9 视口 × 直播/设置 18 场景首轮 17/18，851×900 直播页「开始本机语音问答」按钮溢出被右侧卡片遮挡；已在 `ui/v561-voice.css` 补 `.live-grid .actions { flex-wrap: wrap; }` 并重建，复测浏览器 18/18 + WebView2 18/18 全过（`target-windows/tmp/v561-p8-webview2-fix/`，36 张 PNG + `results.json`）。
- `qualify-autonomous-live` 1.2、2.3 已勾选；本会话运行命令为 `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-viewports.mjs --host both --out <目录>`。详见 [9.1 WebView2 记录](2026-12-27-v61-p8-9-1-webview2.md)。

## 8. 更新（2026-12-27）：夜航 UI 按新原型重构后的口径

- 旧 `ui/v561-voice.tsx` 两页工作台已退役为 `NightApp` 引导入口，界面改为原型深色主题 + 86px 六入口图标栏 + 16 页（见 [夜航 UI 重构记录](2026-12-27-v61-night-ui-refactor.md)）。§7 的 9 视口测量在退役前的两页布局上取得；重构后以同一命令复测 **36/36**（browser 18 + WebView2 18，溢出/越界/遮挡/异常 0，产物 `target-windows/tmp/v61-night-ui-both/`），测量结论继续有效。
- 操作员运行 `NAI_V561_WEBVIEW2_EXTRA_ARGS=--no-sandbox node scripts/check-v561-viewports.mjs --host both --out <目录>` 不变；脚本内 `live` 页对应「场控 → 直播工作台」、`settings` 页对应「设置 → 直播平台」，布局选择器为 `.nightgrid`（原 `.live-grid`/`.live-navigation` 已删除）。
- 新壳中已交付面板的整体迁入，未改变任何命令契约与安全许可；`build.rs`/`permissions/v561-voice.toml` 仅补开放已注册的 11 条命令（`allow-v561-voice-control` 31 条）。§4 剩余操作员任务清单与 34 ACC 状态不变。
- 重构提交 `f43ee36` 的 CI run `52007426996` 双平台 `completed/success`（Ubuntu 20:55:50Z→21:06:57Z、Windows 20:55:50Z→21:23:33Z，各 22 步 `BAD []`，step 12「Workbench engineering scope」双平台 success），9.1 重构后复测 36/36 与 CI 同参门控均有真实读数。
- 「未保存离开」已由外壳统一守卫补齐（详见 [统一未保存离开守卫](2026-12-27-v61-unsaved-leave-guard.md)）：`draft.ts`/`guard.tsx` + 外壳「未保存的修改」弹层（保存并离开 / 放弃并离开 / 取消，取消保留草稿与焦点，保存失败不离开），TTS、LLM、直播平台接入与弹幕桥、评论互动、互动致谢、已确认 FAQ 共 7 个面板接线，策略/模型页签切换同样拦截；`check-v561-pages.mjs --host webview2` 的 `guard.ok` 为真实 WebView2 场景读数。操作员命令与 34 ACC 不变。
- 「逐请求台账入口」已补入「复盘 → 运行记录」（详见 [逐请求台账入口](2026-12-27-v61-request-ledger-entry.md)）：`RequestLedger` 只读调用既有 `v561_session_evidence` 的 `status`/`trace`，展示当前场次、请求列表与追踪结果（阶段链、终态、设备采样、调用与费用）；未新增命令或权限。`check-v561-pages.mjs --host both` 现包含 `ledger` 场景（WebView2 真实台账追踪 `ledger.ok:true`，双宿主 32/32 页通过）与运行记录页空态/离线说明断言；操作员命令与 34 ACC 不变。
- 「技能管理字段」已补齐（详见 [技能管理字段聚合](2026-12-27-v61-skills-field-aggregation.md)）：`skills.tsx` + `skills-model.ts` 只读聚合 7 条既有状态命令，7 张技能卡逐项列出输入/权限/成本/依赖/停用原因与配置深链；未新增命令或权限、不提供假开关。`check-v561-pages.mjs --host both` 新增技能页断言与 WebView2 场景（`skills.ok:true`，场次前 7 卡可用 1/受限 6 → 开始 `night-ledger-1` 后刷新可用 2/受限 5；双宿主 `pages 32/32 clean`）；`tests/v561` 24/24、双宿主视口 36/36。走查登记的非真机缺口仅剩真实设备电平与策略试算/差异预览；操作员命令与 34 ACC 不变。
- 「策略试验台与差异预览」已补入「智能体 → 自主直播策略」右列（详见 [策略试验台与差异预览](2026-12-27-v61-policy-trial.md)）：`PolicyTrial` 只读调用既有 `v561_live_inbox status`/`v561_semantic_settings read`/`v561_confirmed_faq_catalog read` 展示 13 行已应用规则，并对单条模拟评论调用 `v561_faq_preview` 给出只读预判（不提交任务、不写回复队列）；互动规则「评论互动」「互动致谢」两表单在保存按钮前显示字段级「待应用修改」差异块（回到基线自动隐藏）。未新增命令或权限；后端仍无独立修订/试算/生效点契约，运行中修订对比未实现。`check-v561-pages.mjs --host both` 新增策略页断言与真实的 WebView2 `policy trial: ok` 场景（知识库发布 FAQ → 命中/未命中预判 → 预判前后 `v561_live_inbox` 无任务 → 差异块出现/消失；`pages 32/32 clean`）；`tests/v561` 31/31、双宿主视口 36/36。走查登记的非真机缺口仅剩真实设备电平契约；操作员命令与 34 ACC 不变。
- 「设备电平不可用与设备采样回报」已补入「场控 → 直播工作台」（详见 [设备电平与设备采样回报](2026-12-27-v61-device-level.md)）：后端无数字人输出电平（峰值/RMS）聚合契约（`MicStatus.peak_q16` 只属人声接管），故删除动画 `Meter`、装饰 `BARS` 波形与按段号伪造进度（双宿主直播页 `.meter, .waves` 计数 0），舞台与底部状态行固定显示「设备电平不可用」；波形位置改为 `.sampleTrack` 设备采样进度，仅由 `v561_live_status` 的 `samples`/`played_samples` 驱动，未回报显示「设备采样未回报」。未新增命令或权限、未改 Rust/契约/OpenSpec。`tests/v561` 新增 `device-level-ui.test.cjs` 4 项 → 35/35；双宿主走查 **32/32**（含直播页 `level` 断言；`guard`/`ledger`/`skills`/`policy trial` 回归）、双宿主视口 **36/36**（每视口新增「live level unavailable without fake meters」）。非真机界面缺口清零；真实输出电平聚合契约仍未建立，操作员命令与 34 ACC 不变。
- 「输出电平聚合契约」已建立（详见 [输出电平聚合契约](2026-12-27-v61-output-level-contract.md)）：`schemas/v561/stream_audio.proto` 的 `Receipt` 增加 `optional uint32 output_peak_q16 = 14`/`output_rms_q16 = 15`（MAC 覆盖），`schemas/v561/live_session.proto` 的 `Event` 增加 `output_peak_q16 = 15`/`output_rms_q16 = 16`；输出设备 WASAPI 回调对实际写入设备的 PCM 样本累计峰值/RMS（q16 满刻度，欠载静音不计），经回执、引擎校验（成对/≤65535/RMS≤峰值）与跨句加权汇总进入 `v561_live_status` 的 `Event`；界面 `deviceLevel` 仅在合法值对时显示「设备电平 峰值 X dBFS · RMS Y dBFS」与静态 `.levelMeter`（无动画），缺失或非法仍显示「设备电平不可用」。未新增命令/权限/OpenSpec 需求、未改 34 ACC；「真实设备电平聚合契约」遗留项从 §4/走查 §7 移除，真实声卡播放下的非零读数与逐帧实时表计仍待真机/后续。`tests/v561` 37/37、`cargo xtask schema --check` 35 capabilities/327 messages 无漂移、双宿主走查 32/32、双宿主视口 36/36、桌面串行 165/0/6。
- 「播放中实时电平进度」已补入引擎回执循环与直播事件流（详见 [播放中实时电平进度](2026-12-27-v61-realtime-level-progress.md)）：`ProgressPump` 在每次认证回执交换后取设备会话累计 `samples`/`played_samples` 与 `output_peak_q16`/`output_rms_q16` 快照，去重并节流 100ms，句末 `flush` 与完成报告一致；经 `Session::start_with_progress` 与 `PreparedSession::progress_callback` 进入 `v561_stream_script`/`v561_prepared_plan` 的会话，由 `v561_live_control` 的 `progress_sink` 在 `PlayPrepared`/`PlayPreparedObs`、`Start`、`ReplyText`/`Ask` 三个播放点发成 `Starting`+`busy` 事件并沿用当前播放 code（回答续播用 `PLAYING_PREPARED` 加回答样本偏移），既有插问/FAQ/自动回复判定不变。未新增命令/权限/契约字段/OpenSpec 需求、未改界面与 34 ACC；`tests/v561` 38/38、引擎 `--lib` 147/0/10、真实默认输出设备诊断 1.0s 播放 11 次进度且末条与完成报告一致（峰值 32000 / RMS 22627→17888）、桌面串行 165/0/6、schema 35/327、secrets 4054 文件 0 诊断、OpenSpec 205/0。TTS/数字人全链路实机界面截图与操作员真机项仍待后续。
- 「运行中修订、生效点与旧修订拒绝」已补齐（详见 [运行中修订、生效点与旧修订拒绝](2026-12-27-v61-policy-revision-effect.md)）：设置键 `workbench.chat.policy_revisions` 保存互动/致谢两条独立修订，`v561_live_inbox` 的 `configure_conversation`/`configure_gifts` 必须携带草稿所基于的 `expectedRevision`（缺失 `POLICY_REVISION_REQUIRED`、过期 `POLICY_REVISION_STALE`，先于写入拒绝；无变化重复保存幂等不增修订），状态视图新增 `conversation_revision`/`gift_revision`；保存即显式应用，替换在 `v561_live_inbox` 互斥锁下的已应用快照发生，生效点为下一次回复/致谢判定起、不中断在途播放，撤权/静音/接管/停止仍立即生效。界面差异块与提示行显示「修订 A → A+1」与生效点，冲突时保留草稿只重载最新已应用基线与修订号；实时互动「回复规则」抽屉同样携带修订。未新增命令/权限/protobuf 字段/OpenSpec 需求，未改 34 ACC。`tests/v561` 42/42（新增 `policy-revision-ui.test.cjs` 4 项）、桌面串行 166/0/6、schema 35/327 无漂移、双宿主走查 `32/32 clean`（`policy trial: ok` 且 `revisionOk:true`）、双宿主视口 36/36。未在有在途语音/待播候选的真实直播场次中观察保存修订后的转换（操作员真机场次）。
- 「草稿试算后显式应用为修订」已补齐（详见 [草稿试算后显式应用为修订](2026-12-27-v61-policy-draft-apply.md)）：策略试验台新增「试算草稿」区，草稿只覆盖互动模式，其余字段沿用当前已应用值；「试算草稿规则」只读调用 `v561_faq_preview`，不保存、不改场次；仅点「应用草稿为修订 N」才调用 `v561_live_inbox {action:'configure_conversation'}` 并携带快照的 `expectedRevision`，成功刷新已应用规则与互动修订并反馈生效点，`POLICY_REVISION_STALE` 时重读快照并保留所选草稿模式。未新增命令/权限/protobuf 字段/OpenSpec 需求，未改 34 ACC。`tests/v561` 43/43、双宿主走查 `32/32 clean`（WebView2 `policy trial: ok` 且 `draftOk:true`，互动修订 0→1→2 还原、致谢修订不变）、双宿主视口 36/36、schema 35/327 无漂移。
- 「语音会话互动模式运行中生效」已补齐（详见 [互动模式运行中生效](2026-12-27-v61-policy-mode-live-apply.md)）：上一轮修订契约宣称「生效点：下一次回复判定起」，但 `prefs.mode` 只在会话启动时读取；现 `apply_conversation_preferences` 在 `voice_mode` 会话且模式变化时同步 `conversation`/`mixed` 路由标志，下一次回复判定按新修订路由；在途播报、待播/排队候选、运行态开关与导演许可/epoch 不变；旧修订仍先于写入返回 `POLICY_REVISION_STALE` 且不改路由或持久化；音画自动回复沿用 `EnableAvatar` 绑定的混合路由；界面「评论互动」提示行已注明该边界。未新增命令/权限/protobuf 字段/OpenSpec 需求、未改 34 ACC。桌面串行 167/0/6（新增 `policy_revision_mode_applies_to_next_decision_without_interrupting_in_flight`）、`tests/v561` 43/43、双宿主走查 `32/32 clean`（`policy trial: ok`）、双宿主视口 36/36、schema 35/327 无漂移。真实直播场次中有在途语音/候选的模式切换观察仍属操作员真机场次。
- 「致谢策略草稿试算与校验提示」已补齐（详见 [致谢策略草稿试算与校验提示](2026-12-27-v61-gift-trial-draft.md)）：「互动致谢」表单新增草稿试算区，按当前草稿模拟单条礼物（重点/普通）、合并普通礼物、进房/关注（单人/合并）与点赞，显示命中规则与渲染输出；草稿缺 `{礼物}`/`{数量}`、占位符错误、窗口/阈值越界或重点礼物名称过长/过多时实时列出校验问题并禁用试算；试算不保存、不播报、不改已应用策略，保存仍为 1 处带 `expectedRevision` 的 `configure_gifts`。新增纯函数 `ui/night/gift-trial-model.ts` 镜像宿主模板渲染与策略校验（宿主保存仍以 `GIFT_POLICY_INVALID` 为准），未改 Rust、命令、权限、protobuf、OpenSpec 与 34 ACC。`tests/v561` 47/47（新增 `gift-trial-ui.test.cjs` 4 项）、双宿主走查 `32/32 clean`（`policy trial: ok`，`giftTrialOk`/`giftValidationOk` 全真）、双宿主视口 36/36、桌面 clippy 通过、schema 35/327 无漂移。真实场次中在途播放/候选下应用致谢修订仍属操作员真机场次。
- 「角色与人设试读与回复规则编辑」已补入「智能体 → 角色与人设」（详见 [角色试读草稿与回复规则编辑](2026-12-27-v61-persona-trial-draft.md)）：角色页「评论互动」此前只能改人设与回复风格，回复规则、屏蔽词、单条字数上限、拒答话术与是否播报拒答只在运行面「回复规则」抽屉可改；现补齐全部字段编辑（`#conversation-rules`/`#conversation-blocked-words`/`#conversation-max-chars`/`speak_refusal`/`#conversation-refusal`），差异块对包含屏蔽词草稿的 `draftPrefs` 计算，保存仍为唯一 1 处带 `expectedRevision` 的 `configure_conversation`。新增纯函数 `ui/night/persona-trial-model.ts`（`validatePersonaDraft` 镜像 `ConversationPreferences::normalize` 边界，`trialPersonaDraft` 镜像屏蔽词跳过 `rule_blocked`、出口守门 `reply_blocked`（字数 ≤上限/默认 96 且不含屏蔽词）、拒答与 `speak_refusal`、按模式给分流走向）与表单内「角色试读」区（模拟评论 `#persona-trial-comment` + 可选模拟回复 `#persona-trial-reply`、校验块、结果块与「草稿尚未生效：仅为试读，不保存、不播报、不修改已应用修订 N。」）。试读只检查确定性规则，不调用模型、不保存、不播报、不改已应用修订；人设与自由规则语气仅在模型判定时生效，界面已明示。未改 Rust、命令名、权限、protobuf、OpenSpec 与 34 ACC。`tests/v561` 50/50（新增 `persona-trial-ui.test.cjs` 3 项，`policy-trial-ui.test.cjs` 差异块断言同步 `diffPrefs(baseline, draftPrefs)`）、双宿主走查 `32/32 clean`（WebView2 `persona trial: ok` 全真，`policy trial: ok` 与 guard/ledger/skills 回归，修订 2→3→4）、双宿主视口 36/36（90/90 断言）、桌面 clippy 通过、schema 35/327 无漂移、secrets 4064 文件 0 诊断、OpenSpec 205/0。真实场次中在途播放/候选下的转换仍属操作员真机场次；操作员命令与 34 ACC 不变。
- 「任务分配总览与系统设置快捷键/数据位置区块」已补入「设置 → 模型配置 / 系统设置」（详见 [任务分配总览与系统设置区块](2026-12-27-v61-task-routing-settings.md)）：模型配置「任务分配」占位卡替换为只读总览，经既有 `v561_tts_settings`/`v561_semantic_settings` 只读 `read`（顺序读并遇 `BUSY` 重试一次）汇总默认文本模型、默认语音配置、本场肖像与 FlashHead 目录，提供刷新与三页签内跳转（经未保存守卫），并明示「按用途路由尚未接入：没有按用途选择模型的开关或字段，当前所有任务固定使用各模型的默认配置」；浏览器预览只显示离线说明。系统设置新增只读「快捷键」卡（仅实际绑定的 `Alt+M` 紧急静音及静音后须结束本场重开才恢复、未收到回执显示未知的边界，界面不提供自定义/改键）与「数据位置」卡（单一数据根 `config.json`/`nai.db`/`assets/`/`logs/`/`recordings/`/`cache/`、启动参数 `--data-root <目录>`、切换不自动迁移；不读取/显示绝对路径、不提供迁移/清理假控件）。新增 `task-routing-model.ts`/`settings-model.ts` 与 `tests/v561/task-routing-settings-ui.test.cjs` 4 项 → `tests/v561` 54/54；`check-v561-pages.mjs` 取消任务分配占位标记并新增系统设置/任务分配断言，双宿主走查 `32/32 clean`、双宿主视口 36/36（90/90 断言）；未改 Rust、命令名、权限、protobuf、OpenSpec 与 34 ACC；桌面 clippy 通过、schema 35/327 无漂移、secrets 4068 文件 0 诊断、OpenSpec 205/0。非真机界面剩余项清零，操作员命令与 34 ACC 不变。
- 工程档案 `project-engineering-file.md` 已同步至 2026-12-27 收尾（原停在 2026-12-26）：补充夜航 UI 重构、`add-narrative-library` 归档与 P3–P7 实施包状态、策略修订/试算/设备电平/任务分配与系统设置 ADR、接口约定、验证基线（`tests/v561` 54/54、双宿主走查 32/32、视口 36/36（90/90 断言）、桌面串行 167/0/6、`d142985` CI run `52102940469` 双平台 success）、已知风险与待办；不勾任务、不改 34 ACC，§4 剩余操作员任务清单与 34 ACC 状态不变。
- 「P2 3.2 真机连续 30 分钟纯语音场」已在本机真机执行并修复 4 处阻塞宿主缺陷（详见 [P2 3.2 真机连续场](2026-12-27-v61-p2-soak.md)）：`begin_narration` 先启动收件再安装 narration/候选（空会话 `StartVoice` 重开收件会清空状态）；`Controller::status()` 先读 `busy` 再克隆缓存视图（避免旧 running 视图配 `busy=false` 被误判 `Partial`）；内容库 pending 断点每句写入（`mark_program_pending` 克隆候选不清空，内容末句提交后换下一候选，无候选拒绝开播）；`apps/workbench-desktop/Cargo.toml` 镜像根 workspace 的 `sha2`/`nai-media-core` `opt-level=2`（桌面包被 exclude，debug 版持锁 SHA-256 2–6ms 超设备取锁 4ms 预算导致 `AUDIO_PLAYBACK_IO_FAILED`；未放宽时限/断言，临时诊断已回退）。新增 `scripts/check-v561-p2-soak.mjs`（真机起宿主、授权固定 4 文件 80 句文本库、1s 采样、`--analyze` 离线复算）；60 秒/90 秒冒烟 `ok`，1800 秒场 `[soak] ok`（`elapsed_ms=1800005`、`samples=1735`、`history_delta=196`、`final_round=3`、`distinct_contents=4`、`max_history_step=1`、`device_completed_samples=115`、`cursor_mismatch_samples=0`、`problems=[]`，196 条 settle 全 `Complete`、0 条 `NAI_STREAM` 诊断，许可采样 0 失败）；总规格任务按整包验收保持未勾，34 ACC 仍 2/1/31。门控：桌面串行 **169/0/6**（新增 2 条）、host `--lib` **21/0**（新增 1 条）、两侧 clippy 通过、schema 35/327 无漂移、secrets 4070 文件 0 诊断、OpenSpec 205/0、`tests/v561` 54/54、双宿主走查 32/32、双宿主视口 36/36（90/90 断言）；本机 `cargo xtask check --profile workbench` 仍停在 symlink 特权用例。§4 总规格清单已移除 3.2，其余操作员任务与 34 ACC 不变。
- 「P5 实施包真机验证与归档（`persist-story-and-viewer-memory` 2.3）」已完成（详见 [P5 真机记忆与归档记录](2026-12-27-v61-p5-memory-real.md)）：新增 `scripts/check-v561-p5-memory-real.mjs` 在真实桌面宿主（隔离 `--data-root`）经 WebView2/Tauri 调 `v561_memory` 与 `v561_playback_checkpoint_command`，6 次真实 `taskkill /T /F` 强杀重启，**`[p5] ok 110 checks`**；I03 覆盖同名异人、跨房、无 UID 临时上下文、范围/摘要过滤、纠错版本、遗忘墓碑、过期清理、预取旧代次失效、仅 `Complete` 续讲与跨进程保持（5 条目/2 墓碑/1 已播事实/游标）；D03 四类崩溃点重启清退/`Partial`/`Unknown`、显式核实完成与显式丢弃、重复回执去重、旧 epoch 拒绝（`restart_epoch=5`、`committed_tx_count=2`）；未改生产代码与 34 ACC。任务 2.3 已勾并归档为 `openspec/changes/archive/2026-12-27-persist-story-and-viewer-memory/`，主规格 `openspec/specs/seven-domain-memory/spec.md`（Purpose 已补写，OpenSpec 205/0）；门控：桌面串行 169/0/6、host `--lib` 21/0、桌面 clippy 通过、`tests/v561` 54/54、schema 35/327、secrets 4072 文件 0 诊断、registry 34 ACC 2/1/31 未改、diff CLEAN。§4 总规格待操作员清单移除 6.1/6.2 与 P5 实施包 2.3；总规格 6.1/6.2 仍按整包验收保持未勾。
- 「P6 实施包真机验证与归档（`add-unattended-safety` 2.3）」已完成（详见 [P6 真机无人值守与复盘证据](2026-12-27-v61-p6-unattended-real.md)）：新增 `scripts/check-v561-p6-safety-evidence-real.mjs` 在真实桌面宿主（隔离 `--data-root`）经 WebView2/Tauri 调 `v561_unattended_safety`、`v561_session_evidence` 与 `v561_memory`，3 次真实 `taskkill /T /F` 强杀重启，**`[p6] ok 346 checks`**——S01 五项预检逐项拒绝、五类故障真实墙钟静音延迟 `clock-stopped 250`/`model-hung 265`/`database-locked 248`/`media-lost 247`/`no-response 242` ms、硬截止终态 439 ms 不可恢复、租约到期 301 ms/过期心跳 297 ms/强杀重启后过期武装租约 4714 ms 与 2547 ms/重启后故障 249 ms、恢复重检（旧 epoch/缺项拒绝、核验通过仍静音不自动出声、显式武装递增 epoch）、人工例外超时 `end` 331 ms 与 `skip`、预算耗尽 `fallback`/`end`、未授权批量与付费重试拒绝、调用完成/失败/未知费用分别计数；S02 场次 `ev-p6-1`（策略版本 7）13 事件/4 请求、`req-1` 115200 样本、4 笔调用「已知 ¥1.450000 + 2 笔未知」、五层仅 `simulated,local` 确认、加盐脱敏导出替换 UID/昵称/评论且不含原始身份、终止后拒绝写入、两次重启保持；回滚演习撤销最近条目保留已播事实、S01/S02 不受影响、跨重启回滚不丢已播事实。期间修复两处纯单测覆盖不到的宿主缺陷（预检键 `authorization` 与存储明文密钥守卫冲突致真实宿主 S01 写入全失败 → 改键 `authorized`；七域记忆 `previous` 仅内存致宿主 `rollback` 恒 `MEMORY_NO_PREVIOUS` → `Persisted.previous` 持久化并新增单测），未改存储守卫、命令名、权限、前端与 34 ACC。门控：桌面串行 **170/0/6**、桌面 clippy 通过（16.04s）、host `--lib` 21/0、`tests/v561` 54/54、schema 35/327 无漂移、secrets 4075 文件 0 诊断、OpenSpec **206/0**、registry 34 ACC 2/1/31 未改、`git diff --check` CLEAN；双宿主走查/视口沿用 32/32、36/36。任务 2.3 已勾并归档为 `openspec/changes/archive/2026-12-28-add-unattended-safety/`（UTC 2026-12-27T16:40Z，本地 2026-12-28），主规格 `openspec/specs/unattended-safety/spec.md` 与 `openspec/specs/session-evidence-review/spec.md`（Purpose 已手写）；§4 已移除总规格 7.1/7.2 与实施包 2.3，总规格 7.1/7.2 按整包验收保持未勾；其余 5 个实施包仍活动。
- 「P4 故事技能真机举证（`add-storytelling-skill` 2.3/2.4 部分闭环、段落阶段阻塞）」已执行（详见 [P4 故事技能真机举证](2026-12-28-v61-p4-story-real.md)）：新增 `scripts/check-v561-p4-story-real.mjs`，真实桌面宿主（隔离 `--data-root`，`--smoke` 后仅播种默认根 `workbench.text_models` 453 B，3 次启动/3 次 `taskkill /T /F`（前两次后重启回读））实测 **`[p4] ok 103 checks; paragraph stage blocked: STORY_QUOTA_EXHAUSTED`**（2026-12-28T00:57:13Z→00:57:45Z）——真实大纲 3 次成功（`start-topic` 7 条 3255 ms、`propose-prompt` 7 条 4989 ms、8 条 3001 ms）；`generate-paragraph` 真实调用 4974 ms 后返回 `STORY_QUOTA_EXHAUSTED`（调试跟踪 `STORY_LLM max_tokens=1024 error=RESPONSE_TRUNCATED in_tokens=452 out_tokens=1024 usage_known=true text_len=0`，同场三次大纲调用在同一上限下 `out_tokens=447/583/211`、`text_len=359/548/242`），根因是已激活推理模型 `agnes-2.5-flash` 的思考耗尽 1024 输出上限（前序原始响应 `finish_reason=length`、`content=""`、`reasoning_content` 2825 字符、`reasoning_tokens=1024/text_tokens=0`），非故事状态机缺陷；真实状态机闭环含 `set-config` 非法拒绝、`propose-prompt` 不抢播、缺失身份/未知分支/窗口非法/提前结算/截止后投票拒绝、同身份改票仅计最后一票且无金额字段、`resolve-vote` 采纳 `b-1-2`（version 1→2、旧分支撤销且旧预取/开播/提交 `STORY_STALE_BRANCH`）、平票 `kept:tie`、投活跃 `kept:already_active`、无有效票 `kept:no_valid_votes`、`fallback` 三态、`rollback` 恢复后二次 `STORY_NO_ROLLBACK`、`revoke-active` 清空活跃分支并递增版本、关闭态 `STORY_NOT_STARTED`、强杀重启逐字段保持（sqlite `workbench.story_skill` `revision=22`、`previous=null`）、故事操作前后记忆与 FAQ 逐字段不变且设置只新增 `workbench.story_skill`。真机验证修复宿主段落提示词与既有闸门脱节（原 3–8 句×48–128 字=144–1024 字与 20–40 秒/320–640 字闸门冲突 → 固定 5 句×64–72 字=320–360 字=20–25 秒，未放宽任何闸门），新增单测 `story_prompt_tests::story_paragraph_prompt_range_is_accepted_by_default_gate`；保留 `#[cfg(debug_assertions)]`+`NAI_TRACE_STORY` 调试跟踪 1 行，未改适配器输出上限/配置校验/契约/命令名/权限/34 ACC。门控：桌面串行 **171/0/6**（19.94s）、桌面 clippy 通过（17.29s）、host `--lib` 21/0、`tests/v561` 54/54、schema 35/327 无漂移、secrets 4079 文件 0 诊断、OpenSpec 206/0、registry 34 ACC 2/1/31 未改、`git diff --check` CLEAN；未改前端，双宿主走查/视口沿用 32/32、36/36。任务 2.3/2.4 保持未勾、实施包保持活动未归档；总规格 5.1/5.2 按整包验收保持未勾；§4 实施包清单已加注阻塞原因。提交与 CI 读数待回填。
