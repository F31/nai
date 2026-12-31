# V6.1 R1 第一刀：数字人帧池改由 Rust 直接读取

日期：2026-12-31　·　范围：`adapters/shared-memory`（新增）、`apps/workbench-engine/src/avatar/{frames,worker,stream}.rs`、`speech/prepared_asset.rs`、桌面 `setup.rs` / `visual_settings`、`schemas/config/avatar-worker.schema.json`、平台矩阵、示例与契约夹具
决策记录：[ADR 0214](../adr/0214-in-process-frame-mapping-and-unsafe-adapter.md)

## 1. 改了什么

| 面 | 之前 | 之后 |
|---|---|---|
| 帧读取 | 子进程 `scripts/avatar_mapping_reader.py`，stdin/stdout 16 字节请求头 + 原始字节，1 s 超时轮询 | `Ingress` 持 `nai_shared_memory::View`，每 epoch 首次读帧时打开一次命名映射，之后直接按偏移拷贝 |
| 引擎配置 | `python: PathBuf` **+** `mapping_reader: PathBuf`（还要求"脚本或 exe"两种形态） | 只剩 `python`（工作进程仍在 R2 范围内）；`mapping_reader` 字段与形态校验全部删除 |
| 桌面装配 | `setup.rs` 写 `mapping_reader` 并对缺失报 `MAPPING_READER_MISSING`；`visual_settings::workers_ready` 检查脚本存在 | 二者同步去掉该键与检查 |
| 契约 | `avatar-worker.schema.json` `required` 含 `mapping_reader` | 字段从 `required` 与 `properties` 同时移除（`additionalProperties:false` 下是唯一口径） |
| 平台矩阵 | 无该能力的登记 | 新增 `worker-frame-mapping`（windows/linux `supported`、macos `explicit-unavailable: not_ported_to_target_os`、ios/android `out-of-scope`） |
| 安全边界 | `unsafe_code = "forbid"` 下靠在引擎外写 Python 躲开 FFI | 新增 `adapters/shared-memory`，全仓唯一不继承 workspace lints 的叶子适配器；`unsafe` 只在 `platform` 模块约 40 行，公开 API 为安全函数 |

## 2. 关键实现事实（实测，不是推测）

- **句柄权限**：`OpenFileMappingW(FILE_MAP_READ)` 拿到的句柄没有 `SECTION_QUERY`，`NtQuerySection` 返回 `0xC0000022`。加 `SECTION_QUERY`（`0x0001`，与 `FILE_MAP_COPY` 同位）后 `NtQuerySection` 成功返回节大小。
- **视图按页取整**：`MapViewOfFile(handle, FILE_MAP_READ, 0, 0, len)` 对 `len = 节大小 + 1` 仍成功，*视图被向上取整*——所以"用映射长度校验声明池大小"这条路不成立；必须在映射前用 `NtQuerySection` 比对**节大小 == 声明字节数**，与退役 copier 的 `len(memory.buf) != pool` 同义。
- **`VirtualQuery` 不可用**：返回的是页对齐的区域大小，无法区分真实节大小（测试中直接返回 0，一并放弃）。
- **POSIX**：读 `/dev/shm/<name>` 并要求长度精确相等；`pread` 按偏移取字节。
- **名称约束**：`View::open` 只接受 ≤128 字节 ASCII 名称，与引擎 `validate` 对 `mapping_name` 的既有约束一致。

## 3. 证据

| 项 | 读数 |
|---|---|
| `cargo test --offline -p nai-shared-memory` | **2 passed**（含 Windows 真实命名映射：按偏移读出、越界/0 长/溢出被拒、大小不符两向被拒、节大小不符时映射被拆除） |
| 引擎 `avatar::` 单测 | 38 passed / 2 failed / 3 ignored —— 两项 `native_*` 需 `NAI_AVATAR_PYTHON`，删缓存后本地未设（CI 现场建 venv），与本次改动无关 |
| 桌面 `--bins` | **77 passed / 0 failed / 6 ignored**（基线不变） |
| 架构守卫 | 通过（38 命令 / 490 历史路径）+ 自测 14/14 |
| 34 ACC | **3 passed / 1 blocked / 30 pending**（未改） |
| 契约 + 平台矩阵 | **306/306**（含新增能力与 schema 收敛） |
| 验收脚本 | 96 pass / 0 fail / 3 skip（跨语言解释器未设） |
| OpenSpec / 文档链接 / 凭据扫描 | 207/0 · 通过 · 3,988 文件 0 诊断 |
| clippy | workspace `-D warnings` 0；桌面 0 |
| xtask 依赖分层 | `deps` 通过（新适配器按 `adapters/` 自动归 `adapter` 层，无需改 `deps.rs`） |

**未验证**（不宣称）：数字人端到端场次（需 GPU 与 `ACC-V561-SETUP-01` 内存前提）。本轮证据止于操作系统级单测与编译/门控，未跑 `p3-*` 真机脚本。

## 4. 本轮未做（R1 其余与后续阶段）

- R1 余项：HMAC 签名信封统一到 Rust、`BackendSpec::{NativeRust, IsolatedWorker}` 取代 `python: PathBuf`、停用 `packages/contracts-python` 的 `_pb2.py`。
- S1：`nai-composer` 抽取（桌面 11,959 行中 `inbox_runtime.rs` 2,616 行、`workbench.rs` 1,276 行业务与 37 个命令体）。本轮核对了耦合面：`inbox_runtime.rs` 只直接触碰 `Live` 的 4 个字段（`controller` 7 处、`data` 12 处、`live_inbox` 14 处、`trial` 6 处）+ 11 个主入口符号，抽出路径可行；`#[tauri::command]` 共 38 个（37 在 `workbench.rs`，1 在 `inbox_runtime.rs`），命令体本身承载业务、需在同一批次改造成转发。
- 守卫补强：可把「除 `adapters/shared-memory` 外全仓零 `unsafe`」写成静态判据（当前靠 lints 继承关系，未加显式扫描）。
