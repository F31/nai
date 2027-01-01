# ADR 0227：S2 桌面适配器直连红线——例外清单冻结只减不增

- 日期：2027-01-01
- 状态：已采纳
- 关系：落地 [ADR 0213](0213-rust-first-cleanup-and-port-inversion.md) 的 S2「桌面去 5 个底层 crate 直连」与「先固化端口与守卫红线，再逐块迁移」的绞杀者顺序

## 背景

S2 依赖倒置收口的退出判据有三条：`nai-studio` 零 `nai_workbench_host` 引用、桌面去 5 个底层 crate 直连、单 `Cargo.lock`。现状核查（2027-01-01，`main` @ `100cbca`）：

| 判据 | 现状 |
|---|---|
| studio 零 host | **已达成且有红线**：`crates/nai-studio` 源码与 `Cargo.toml` 均无 `nai_workbench_host`；守卫 `FORBIDDEN_STUDIO_HOST_DEP/CODE`（ADR 0213）已把该边界钉死 |
| 桌面五 crate 直连 | **未收口**：`apps/workbench-desktop/src` 现存 10 个文件 44 处直连——`nai_llm_openai` 35 处（FAQ 语义检索、TTS 设置、setup 的 cosyvoice 配置、voice_library 的 audiocpp 健康/音色）、`nai_foundation_sqlite` 6 处（`workbench_store::{DataRoot, WorkbenchSetting}` 类型导入）、`nai_audio_cpal` 3 处（麦克风枚举/录制/`Recorder` 状态字段）；`nai_avatar_2d` 与 `nai_plugin_sdk` 已随退役批次删除（0 处） |
| 单 `Cargo.lock` | 未收口：桌面仍是独立 workspace + 双 lock，单独记账 |

依赖方向按 ADR 0213 收敛为 `desktop → composer/host/studio`；`nai-workbench-host` 自身只依赖 contracts/studio，不是这 44 处直连的封装点——真正收口需要为 FAQ 语义、TTS 设置、workbench 存储、麦克风录制各设计端口并由适配器实现，属逐块迁移。

## 决策

按绞杀者模式先固化红线，再逐块迁移：

1. **桌面适配器直连红线**：守卫新增 `DESKTOP_FORBIDDEN_ADAPTER_CODE`（`nai_audio_cpal` / `nai_llm_openai` / `nai_foundation_sqlite` / `nai_avatar_2d` / `nai_plugin_sdk` 五个标识符正则，剥注释后匹配）与 `desktopAdapterErrors`，扫描 `apps/workbench-desktop/src/**/*.rs`；例外文件之外出现任一引用即失败。
2. **例外清单只减不增**：现存 10 个违规文件进入 `DESKTOP_ADAPTER_EXCEPTIONS` 显式冻结；守卫对例外文件做「热度自检」——例外文件不再含违规引用时直接报错要求摘除，防止清单腐化；摘除必须随迁移显式改守卫。
3. **红线测试镜像**：`tests/acceptance/workbench-architecture.test.cjs` 新增三条——非例外文件违规报错、注释不触发；失效例外必须摘除、在册例外放行、清单与禁令规模冻结（10/5）；真实仓库桌面源码在例外清单内零额外违规。
4. **不本轮收口 44 处直连**：端口设计（FAQ 语义、TTS 设置、workbench 存储、麦克风录制各自的家——composer 端口 + host/适配器实现）逐块另行推进，每摘一个文件清单减一。
5. **单 lock 合并不在本轮**：桌面独立 workspace 转 workspace 成员是独立的重依赖图合并，单独记账推进。

## 后果

- 桌面壳的适配器直连面被冻结在当前 44 处：新代码不可能再增加直连，收口进度由清单长度单调度量。
- 44 处直连仍是**现状违例**，S2 桌面判据未完成；本轮只完成「守卫红线 + 库存冻结」这一步，不宣称收口。
- 后续每轮可独立摘除一个文件（如先 `nai_foundation_sqlite` 的 6 处类型导入，或 `nai_audio_cpal` 的 3 处），清单与红线测试同步收紧。
