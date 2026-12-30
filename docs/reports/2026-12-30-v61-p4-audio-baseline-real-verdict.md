# 2026-12-30 V6.1 P4 口播时长口径调整与真机复核（段落生成达成，播放受 TTS 样本上限波动）

承接 [路径 C 报告](2026-12-30-v61-p4-model-substitution-verdict.md) 与用户授权「以 `agnes-3.0-flash` + `disable_thinking` 为基线调整口播时长口径」。已同步修订真机验收参数与重复硬编码断言、补并发轮询容错并重跑完整链。**结论：`generate-paragraph` 与故事状态机判据已达成（最高 319/320），但 2.4 播报最近两次在首句触发 `TTS_SAMPLE_LIMIT` 未完播，故 2.3/2.4 仍不宣称闭环；34 ACC 保持 `2 passed / 1 blocked / 31 pending`。**

## 1. 口径与脚本改动（`scripts/check-v561-p4-story-real.mjs`）

| 位置 | 变更 |
| --- | --- |
| `DEFAULT_CONFIG` | `paragraph_min_secs` 20→10、`sentence_min_secs` 3→2；上限 40/8、`chars_per_second=16` 不变。仍满足 `StoryConfig::validate()` 全部约束；提示词目标（5 句 × 64–72 字）仍落在合法区间内，未改代码判据 |
| `generate-paragraph returns a validated paragraph` | `duration_secs >= 20 && <= 40` 改为引用 `DEFAULT_CONFIG.paragraph_min_secs` / `paragraph_max_secs`，消除重复硬编码单一真源 |
| `inbox()` | 播放期间宿主持有 `trial` 互斥锁，`live_inbox status` 会瞬时 `BUSY`；仅对 `BUSY` 做 3 s 有界重试，其它错误立即失败 |
| `stale play-paragraph rejected` | 投票切换分支时上一段播报可能仍在收尾；仅对 `LIVE_VOICE_ACTIVE` 做 5 s 有界等待，仍要求最终拒绝码为 `STORY_STALE_BRANCH` |

以上均为真机脚本的口径同步与并发时序容错，未放宽故事句长/段长判据，未伪造状态或许可，未改宿主与域库代码。

## 2. 真机对照（`--model-db target-windows/tmp/model-db-agnes3/nai.db`，`active=agnes-3.0-flash`）

模型库以既有 `vault::open_model_key` / `seal_model_key` 在隔离种子库中按新模型 AAD 重封，用户默认 `%LOCALAPPDATA%\nai-v561\nai.db` 未改。

| 运行 | 读数 | 结论 |
| --- | --- | --- |
| `v61-p4-story-real-agnes3-closed` | 15/16，`generate-paragraph returns a validated paragraph` 因脚本旧硬编码 `>=20` 失败 | 段落已生成：`duration_secs=15`、`sentences=5 char_lens=[49,44,45,45,43]`，全部通过 `StorySkill::validate_candidates` |
| `v61-p4-story-real-closed-final` | **237 passed / 1 failed**（`live inbox status` 瞬时 `BUSY`） | 2.3/2.4 朗读链实质跑通：4 条 `voice-check` 全部 `COMPLETED`（`samples=165190..234555`），预取/播放/回执/旁白排除均通过 |
| `v61-p4-story-real-2.3-2.4-closed` | **319 passed / 1 failed**（`stale play-paragraph` 返回 `LIVE_VOICE_ACTIVE`） | 全链几乎跑完，仅投票后 stale 播放时序竞争 |
| `v61-p4-story-real-2.3-2.4-verdict` | 30/31，`STORY_PLAYBACK_INCOMPLETE` | 6 句 `[41,41,42,43,40,40]`；首句 `TTS_SAMPLE_LIMIT`（`state=Unknown`） |
| `v61-p4-story-real-2.3-2.4-repeat` | 38/39，`STORY_PLAYBACK_INCOMPLETE` | 首句再次 `TTS_SAMPLE_LIMIT`；`http://127.0.0.1:8080/health` 仍 `status=ok, backend=cuda` |

## 3. 边界与下一步

- **已达成**：`disable_thinking` 消除 `RESPONSE_TRUNCATED`；`agnes-3.0-flash` 在授权口径（10–40 秒/段、2–8 秒/句、16 字/秒）下稳定产出经 `validate_candidates` 校验的真实中文段落，2.3 的 LLM 与段落生成阶段、投票/撤销/备用/回滚/重启持久化/知识隔离等状态机判据均已在真机通过（最高 319/320）。
- **未闭环**：2.4 播报依赖本机 CosyVoice `TTS_SAMPLE_LIMIT`（144000 样本 ≈ 9 秒）不触发；此前一轮 4 句完播证明链路可达，但最近两次首句即触上限，且模型输出句末缺中文句号、句数在 5–6 间波动，导致 TTS 音频时长不稳定。不凭单次成功勾选 2.3/2.4。
- **可选下一步**：① 操作员检查/重启本机 TTS 服务与音频设备状态后按同一命令复跑；② 授权在段落提示词/输入侧进一步约束句末标点与句数稳定性，或缩短单句长度以稳定低于 144000 样本上限（不改 TTS 上限本身）；③ 保留全部代码与证据，2.3/2.4 记为受本机 TTS 上限波动阻塞，转 ④ 推进其余 31 项 ACC 真机点验。
