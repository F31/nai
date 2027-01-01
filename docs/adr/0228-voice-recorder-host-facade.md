# ADR 0228：S2 第一块摘除——语音录制门面进 host，桌面不再直连 cpal

- 日期：2027-01-01
- 状态：已采纳
- 关系：执行 [ADR 0227](0227-desktop-adapter-redline.md) 例外清单的第一块摘除；沿用 [ADR 0213](0213-rust-first-cleanup-and-port-inversion.md) 的依赖方向 `desktop → composer/host/studio`

## 背景

ADR 0227 把桌面五 crate 直连冻结为 10 文件 44 处。摘除顺序评估时发现原设想的「最小块」`nai_foundation_sqlite`（6 处字面引用）实为**最深耦合**：桌面把 `DataRoot` 作为持久化句柄穿透 chat/faq_catalog/video_library/visual_settings/voice_library/workbench 六个模块，并在装配点直接构造 `SqliteLibraryStore`/`SqliteSevenDomainMemoryStore`/`SqliteStoryStore` 注入 studio 端口，另用 `persist_setting_state`/`setting_state`/`data_path` 与 `AssetKind`/`ImportOptions`/`StoreError`/`WorkbenchSetting`——真正的端口化需要为设置持久化、资产导入、workbench 设置枚举与路径解析设计整套端口，属多轮工程，不是第一块。

真正的最小块是 `nai_audio_cpal`（3 处）：桌面只用「枚举默认输入设备 → 开始录制 → 停止取 WAV/时长/溢出标志」。这是 shell 服务而非有多个实现竞争的领域端口——为它设 trait 属于无收益的间接层。

## 决策

1. **host 新增 `voice_recorder` 门面**：`start_default() -> Recorder`（枚举默认输入设备并启动录制）、`Recorder::{overflowed, stop}`、`stop() -> Clip { wav_bytes, duration_ms }`（host 自有数据形状，不向桌面再导出适配器类型）。错误沿用命令面既有代码 `VOICE_RECORD_UNAVAILABLE` / `VOICE_RECORD_TOO_SHORT`（`Result<_, &'static str>`，桌面逐字转发）——命令面、JSON 形状、错误码、行为（含 `Recorder` 丢弃即停流的语义）全部不变。
2. **桌面侧替换**：`commands/runtime.rs` 的 Start/Stop 分支改调 `nai_workbench_host::voice_recorder`；`workbench.rs` 的状态字段改为 `Mutex<Option<nai_workbench_host::voice_recorder::Recorder>>`；桌面 `Cargo.toml` 移除 `nai-audio-cpal` 直连依赖（经 host 的传递依赖由 lock 自然保留）。
3. **依赖方向核验**：host 的域 crate 禁令（`FORBIDDEN_DOMAIN_DEPS`：tauri/rusqlite/nai-foundation-sqlite/nai-workbench-desktop）不含 `nai-audio-cpal`，host → audio-cpal 不违反既有守卫；桌面源码自此零 `nai_audio_cpal`。
4. **例外清单收紧**：`commands/runtime.rs` 摘出 `DESKTOP_ADAPTER_EXCEPTIONS`（10 → 9 文件，44 → 41 处引用）；红线测试的冻结值同步改 9。
5. **`nai_foundation_sqlite` 重排**：从「第一块」改为「单独记账的深块」，后续按端口设计分轮推进（见本轮报告的分析）。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| 为录制设 studio 端口 trait + host 实现 | 只有一个消费者与一个实现；trait 间接层无收益，门面 + host 自有 `Clip` 已切断桌面对适配器类型的可见性 |
| 桌面继续持有适配器类型、守卫对装配点开洞 | 与 S2「桌面零直连」的判据相反；装配点收敛到 host 是 ADR 0213 的既定方向 |
| 先摘 `nai_foundation_sqlite`（原设想第一块） | 字面 6 处但实为最深持久化门面 + 装配注入点，无法在一轮内安全完成 |

## 后果

- 桌面源码对 `nai_audio_cpal` 归零；例外清单 9 文件 41 处（`nai_llm_openai` 35 / `nai_foundation_sqlite` 6）。
- 语音录制的真机行为（设备枚举、60 s 上限、16 kHz WAV、溢出标志）不变，命令面不变；本机无声卡，真机听感仍属未验证项。
- host 增加 `nai-audio-cpal` 依赖与 33 行门面模块；根/桌面两份 lock 同步。
