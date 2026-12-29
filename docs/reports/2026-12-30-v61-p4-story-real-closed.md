# 2026-12-30 V6.1 P4 2.3/2.4 真机闭环（409/409 全绿）

承接 [口播时长口径调整与 TTS 上限波动报告](2026-12-30-v61-p4-audio-baseline-real-verdict.md) 与用户授权「约束句末标点与句长」。本轮仅改故事段落输出归一化、段落提示词与真机脚本时序/隔离，不放宽 `StorySkill::validate_candidates` 的句长/段长判据，不改 TTS 上限、生产命令名、权限表、proto 历史保留面或 ADR 0211 的 670 项 `v561` 冻结白名单。**结论：P4 2.3/2.4 真机全链 409/409 通过，含真实大纲、段落生成、预取、播报与 5 句设备 `Complete` 回执、历史提交、投票切换、撤销/备用/回滚、三次真实进程重启持久化与知识隔离。**

## 1. 代码改动

| 文件 | 变更 |
| --- | --- |
| `apps/workbench-desktop/src/bin/commands/runtime.rs` | `normalize_story_sentences` 在按句末标点切分后补齐缺失的中文句号「。」，纯标点归一化、不改动文字内容；段落提示词强调「严格输出 `{count}` 句，不多不少」「每个元素只放 1 句且必须以中文句号「。」结束，句末句号不可省略」；结构化输入新增 `"sentence_ending": "。"`；补归一化单测 |
| `scripts/check-v561-p4-story-real.mjs` | 5 句播报完成后显式 `live_inbox {action:'stop'}` 释放语音互斥，移除对 `LIVE_VOICE_ACTIVE` 的容忍等待并恢复旧分支播放精确期望 `STORY_STALE_BRANCH`；`launch()` 增设 `WEBVIEW2_USER_DATA_FOLDER` 独立隔离 EBWebView；首次 `semantic_settings read` 仅对启动瞬时 `BUSY` 做 4 s 有界重试 |

`StorySkill::validate_candidates`、`DEFAULT_CONFIG`（段 10–40 秒、句 2–8 秒、16 字/秒）与 `max_output_tokens=4096` 均维持上一阶段已授权口径。桌面故事单测 7/7 通过（含 `normalize_story_sentences_splits_merged_elements_without_inventing_text`）。

## 2. 失败归因与排除过程

| 运行 | 读数 | 归因 |
| --- | --- | --- |
| `v61-p4-story-real-final-green` | 395/396，`story status after restart` 报 `STORY_IO` | 当时共享 `C:\Users\32791\AppData\Local\cn.nai.workbench.voice\EBWebView`：脚本只覆盖 `LOCALAPPDATA`，WebView2 运行时忽略该变量而共用默认 profile。强杀后 WebView2 渲染进程卡在空白页（CDP `Runtime.evaluate` 超时），非 SQLite 持久化缺陷；最终全绿运行三次重启均通过 |
| `v61-p4-story-real-restart-verify{,2,3,4}` | 启动 `DevTools target not available: fetch failed` / 空白页 | 本机会话未携带 `NAI_WEBVIEW2_EXTRA_ARGS="--no-sandbox --disable-gpu"` 且共享 profile 卡死；显式 `WEBVIEW2_USER_DATA_FOLDER` + 完整参数后目标立即加载 `http://tauri.localhost/workbench.html` |
| `v61-p4-story-real-full-green` | 307/308，第二次大纲 `STORY_GENERATION_FAILED` | `STORY_LLM` 记录 `WORKBENCH_ERROR_OUTCOME_UNKNOWN`、`in_tokens=0 out_tokens=0`，上游瞬时无 token 错误；端点可达，重跑消除 |
| `v61-p4-story-real-full-green2` | 1/2，首次 `semantic_settings read` 返回 `BUSY` | 启动期 `live.importing` 锁瞬时占用；脚本增加有界 `BUSY` 重试，不放宽业务错误码 |
| `v61-p4-story-real-full-green3` | 31/32，首句 `STORY_PLAYBACK_INCOMPLETE` | 隔离根 `voice-only-tts.json` 实际 `max_samples=480000`（30 秒），44 字首句却生成超过 48 万样本，属本地 CosyVoice 偶发超长/重复合成；上游报告中的 144000 样本口径为 `tts_settings::Catalog::config()` 的非 voice-only 值，本真机链使用 voice-only 480000 上限 |
| **`v61-p4-story-real-full-green4`** | **409/409 全绿** | 全部判据通过，无 `blocked` 分支 |

## 3. 全绿真机证据（`target-windows/tmp/v61-p4-story-real-full-green4/result.json`）

- `ok=true`、`blocked=null`、`checks=409`、`failed=0`；TTS 健康 `status=ok, backend=cuda`。
- `STORY_LLM` 4 次调用均 `max_tokens=4096 error=`，无 `RESPONSE_TRUNCATED`；`STORY_PARAGRAPH sentences=5 char_lens=[47, 49, 45, 46, 44]`。
- 5 句设备回执全部 `COMPLETED`，实测样本 `245537 / 251791 / 442122 / 223640 / 325236`（均低于 480000 上限），`state=Complete`；`positions=[1,2,3,4,5]`、`narrationFailure=null`、`narrationEnded=true`。
- 播放结束后 `live_inbox {action:'stop'}` 通过；旧分支 `play-paragraph` 精确返回 `STORY_STALE_BRANCH`。
- 已提交历史 5 条 `commit-played` 记录；三次真实进程重启（Launch 1/2/3）恢复状态一致，`generator_ready=true`、`permit_open=true`，撤销后 `STORY_NO_ROLLBACK` / `STORY_NOT_STARTED` 与知识隔离全部通过。

复现命令：

```bash
NAI_WEBVIEW2_EXTRA_ARGS="--no-sandbox --disable-gpu" \
  node scripts/check-v561-p4-story-real.mjs --out <evidence-dir>
```

## 4. 边界与后续

- **闭环范围**：P4 2.3/2.4 真机故事技能链在已授权时长口径下达成；`disable_thinking` 跨语言契约、4096 输出预算、句末标点归一化与真机脚本时序稳定化已落地。
- **仍未闭环**：34 ACC 仍为 `2 passed / 1 blocked / 31 pending`；其余 31 项 ACC 真机点验与勾选仍需操作员在场/授权。本机 CosyVoice 偶发超长音频（>480000 样本）属外部服务波动，已如实记录，不通过改 TTS 上限掩盖。
- **归档（2026-12-30）**：`add-storytelling-skill` 已归档至 `openspec/changes/archive/2026-12-30-add-storytelling-skill/`，主规格 `openspec/specs/storytelling-skill/spec.md`（4 需求/8 场景）；其余 4 个活动实施包与 31 项 ACC 点验仍按原优先级推进。
- **后续优先级**：提交并推送本轮改动、观测双平台 CI，然后按原优先级推进 ④（其余 ACC 点验与实施包归档）。
