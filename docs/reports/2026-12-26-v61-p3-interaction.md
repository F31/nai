# 2026-12-26 V6.1 P3 互动候选统一许可与回执归位

## 1. 范围与架构决策

实施包 `orchestrate-live-interaction` 对应总规格 P3 与 [ADR 0210](../adr/0210-v61-night-studio-director.md)，只写细化增量；[V6.1 总规格](../../openspec/changes/implement-v61-night-studio/tasks.md) 的跨阶段约束不变。

- **唯一出声闸门**：`advance_auto_social`、`dispatch_review`、`advance_smart_review` 的所有候选最终都汇聚到 `review_live_comment` 的 `LiveInboxAction::Confirm` 分支。许可申请落在该唯一出声点（纯语音与数字人avatar两分支均覆盖），避免在三个调用点重复实现仲裁。
- **依赖倒置与职责切分**：新增 `director_request` / `request_director_permit` 两个纯仲裁辅助，仅读 `LiveDirector` 策略与 epoch；桥层筛选、礼物结算去重、欢迎/回复冷却、规则守门与 `AutomaticReplyTicket` 保持唯一落点。导演只裁决单一播放许可、主线保护、静音/接管/终止与撤权。
- **失败语义**：导演拒绝统一映射 `"BUSY"`，使 `dispatch_review` 保留候选而非误标 `needs_human`；`voice.start` / `controller.reviewed_reply` 成功后才 `commit_grant`，失败不留幻影许可。
- **回执归位**：`settle_director` 返回 `Option<PlaybackState>`；`settle_voice` 仅在 `receipt.completed && director_state == Some(PlaybackState::Complete)` 时记入 `answered` 类处置与 `recent_chat`，`Partial`/`Unknown`/样本不足一律记 `playback_stopped` 或 `playback_failed`，禁止自动续播。修复 `Complete` 但样本不一致时 `program_receipt` 曾仍记 `Complete` 的问题，降级为 `Partial`。
- **顺带清理**：`v561_narrative_library.rs` 一处测试内 `to_owned` 冗余，使 `clippy --tests -- -D warnings` 也全绿。

## 2. 真实验证读数

| 检查 | 结果 |
| --- | --- |
| `cargo clippy --offline -j 1 --bin nai-v561-voice-workbench -- -D warnings` | 通过 |
| `cargo clippy --offline -j 1 --bin nai-v561-voice-workbench --tests -- -D warnings` | 通过 |
| 桌面工作台串行测试 | **112 passed / 0 failed / 6 ignored**（原 107 + P3 新增 5） |
| `cargo build --offline -j 1 --bin nai-v561-voice-workbench` + `--smoke --data-root <隔离根>` | 构建通过；`WORKBENCH_VOICE_SMOKE_READY: data_root=ok config=ok`，退出码 0 |
| `cargo xtask schema --check` | 无漂移（35 capabilities / 327 protobuf messages） |
| `cargo xtask check --secrets` | 3970 文件通过，0 诊断产物 |
| `openspec validate --all --strict --no-interactive` | **200 passed / 0 failed**（新增 `orchestrate-live-interaction`） |
| `node scripts/check-v561-registry.mjs` | 34 ACC：2 passed / 1 blocked / 31 pending，未改动 |
| `git diff --check` 与本轮新增代码 rustfmt | CLEAN；P3 新增模块与测试块 fmt-clean |

## 3. 新增单测（虚拟时钟 / 纯宿主状态）

1. `social_and_reply_contend_for_one_permit_and_mainline_yields_to_nothing`：自动社交与回复同一播放边界争用仅一个许可；主线可播时 `AutoSocial(has_mainline=true)` 让位，主线仍可取得许可。
2. `protection_window_blocks_interaction_requests_from_host_helper`：三次互动进入 30 秒保护后，宿主 helper 的 `Reply` / `AutoSocial` 均返回 `"BUSY"`，`Narration` 可推进。
3. `revocation_and_stale_epoch_block_late_receipts_and_reuse`：静音撤权后迟到回执 `StaleReceipt`，旧 epoch `StaleEpoch`，新 epoch 可恢复出声。
4. `missing_voice_under_active_permit_marks_unknown_and_blocks_resumption`：许可存在而 voice 丢失时 `settle_director` 返回 `Unknown`、置 `unknown_position`，后续申请 `"BUSY"` 且迟到回执被拒。
5. `sentence_boundary_reply_complete_then_mainline_resumes_at_exact_position`：句末插播 `Complete`（4800 采样）后主线以准确位置（9600 采样）续播。

## 4. 未闭环与边界

- `orchestrate-live-interaction` 已勾 1.1/1.2/2.1；**2.2（获准本机 30 分钟真实混合场）未勾，实施包保持活动、未归档**。真实评论→句末插播→设备 `Complete`→准确归位→停止与复盘的现场证据仍需操作员同场执行，不以虚拟时钟单测或桩冒充。
- `introduce-live-director` 2.2 的代码接线已由本包完成，但其「真实混合场证据」前提尚未满足，保持未勾；2.3 归档同理。
- 本机 `cargo xtask check --profile workbench` 仍停在 symlink `os error 1314`（无特权、CI unix 分支已通过），断言未放宽。

## 5. 提交与 CI 完成态回填

- 提交 `f1d4f0cb521491a29ac56a0de353302fff0401bd`（`feat(v61): unify live interaction permit and playback receipt`，8 文件 / +425 −26）已推送 `c7e2895..f1d4f0c HEAD -> main`。
- CI run `51924796678`：唯一查询参数 `cb=<纳秒>` + `Cache-Control: no-cache`，40 位 `head_sha=f1d4f0cb521491a29ac56a0de353302fff0401bd` 与推送 SHA 一致；触发确认 1 次（`queued`/`in_progress`）、完成态 2 次（09:26:25Z 与 09:26:51Z 均 `completed/success`），观测窗口 30.4 分钟（08:56:25Z→09:26:51Z），作业终态 `completed/success`。
- 双平台按名字核对全部 22 步：`foundation (ubuntu-24.04)` 08:56:28Z→09:05:19Z、`foundation (windows-latest)` 08:56:29Z→09:24:12Z；Windows step 12「Workbench engineering scope」、14「Windows native engine and host」、15「Build V5.6.1 voice desktop frontend」、16「Windows independent desktop build and smoke」、17「OpenSpec validation」、18「Scan repository and diagnostics」全绿；Ubuntu step 12/13/17/18 与三个平台专属 skipped 步符合预期。
- 34 ACC 仍 2 passed / 1 blocked / 31 pending；实施包未归档，真机证据缺口不变。
