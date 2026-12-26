# 项目工程档案：nai（V6.1 夜航工作台）

> 锻码师会话记忆载体，不参与 OpenSpec 校验与 `cargo xtask` 门控；项目执行基线仍以 `docs/design.md`、`AGENTS.md` 与 `tests/v561/registry.yaml` 为准。

## 1. 项目概况
- 一句话目标：在单操作员/单房间/单形象约束下，把 V5.6.1 纯语音直播演进为 V6.1 Harness 自主直播智能体与数字人平台。
- 当前阶段：③ 模块实现（P0/P1/P2 落地；P2 的 30 分钟真实连续纯语音场待操作员执行）。
- 最后更新时间：2026-12-26。

## 2. 技术栈与版本
- Rust 1.96.0（rustfmt/clippy，已确认）；Tauri 桌面壳 `apps/workbench-desktop` 为独立 workspace；`cargo xtask check --profile workbench` 为现行门控。
- Node 22.23.1、pnpm 8.15.0、Vite 7.1.9（构建输出已确认）；OpenSpec 校验走 `node_modules/@fission-ai/openspec/bin/openspec.js`。
- TTS：本机 audiocpp CosyVoice3（`http://127.0.0.1:8080/v1`），audiocpp / 模型版本待核实；渲染：独立 Python/PyTorch FlashHead Lite worker，版本待核实。
- 数据：`V561DataRoot`（单数据根 + SQLite settings 表 CAS），无新增迁移。

## 3. 架构决策记录（ADR）
| 编号 | 场景 → 决策 | 理由 / 代价 / 被否备选 / 状态 |
| --- | --- | --- |
| 0210 | V6.1 六入口与统一播放导演归属 → `implement-v61-night-studio` 仅定义跨阶段约束；每阶段独立实施包只写细化增量；无向前兼容 | 避免与 8 个在途 `v60-*` 一事两处定义；代价是包数量增加。被否：直接修改总规格并一次提交全部阶段（边界不清、无法逐包验证）。已接受 |
| P1 实施包 | `introduce-live-director` → 纯 `LiveDirector` 状态机 + 单调时钟 + 单一许可 + 五态回执；依赖倒置（宿主装配设备） | 可用虚拟时钟覆盖突发/让位/撤权；代价是宿主需显式申报许可与回执。被否：继续在 `narration_ready` 上加布尔条件（不可测、持续饥饿）。已接受 |
| P2 实施包 | `add-narrative-library` → 纯 `NarrativeLibrary` + `LibraryStore` trait + `workbench.narrative_library` CAS；正文归一化内容身份；仅 `Complete` 提交断点 | 同文多路径去重、授权可撤、崩溃后未知位置显式处置。被否：文件名去重 + 内存游标（换路径重复、重启丢失）。已接受 |

## 4. 模块清单与进度
| 模块 | 状态 | 说明 |
| --- | --- | --- |
| `implement-v61-night-studio` 总规格 | 进行中 | 15 需求 / 33 场景 / 22 任务，跨阶段约束 |
| `introduce-live-director` | 进行中 | 1.1/1.2/2.1 已勾；2.2 待 P3，2.3 待门控/CI |
| `add-narrative-library` | 进行中 | 1.1/1.2/2.1/2.2 已勾；3.1 待整条门控/CI |
| `v561_live_director.rs` | 已完成 | 单一许可、 epoch、连续互动保护、部分/未知回执 |
| `v561_narrative_library.rs` | 已完成 | 授权索引、去重、策略、轮次、断点、回滚；8 单测 |
| `ui/v561-voice.tsx` UI04 配置面 | 已完成 | 授权目录/重定位/策略/回滚/授权库开播 |
| 34 ACC / 真机 A–H | 未开始（2 passed / 1 blocked / 31 pending） | 等操作员同场点验，不以单测冒充 |

## 5. 接口约定
- `v561_narrative_library(request)` → `CatalogView`：`list / set-config / add-reference / remove-reference / relocate-reference / refresh / rollback / clear-unknown`；错误码 `NARRATIVE_*`；写入走 `compare_workbench_setting` CAS，拒绝未知 `schema_version`。
- `v561_live_begin_library()` → 选授权库下一段并设置 `pending_candidate`，由 `advance_narration` 申请导演许可后启动；`mark_pending` 仅在 `commit_grant` + 设备 `start` 成功后落盘。
- 断点语义：仅 `PlaybackState::Complete` 调用 `commit_sentence` 同时更新游标与播放历史；`Partial`/`Unknown`/`NARRATIVE_SOURCE_CHANGED` → `mark_unknown()` 并禁止自动续播，须显式 `clear-unknown`。
- 选择策略：`sequential`（按来源路径稳定排序）、`random_without_replacement`、`interest_weighted`（按条目权重加权无放回）；耗尽按 `on_exhaustion: rotate | end`。

## 6. 已知风险
- 整条 `cargo xtask check --profile workbench` 在本机停在 `nai-foundation-sqlite` symlink 测试 `os error 1314`（无特权），CI unix 分支通过；不放宽断言。
- 可用提交内存约 6.24 GiB 低于 FlashHead 独立加载约 18.45 GiB 峰值 ⇒ P7/P8 与 M0 验收受阻。
- 真机 A–H 与 P2 30 分钟连续纯语音依赖操作员同场评论/授权目录；run06/run07 曾因 600s 窗口内无精确评论空窗失败。
- 根与桌面 workspace 存在既存 rustfmt 差异与偶发 `LNK1104`（无 lock 报错，重试即过），属环境与历史债，未全量格式化。

## 7. 待办（与下次工程卡联动）
1. 按闭环顺序收口当前工作树：门控记录 → 用户明确「提交」后 commit+push → CI 观测 → 回填报告。
2. 操作员执行 P2 总规格 3.2（30 分钟无弹幕连续纯语音，核对选材序列/许可/回执/游标），通过后勾 `implement-v61-night-studio` 3.2 与 `add-narrative-library` 3.1 并归档。
3. 进入 P3 `orchestrate-live-interaction`：把自动社交与回复候选统一接入 `LiveDirector` 许可（补 `introduce-live-director` 2.2），依赖真实混合场证据。

## 约束锚（防漂移）
- 不切换 V5.6.1 执行基线、不改 34 ACC、无向前兼容、不新增云依赖或第二套内核；安全控制（静音/接管/结束）始终可抢占；仅 `Complete` 提交播放游标与历史。
