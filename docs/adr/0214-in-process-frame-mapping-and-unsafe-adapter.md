# ADR 0214：数字人帧池由 Rust 直接读取（R1 第一刀）与唯一 `unsafe` 适配器边界

日期：2026-12-31　·　状态：Accepted（即日实施）
依据：[Rust 优先模块化重构规划](../architecture/rust-first-modular-refactor-plan.md) §5 R1、[ADR 0213](0213-rust-first-cleanup-and-port-inversion.md) §4、[V6.1 完整设计方案](../nai-V6.1-Harness自主直播智能体与数字人平台完整设计方案.md) §11.1

## 场景与上下文

数字人视频链的每一帧像素由 FlashHead 工作进程写入一块命名共享内存（`multiprocessing.shared_memory`）并发布 `mapping_name`。引擎侧此前通过 `scripts/avatar_mapping_reader.py` 这个 49 行子进程按 `(offset, size)` 协议把字节拷出来：引擎要 spawn 一个解释器、维护请求/应答通道与 1 s 超时、并在 `avatar/worker.rs::Config` 里固化 `mapping_reader` 路径与「脚本/可执行文件」形态校验。

这带来三类结构性问题：

1. **解释器进入 Rust 配置面**：`python: PathBuf` + `mapping_reader: PathBuf` 把「工作进程实现语言」和「帧读取方式」耦合进引擎配置；`copier_is_runnable` 注释记录了真实故障——生成配置曾指向 `{}` 占位文件，校验放行，首个绘图帧死于 `IO_FAILED`。
2. **每帧一次跨进程往返**：请求序列化、管道读写、线程唤醒与 1 s 超时轮询，全都落在实时像素路径上。
3. **策略与实现冲突**：`[workspace.lints.rust] unsafe_code = "forbid"` 让「直接打开命名映射」在引擎里写不出来，于是绕道子进程。绕过的方式把 FFI 换成了进程，但没有换掉对操作系统的依赖。

ADR 0213 §4 把 R1 整体排在 SETUP-01 之后，理由是「数字人真机不可得」。实际上 R1 拆分后有一段**不需要 GPU 与操作权限**就能完成并验证：帧读取本身。本 ADR 只落这一段，不触碰推理后端（R2）与 HMAC/protobuf 信封统一。

## 决策

### 1. 新增叶子适配器 `adapters/shared-memory`（`nai-shared-memory`）

- 对外只有 `View::open(name, bytes)` 与 `View::copy(offset, size)`：只读、带边界检查、失败分 `Unavailable` / `OutOfBounds`。名称必须是 ≤128 字节的 ASCII；`bytes` 为 0 或换算溢出直接拒绝。
- **Windows**：`OpenFileMappingW(FILE_MAP_READ | SECTION_QUERY)` → `NtQuerySection(SectionBasicInformation)` 读**真实节大小**并要求与声明值**完全相等**（与退役 copier 的 `len(memory.buf) != pool → fail` 同义）→ `MapViewOfFile(..., FILE_MAP_READ, 0, 0, len)`。实测 `MapViewOfFile` 会把视图按页向上取整并接受大于节的长度，所以节大小校验必须在映射前完成；`VirtualQuery` 只给页对齐区域、`OpenFileMappingW(FILE_MAP_READ)` 的句柄没有 `SECTION_QUERY`，两者都测过并否决（`NtQuerySection` 返回 `STATUS_ACCESS_DENIED`）。
- **POSIX**：读 `/dev/shm/<name>` 并要求文件长度与声明值相等，`pread` 按偏移取字节。
- 这是全仓**唯一**不继承 workspace lints 的 crate：`[lints] workspace = false` 在 Cargo 中写作「删去 `[lints]` 表」，因此 `adapters/shared-memory/Cargo.toml` 只写 `[lints.clippy] all = "warn"`。`unsafe` 全部收敛在 `platform` 模块（约 40 行），公开 API 是安全的；其余 crate 继续 `forbid`。
- 单测在 Windows 上真实创建命名映射并验证：字节按偏移读出、越界/0 长/偏移溢出被拒、声明大小比实际大或小都被拒、`NtQuerySection` 大小不符时映射被拆掉。

### 2. 引擎 `avatar/frames.rs` 改为进程内读映射

- 删除 `Reader` 子进程、`reader_command`、`runs_under_interpreter`、`copier_is_runnable`、`env_clear` 与 `mpsc` 往返、1 s 超时轮询；`Ingress` 持 `Option<View>`，每个 epoch 首次读帧时打开一次，之后只做带校验的拷贝。
- `Ingress::read(metadata, name, op)` 去掉 `binary`、`python` 两个参数；`validate`/`own`/`count` 与哈希、槽位、代际校验一字未改，`Operation::check()` 判据保留。
- 替换原 copier 形态测试为两条更贴近失效面的用例：`a_missing_pool_never_advances_the_ingress`（池不存在 → `IoFailed`、计数不前进）。

