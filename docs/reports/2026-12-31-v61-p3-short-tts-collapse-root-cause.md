# 2026-12-31 V6.1 P3 短句 TTS 塌缩定量定位与只读诊断脚本

承接 [导演锁修复报告](2026-12-31-v61-p3-reply-aborted-director-lock.md) §4 的残余项「短句 TTS 5 次塌缩本身未定位（CosyVoice 非确定）」。本轮绕开宿主与模型凭据，直接对本机 audiocpp CosyVoice3 的 `/v1/audio/speech` 做只读定量探测，得到与既有认知不同的结论：**当前本机 provider 对同一文本完全确定性输出；塌缩不是随机失败，而是部分极短中文文本确定性产出近静音音频，因此同文本 5 次重试不可能自救**。本轮新增只读诊断脚本 `scripts/diagnose-tts-collapse.mjs`，未改生产代码、重试次数、时长下界、操作员配置、命令面、权限表、契约、前端与 34 ACC 判据/状态。

## 1. 结论与证据边界

- **已定位**：provider 侧对特定极短文本确定性产出近静音音频；我们的 `trim_silence` 对全静音片段原样保留，随后 `verify_duration` 按 `minimum_samples` 判 `WORKBENCH_ERROR_TRUNCATED`，是刻意设计的「不把截断冒充完播」防线，不是误判。
- **已推翻的旧假设**：`apps/workbench-engine/src/speech/tts.rs` 顶部注释记录「单次 3/10 可用、3 次 6/10、故 5 次约 4/5」，属于历史 provider 行为的测量；在当前本机 CosyVoice3 上，同一文本的重复请求逐字节同形（样本数与峰值完全一致），5 次同文本重试只是重复同一次失败并额外消耗约 2.7–5.3 s。
- **证据边界（不越界宣称）**：真机 `reverify4` 与 `aborted-fix1` 的 `event=1` 未记录模型回复原文（匿名 trace 刻意不含文本），因此**不能断言**真机 event=1 的具体文本就是下面探测到的某一个字；本次证明的是「同文本确定性近静音塌缩」这一机制足以解释 5 次连续 `Truncated` 且重试无效，把它从「随机.provider 非确定」改为「provider 文本相关确定性塌缩」。

## 2. 定量证据

### 2.1 真机侧观测

| 场次 | `event=1` 轨迹 | 结论 |
| --- | --- | --- |
| `v61-p3-llm-real-reverify4` | `audition=1 PREPARING` → 5,343 ms 后 `WORKBENCH_ERROR_TRUNCATED samples=None played=None`；随后 `event=2/3` `chat=reply` 但无 `audition=` | 旧 `settle` 置 `Unknown` 锁死（已由 `6423203` 修复） |
| `v61-p3-llm-real-aborted-fix1` | `audition=1 PREPARING` → 2,708 ms 后 `WORKBENCH_ERROR_TRUNCATED samples=None played=None`；`settle state=Aborted`；`event=2` 4,420 ms 后 `audition=1 COMPLETED samples=39748 played=39748` | 锁死已消除；TTS 失败仍发生 |

### 2.2 直接 HTTP 探测（本机 `http://127.0.0.1:8080/v1`，`/health` `ok/cuda/models=1`）

与 `crates/nai-runtime-core/src/tts.rs` 及 `adapters/llm-openai/src/audiocpp.rs` 同口径复算 `minimum_samples`（24 kHz，CJK 60 ms/字）、`trim_silence`（阈值 500、两侧各留 1200 样本、全静音原样保留）与 `verify_duration`：

- 批量探测 **24 条短文本 × 3 次 = 72 次请求**：**24/24 文本完全确定性**（同文本 3 次 `raw/trimmed/peak` 全部相同）。
- 确定性近静音截断 **3/24**：`好`（960 样本 / floor 1440 / peak 3）、`不`（960 / 1440 / peak 3）、`哈哈`（1920 / 2880 / peak 5）；峰值 3–5 远低于静音阈值 500，`trim_silence` 因全静音保留原长，`verify_duration` 判 `Truncated`。
- 另有 2 条短文本（`对`、`可以`）3/3 确定性不返回 WAV，属 provider 侧另一类确定性异常。
- 其余 19 条（含 `嗯`/`啊`/`哦`/`呀`/`是`/`好的`/`谢谢`/`欢迎`/`晚安`/`你好`/`没问题`/`晚上好呀`/`今天过得怎么样呀` 等）均有效发声且通过时长下界，例如 `晚上好呀` 固定 67,200→裁剪后 52,918 样本、peak 7,331。

### 2.3 可复用只读诊断脚本验证

新增 `scripts/diagnose-tts-collapse.mjs`（默认 13 条短句 × 3 次，支持 `--text`、`--attempts`、`--endpoint`、`--out`）：

- 默认运行：`texts=13`、`deterministic_texts=13/13`、`collapsed_texts=["好","不","哈哈"]`，证据落 `target-windows/tmp/tts-collapse-diag1/diagnose-tts-collapse.json`。
- 复现 5 次重试场景：`--text "好" --text "晚上好呀" --attempts 5` → `好` **5/5** 全为 `960@3`（低于 floor 1440），`晚上好呀` **5/5** 全为 `52918@7331`（floor 5760，通过）。直接证明同文本重试对塌缩为零收益。

