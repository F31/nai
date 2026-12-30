# 2026-12-31 V6.1 P3 实时回答输出预算默认值修复（`live_value` 256→512）与 `check-p3-llm-real.mjs` 复跑

承接 [P3 真实模型与权限真机复验](2026-12-31-v61-p3-llm-perm-reverify.md) §5 的下一步 A：`check-p3-llm-real.mjs` 在上游推理模型 `agnes-2.5-flash` 下三次场次仅 27/30、29/30、27/30，失败项为 `LLM_ANSWER_TRUNCATED`；当时记录配置 `max_output_tokens: null` 按 512 默认，建议操作员在 256–1024 内上调或改用非推理模型。本轮在核对预算传递链时发现**默认值被遮蔽的真实缺陷**：实时回答实际一直按 **256** 下发，而非文档/schema 的 512。修复后本地与真机复跑取得两场 **30/30**。未改操作员配置与 `%LOCALAPPDATA%\nai-v561\nai.db`、未改命令面/权限表/proto/前端/34 ACC 判据与状态。

## 1. 缺陷：`live_value()` 把未配置的输出预算映射为 256，遮蔽 512 默认

- **位置**：`apps/workbench-desktop/src/bin/faq/semantic.rs::Config::live_value`（`"max_output_tokens": self.max_output_tokens.unwrap_or(256)`），由 `apps/workbench-desktop/src/bin/setup.rs:47` 注入实时会话 profile 的 `llm` 字段。
- **冲突的证据链**：
  - `schemas/config/live-session.schema.json` 的 `llm.max_output_tokens` 为 `"minimum":256,"maximum":4096,"default":512`；
  - 引擎 `apps/workbench-engine/src/speech/reply_llm.rs` 的 `default_output_tokens()=512`、`Config::validate` 校验 `256..=1024`（2026-11-18 授权：实时回答默认 512、范围 256–1024）；
  - 但 `live_value()` 总下发具体数字（`None → 256`），引擎的 512 默认**永不可达**，实时回答预算自 `live_value` 引入后一直只有 512 的一半。
- **真机侧证据**：修复前 `target-windows/tmp/v61-p3-llm-real-reverify{,2,3}/data/cache/.tmp*` 会话 profile 均为 `"max_output_tokens":256`；修复后 `v61-p3-llm-real-reverify{,5,6}` 均为 `"max_output_tokens":512`（`max_answer_chars=96` 不变）。
- **修复**（`semantic.rs:45-49,142-146,165`）：新增常量 `LIVE_DEFAULT_OUTPUT_TOKENS: u32 = 512`，`live_value()` 与 `validate()` 都引用它；显式配置值原样透传（`Some(1024)`→1024、`Some(256)`→256）。不改上限范围（`reply_llm` 仍 `256..=1024`，目录/schema 仍 `256..=4096`）。

## 2. 回归单测与注入反证

- 新增 `apps/workbench-desktop/src/bin/faq/semantic.rs::tests::live_value_uses_documented_default_output_budget`：`max_output_tokens: None` → `live_value()` 发 512、`max_answer_chars` 0→96；`Some(1024)`/`Some(256)` 原样透传。
- **注入反证**：把 `LIVE_DEFAULT_OUTPUT_TOKENS` 改回 256，新单测以 `left: Some(256) / right: Some(512)` 失败；恢复 512 后通过。
- 桌面 `--bin nai-workbench` 单测 **76 passed / 0 failed / 6 ignored**（新增 1 条）；桌面 clippy `-D warnings` 0 警告；重编 `target-windows/build/debug/nai-workbench.exe`（2026-12-31 04:21）。

## 3. 真机复跑（重编后 exe、隔离根、旧根 `workbench.text_models` 只读播种，配置未改）

