# 2026-12-31 V6.1 P3 方案 A 落地与 CR-003/004 规格裁定

承接 [短句 TTS 塌缩定量定位与只读诊断脚本](2026-12-31-v61-p3-short-tts-collapse-root-cause.md) §4 与 [P3 剩余评审项复核](2026-12-31-v61-p3-trial-review-closure.md) §1，按操作员裁定落地：**采用方案 A**（保持 `MAX_ATTEMPTS=5` 与 `minimum_samples` 判据，在策略 `rules` 约束最小输出字数）；**CR-003 保持允许彩排期修订正式策略**；**CR-004 保持语义失败时一次性消费、不归还评论**；**`ACC-V561-TTS-02` 未试听，保持 `pending`**。

## 1. 方案 A：策略最小输出字数约束

| 项 | 内容 |
| --- | --- |
| 改动位置 | `scripts/check-p3-llm-real.mjs`、`scripts/check-p3-permission-real.mjs` 的 `PREFS.rules` |
| 原规则 | `回复必须极短，最多 6 个汉字，不要标点以外的符号，不要表情` |
| 新规则 | `回复必须极短，2 到 6 个汉字，不用单字、语气词或叠词，不要标点以外的符号，不要表情` |
| 不变量 | `MAX_ATTEMPTS=5`、`verify_duration`/`minimum_samples`、`max_reply_chars=24`、`max_output_tokens`、命令面、权限表、proto、前端与 34 ACC 判据/状态均未改 |

配套注释口径对齐：`apps/workbench-engine/src/speech/tts.rs::MAX_ATTEMPTS` 的旧「单次 3/10、5 次约 4/5」测量注释已改写为当前本机 CosyVoice3 文本确定性塌缩口径并指向 `scripts/diagnose-tts-collapse.mjs`（提交 `82c13fe`，零行为改动）。

## 2. 真机复验（隔离根只读播种旧根 `workbench.text_models`）

复现命令（`agnes-3.0-flash`，本机 TTS `cuda/models=1`）：

```bash
NAI_WEBVIEW2_EXTRA_ARGS="--no-sandbox --disable-gpu" \
  node scripts/check-p3-llm-real.mjs --out target-windows/tmp/v61-p3-llm-real-planA \
    --model-db target-windows/tmp/model-db-agnes3/nai.db
NAI_WEBVIEW2_EXTRA_ARGS="--no-sandbox --disable-gpu" \
  node scripts/check-p3-permission-real.mjs --out target-windows/tmp/v61-p3-permission-planA \
    --model-db target-windows/tmp/model-db-agnes3/nai.db
```

| 场次 | 结果 | `WORKBENCH_ERROR_TRUNCATED` | 关键轨迹 |
| --- | --- | --- | --- |
| `v61-p3-llm-real-planA` | **`[p3-llm] ok checks=30 failed=0`**（61,628 ms） | **0** | `event=1` `COMPLETED samples=46967 played=46967`；注入拒答 `event=2` `COMPLETED samples=65269 played=65269` |
| `v61-p3-permission-planA` | **`[p3-perm] ok checks=51 failed=0`**（47,842 ms） | **0** | 讲述库授权/播放中撤权/`NARRATIVE_UNAUTHORIZED`→`NARRATIVE_UNKNOWN_POSITION`、`human` 人工例外 `end`/`skip` 全通过 |

规则回读在两场 `result.json` 的 `prefs.configure_*` 中与新 `rules` 逐字一致；未改操作员 `workbench.text_models`、`config.json` 与旧根 `%LOCALAPPDATA%\nai-v561\nai.db`（仅只读播种）。

**证据边界**：两场为零塌缩的正向复验，并非对方案 A 长期杜绝塌缩的证明；模型仍可能偶发输出单字，届时按 [短句塌缩报告](2026-12-31-v61-p3-short-tts-collapse-root-cause.md) §4 的回访判据用 `node scripts/diagnose-tts-collapse.mjs --text "<回复原文>" --attempts 5` 当场定责；若同场连续出现多次 5 次无效重试且累计延迟超预算，再按既定触发条件评估方案 B。

## 3. CR-003 / CR-004 规格裁定（保持现状，无代码改动）

| 编号 | 裁定 | 依据与边界 |
| --- | --- | --- |
| CR-003 | **保持允许**彩排期修订正式策略 | `inbox_runtime.rs::apply_conversation_preferences` / `apply_gift_policy` 无 trial 守卫；`check-p3-trial-real.mjs` 明确依赖退出彩排后修订保持，改动会破坏已验证口径 |
| CR-004 | **保持不归还** | `commands/runtime.rs::preview_bridge_reply` + `danmaku_bridge::Bridge::take` 一次消费；避免语义服务恢复后重放 30 s 内过期弹幕；失败归还须单独立项 |

同步将 [P3 剩余评审项复核](2026-12-31-v61-p3-trial-review-closure.md) §1 表格中 CR-003 状态由「待规格确认」更新为「已裁定保持」，§5 移除该待决策项。CR-005 已由 `voice-check` 诊断追踪闭合，CR-006 代码级归因见 [CR-006 归因报告](2026-12-31-v61-p3-cr006-bridge-reopen-attribution.md)。

## 4. 门控与未变项

- `cargo clippy --offline --locked -p nai-workbench-engine --lib -- -D warnings`：0 警告；`node scripts/check-workbench-architecture.mjs`：通过（38 命令 / 历史面 490 路径）；`node scripts/check-acceptance-registry.mjs`：34 ACC `3 passed / 1 blocked / 30 pending`。
- 未改：生产判据与行为、命令面、权限表、proto、前端、操作员模型配置、旧根 `nai.db`、34 ACC 状态与 4 个活动实施包勾选。
- 残余待定：`ACC-V561-TTS-02` 待操作员试听 `target-windows/tmp/acc-tts02-run1/` 5 段 WAV；`ACC-V561-SETUP-01` 内存前提（6.24 GiB < 16 GiB）；30 项 ACC 与 4 个活动实施包待真实平台场次。
