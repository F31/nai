# ADR 0231：S2 收口——桌面存储使用改道 engine `shell_storage` 装配层门面，例外清单清零

- 日期：2027-01-01
- 状态：已采纳
- 关系：收口 [ADR 0227](0227-desktop-adapter-redline.md) 的例外清单；沿用 [ADR 0149](0149-v43-foundation-owner-and-delivery-gate.md) 的存储分层决策与 [ADR 0228](0228-voice-recorder-host-facade.md) 对 `nai_foundation_sqlite` 的深块评估

## 背景

例外清单最后 6 处为 `nai_foundation_sqlite` 的 import 行，分布在 6 个文件（chat/faq_catalog/video_library/visual_settings/voice_library/workbench），符号使用面 76 处，分三类：

1. **设置持久化**：`DataRoot`（持久化句柄）+ `WorkbenchSetting`（行模型）+ `persist_setting_state`/`setting_state`/`data_path`——桌面私有设置（LLM 目录、视觉设置、视频库、音色库、FAQ 目录、聊天会话）的读写。
2. **资产导入**：`AssetKind`、`ImportOptions`（visual_settings、workbench）。
3. **studio 端口装配**（仅 workbench.rs）：构造 `SqliteLibraryStore`/`SqliteSevenDomainMemoryStore`/`SqliteStoryStore` 注入 studio 端口 + `StoreError`。

ADR 0228 曾预判此块「需整套端口设计」。本轮先按先例尝试 host 门面（`persistence` 模块再导出两个适配器子模块），被架构守卫正确拦截：**host 是域 crate，`FORBIDDEN_DOMAIN_DEPS`（ADR 0149 分层决策）禁止域 crate 依赖 `nai-foundation-sqlite`/`rusqlite`**——这与 `nai-audio-cpal`/`nai-llm-openai` 不同（二者不在域禁令内，故 ADR 0228/0229 的 host 门面合法）。域 crate 保持无存储绑定有独立价值：studio 端口测试可用非 SQL 实现替换。

## 决策

1. **门面家在 engine 装配层而非 host 域层**：engine 新增 `shell_storage` 模块，`pub use nai_foundation_sqlite::{studio, workbench_store}` 原样再导出。依据 ADR 0149「apps/workbench-engine 负责装配」——engine 是装配层（已依赖 sqlite 并在 audition/llm_lane/foundation/probe 中使用），且桌面本就链接 engine 的 lib（`nai-workbench-engine` 依赖在案），零新增 crate、零守卫禁令改动。
2. **桌面替换**：6 文件 import 路径改 `nai_workbench_engine::shell_storage::…`，76 处符号使用零改动；桌面 `Cargo.toml` 移除 `nai-foundation-sqlite` 直连（本轮）与 `nai-llm-openai` 死声明（上轮代码引用已归零但 Cargo 声明漏摘）。
3. **例外清单清空**：`DESKTOP_ADAPTER_EXCEPTIONS = []`（10 文件 44 处 → 0）；禁令正则 5 条保留，桌面源码对五个底层 crate 的一切直连此后一律报错。红线测试改写为「清单清空冻结」形态：冻结断言 0 + 两个直连样例必须报错。
4. **完整 trait 端口化另行记账**：设置持久化/资产导入的端口抽象（`SettingStore` 等 trait + 非 SQL 替代实现）不在 S2 范围——S2 目标是依赖方向收口，不是存储层重写。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| host `persistence` 门面再导出（本轮首试，守卫拦截） | host 是域 crate，`FORBIDDEN_DOMAIN_DEPS`/ADR 0149 禁止域层绑存储实现；改禁令等于推翻分层决策且无足够理由 |
| 完整 trait 端口化（ADR 0228 预设） | 需为设置持久化、资产导入、workbench 设置枚举与路径解析设计整套端口并触 6 模块构造签名，属多轮存储层演进；S2 的依赖方向目标已由装配层门面达成 |
| 修改 `DESKTOP_FORBIDDEN_ADAPTER_CODE` 放行 sqlite | 红线是 S2 的验收本身，放行即放弃收口 |

## 后果

- 桌面源码对五个底层 crate 的直连**全部归零**，例外清单清零（S2 判据②达成）；桌面 `Cargo.toml` 不再声明任何底层适配器依赖。
- engine 增 `shell_storage` 模块（约 30 行，含 TypeId 同源自测）；桌面 6 文件行为（错误码、JSON 形状、持久化语义）零变化，桌面 79/0/6 逐字通过。
- `studio`/`workbench_store` 再导出意味着 engine 与适配器同生命周期演进；未来端口化时再导出点单处可改。
- 残余：S2 判据③（合并双 `Cargo.lock`）未做，另轮推进。