| 场次 | 结果 | 说明 |
| --- | --- | --- |
| `v61-p3-llm-real-reverify4`（首场，512） | 27/30，失败 `chat.model_reply_spoken` / `chat.reply_timing_complete` / `chat.not_faq_path` | 模型截断消失：首条回答 `晚上好呀` 进入 TTS 但 5 次尝试均低于时长下限 → `WORKBENCH_ERROR_TRUNCATED`（`audition=1 … kind=7`，5.34 s）；第 2/3 条 `chat=reply` 后 30 s 内未起播，`state=review_expired` |
| `v61-p3-llm-real-reverify5`（512） | **`[p3-llm] ok checks=30 failed=0`**（61,680 ms） | 首条 `LLM_ANSWER_TRUNCATED`，第 2 条候选 `今天过得怎么样呀` 完播：`audition=1 COMPLETED samples=59059 played=59059`、`permit=1 settle … completed=true`、`event=2 … ReplyTiming{tts_pcm_ms:1813, terminal_ms:5356}` |
| `v61-p3-llm-real-reverify6`（512） | **`[p3-llm] ok checks=30 failed=0`**（67,656 ms） | 同场型：`audition=1 COMPLETED samples=59059 played=59059`；`exe.stderr.log` 16 行（`audition=4 / permit=1 / event=11`），三命名空间并存不撞号 |

**对首场 TTS 失败的归因（如实记录，未宣称修复）**：同一文本 `晚上好呀` 直接 `POST http://127.0.0.1:8080/v1/audio/speech`（`model=cosyvoice3`、`voice=""`、`language=chinese`、`response_format=wav`）连续 5 次均返回 67200 样本（134,444 字节 WAV），按引擎 `trim_silence` 同口径裁剪后 52,918 样本，远高于 4 字下限 5,760 样本（`CJK_CHARACTER_TENTHS_MS=6 × 4 × 240`）。`speech/tts.rs::verified` 的 5 次重试（单次可用率约 3/10 的既有注释）在短句上仍可能整段塌缩，属本地 CosyVoice 非确定；同场后续第 2/3 条 30 s `review_expired` 未起播的原因未定位（无 `audition=2/3` trace），两项均记为本轮观察到的残余风险，不改判据、不宣称已解决。

**512 并非根治**：两场 30/30 中首条候选仍出现 `LLM_ANSWER_TRUNCATED`（推理链偶发耗尽 512），脚本按设计以最多 3–4 条候选重试收敛；因此结论限定为「默认预算恢复到文档口径后 `check-p3-llm-real.mjs` 可取得 30/30」，不宣称推理模型截断已被消除。

## 4. 文档与门控

- `docs/provider-live.md` 补充实时回答路径说明：未配置时下发 512（与 schema 默认及 2026-11-18 授权口径一致），目录 >1024 仍会被实时回答拒绝。
- 本地门控（2026-12-31）：桌面单测 **76/0/6**、桌面 clippy `-D warnings` 0 警告、验收 **98/98/0**、契约+平台 **306/306**、架构守卫通过（38 命令 / 历史面 490 路径）、OpenSpec **207/0**、凭据扫描 **4,036 文件 0 诊断**、`check-acceptance-registry` 34 ACC `passed=3 / blocked=1 / pending=30` 未改。

## 5. 边界与未变项

- 未修改操作员 `workbench.text_models`、`config.json`、`%LOCALAPPDATA%\nai-v561\nai.db`（仅只读播种到隔离根）；未改命令面、权限表、proto、前端与 34 ACC。
- 残余不一致（既有，未改）：目录/schema 允许 `max_output_tokens` 至 4096，而 `reply_llm::Config::validate` 仅接受 `256..=1024`；若操作员为故事段落把该值设到 >1024，实时回答会以 `LLM_CONFIG_INVALID` 拒绝。当前配置为 `null`（现走 512），未触发。
- 其余待决策项不变：CR-003/004 待规格裁定；CR-006 未复现；`ACC-V561-TTS-02` 待操作员试听 5 段 WAV；30 项 ACC 与 4 个活动实施包待真实平台场次。

## 6. CI 观测

| CI run | 结论 |
| --- | --- |
| `52834374820`（head `d855876`，本轮代码提交） | `Cancelled`（总时长 46m 43s）：`ubuntu-24.04` 作业完成（仅 Node 20 弃用提示注解，无失败注解）；`windows-latest` 作业触发 `The job has exceeded the maximum execution time of 45m0s` 后被取消（注解 `The operation was canceled.`），未见编译/测试失败注解。按约定不宣称双平台通过，以回填提交触发的下一轮 run 复验 |
| `52842450622`（head `7d42b0b`，回填提交；相对 `d855876` 仅台账/报告文档差异） | 双平台 `Success`，`2 jobs completed`，总时长 `30m 50s`，仅 Node 20 弃用提示注解；据此确认本轮修复（`semantic.rs` 512 默认）在双平台门控通过 |