### 3. 配置与装配面同步收缩

- `avatar/worker.rs::Config` 删除 `mapping_reader` 字段，`validate()` 只再要求 `python` 与 `portrait` 是绝对文件路径；`Resident` 删除随之无用的 `mapping_reader` / `python` 字段。
- `schemas/config/avatar-worker.schema.json` 同步删除 `mapping_reader` 的 `required` 与 `properties`（`additionalProperties: false` 下这是唯一口径）。
- 桌面 `setup.rs` 不再写 `mapping_reader` 键、删除 `MAPPING_READER_MISSING` 前置检查；`visual_settings::workers_ready` 不再要求脚本存在。
- 删除 `scripts/avatar_mapping_reader.py`；`docs/examples/live-session/avatar.example.json` 与 `tests/contracts/avatar-worker-steps.test.mjs` 夹具同步去掉该键。
- 平台矩阵新增能力 `worker-frame-mapping`（windows / linux `supported`，macos `explicit-unavailable: not_ported_to_target_os`，ios / android `out-of-scope`），登记适配器两文件；`平台分支必须被能力登记` 判据保持成立。

## 理由

- 砍掉的是每帧一次 IPC 往返 + 解释器路径 + 一类配置故障源，收益在实时路径与装配复杂度两侧同时兑现。
- `unsafe` 总量从 0 变成约 40 行、且集中在单一叶子 crate 的单一模块，比让引擎持有 FFI 或长期维护一个只做 `memcpy` 的 Python 进程更容易审计。
- 这一段不需 GPU、不需数字人真机即可验证：Windows 命名映射的单测就是真实操作系统行为，不是模拟。

## 代价与后果

- 帧读取从「可能 `DeadlineExceeded` 的跨进程请求」变成同步内存拷贝：**读超时路径消失**，只剩 `Operation::check()` 的截止判据。进程内访问不会阻塞，这是收益，但 `frames.rs` 里不再存在 `DeadlineExceeded` 分支。
- 池大小校验依赖节大小精确相等：生产池恒为 `width × height × 4 × 3`（宽高为 32 的倍数）故恒页对齐；非页对齐的池会被拒绝，与退役 copier 的判定一致。
- 适配器不继承 workspace lints，新增 `unsafe` 不受 `forbid` 自动拦截；改它必须人工审。守卫可在后续把「除 `adapters/shared-memory` 外零 `unsafe`」写成判据。
- 端到端数字人场次仍未验证（SETUP-01 内存前提 blocked、本机无 GPU 运行条件），本轮证据只到 Windows 真实命名映射单测与引擎失败路径单测；不宣称已完成 R1 全量（HMAC/protobuf 信封、`BackendSpec`、Python 推理后端仍在后续）。

## 被否备选

| 备选 | 否决理由 |
|---|---|
| 用 Rust 重写 copier 成一个独立二进制 | 仍需 unsafe，却保留每帧 IPC 往返与配置里的可执行文件路径；只换语言不换结构 |
| 让 `frames.rs` 在引擎 crate 内直接写 FFI 并逐文件 `#[allow(unsafe_code)]` | 突破 crate 级 `forbid` 的口子落在引擎本体，后续任何 `unsafe` 都难以界定边界；且违反 workspace 策略的豁免面不可审计 |
| 改成管道/HTTP 传帧，彻底不碰共享内存 | 属 R2/S4 级协议改造，需同时改 Python worker 与帧契约，本轮无真机条件验证，属于不可验证改动 |
| 继续保留 Python copier，仅把路径校验改严 | 每帧 IPC 与解释器耦合不变，正是 R1 要消除的对象 |

## 附：证据

- 适配器单测：`cargo test --offline -p nai-shared-memory` → 2 passed（含真实命名映射读写与大小不符拒绝）。
- 引擎：`cargo test --offline -p nai-workbench-engine --lib avatar::` → 38 passed / 2 failed（`native_*` 两项需 `NAI_AVATAR_PYTHON`，与本次改动无关，CI 现场建 venv 覆盖）/ 3 ignored。
- 桌面：`--manifest-path apps/workbench-desktop/Cargo.toml --bins` → 77 passed / 0 failed / 6 ignored（基线不变）。
- 门控：架构守卫通过；34 ACC 3/1/30 不变；契约+平台 306/306；验收 96 pass / 3 skip；OpenSpec 207/0；文档链接通过；凭据扫描 3,988 文件 0 诊断；workspace 与桌面 clippy `-D warnings` 0。