## 3. 精确根因链（跨层）

```
操作员规则「最多 6 个汉字」→ 模型可能输出极短文本（如单字 / 叠词）
  ↓
CosyVoice3 对该文本确定性产出近静音 PCM（peak 3–5，960–1920 样本）
  ↓
audiocpp.rs::trim_silence：无样本超过阈值 500 → 全静音片段原样保留
  ↓
runtime-core/tts.rs::verify_duration：trimmed < minimum_samples(text) → Error::Truncated
  ↓
engine/speech/tts.rs::verified：MAX_ATTEMPTS=5，同一 text 重试 5 次
  ↓
provider 确定性 → 5 次结果完全相同 → 2.7–5.3 s 后仍 WORKBENCH_ERROR_TRUNCATED
  ↓
桌面 settle：Reply/AutoSocial + samples=None → PlaybackState::Aborted（6423203 已释放许可，不再锁死）
```

## 4. 两版方案与推荐（不擅自改判据）

| 方案 | 做法 | 适用场景 / 代价 / 风险 |
| --- | --- | --- |
| **A. 保持策略、约束输入 + 一键诊断（推荐）** | 不改 `MAX_ATTEMPTS=5` 与 `minimum_samples` 判据；在操作员策略修订的 `rules` 中增加「回复至少两个字，不用单字/语气词/叠词」类最小长度约束（需操作员确认），出现异常时用 `node scripts/diagnose-tts-collapse.mjs --text "<回复>" --attempts 5` 当场判定是否 provider 塌缩 | 代价：需要操作员更新策略并真机复验；风险最低，不削弱「不把截断冒充完播」的验收防线，也不改变 provider 恢复非确定性时的 5 次重试收益 |
| **B. 增加确定性塌缩早停（备选，需授权）** | 在 `engine/speech/tts.rs::verified` 观测每次 attempt 的样本数，若连续相同且低于 floor 时提前终止剩余重试 | 可减少约 2.7–5.3 s 无效等待；但必须向 `verified` 传递每次 attempt 的样本数，且若未来 provider 恢复非确定性会牺牲恢复率，需新增单测 + 真机复验；**本轮不实施** |

按「架构权衡三角」：当前项目处在真机放行评审阶段，安全底线（部分冒充完播即阻断放行）不参与权衡，因此优先 A。触发切换到 B 的条件：同一真实场次中因极短文本连续出现多次 5 次无效重试，且累计延迟超出播放预算。

## 5. 验证与未变项

- 诊断脚本：`node scripts/diagnose-tts-collapse.mjs`（13 条 × 3 次）、`--text "好" --text "晚上好呀" --attempts 5`、参数边界 `--attempts 0` 拒绝，均按预期运行；只读调用本机 TTS，不写数据根、不写 registry。
- 未改：生产行为、`MAX_ATTEMPTS`、时长下界、操作员配置与策略修订、旧根 `nai.db`、命令面、权限表、proto、前端与 34 ACC 判据/状态（保持 `3 passed / 1 blocked / 30 pending`）。
- 注释口径对齐（后续提交）：`apps/workbench-engine/src/speech/tts.rs` 中 `MAX_ATTEMPTS` 的旧注释仍记「单次 3/10 可用、5 次约 4/5」，与本轮实测冲突，已改写为「更早期 provider 的历史测量；当前本机 CosyVoice3 对同文本确定性输出，极短文本 5 次必塌缩；保留重试上限供真正瞬时故障恢复，并指向 `diagnose-tts-collapse.mjs`」。零行为改动，`cargo clippy -p nai-workbench-engine --lib -- -D warnings` 0 警告、架构守卫通过。
- 残余待定不变：CR-003/004 规格裁定；CR-006（`stop` 后桥重开偶发异常）未复现；`ACC-V561-TTS-02` 待操作员试听 5 段 WAV；30 项 ACC 与 4 个活动实施包待真实平台场次。
- **CI 回填（2026-12-31）**：提交 `d980f54` 触发的 run `52877528156` 双平台 `completed/success`（Ubuntu `01:18:34Z→01:29:42Z`、Windows `01:18:34Z→01:46:55Z`，各 24 步无失败步骤）；上一轮因匿名 API 配额未能确认，此处按实测读数补齐。

## 6. 下一步

1. **已落地（2026-12-31）**：操作员裁定采用方案 A，`PREFS.rules` 改为「2 到 6 个汉字，不用单字、语气词或叠词」，真机 `check-p3-llm-real` **30/30**、`check-p3-permission-real` **51/51** 均 0 次 `WORKBENCH_ERROR_TRUNCATED`，详见 [方案 A 与 CR-003/004 裁定报告](2026-12-31-v61-p3-plan-a-and-cr003-cr004-adjudication.md)；
2. 任何后续 `voice-check … WORKBENCH_ERROR_TRUNCATED` 出现时，先用本诊断脚本对模型回复原文做 `--attempts 5` 取证，不再笼统记为「CosyVoice 随机塌缩」；
3. TTS-02 试听结论或 CR-003/004 裁定回来后，再推进对应放行项。
