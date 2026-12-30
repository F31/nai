# Windows 桌面冒烟门控修复（2026-12-10）

## 结论

CI run `48561591322`（提交 `0d96e79`）首次跑过 step 12：**Ubuntu 平台全绿（success）**，
Windows 平台首次暴露下一个被短路掩盖的红点——step 16 `Windows independent desktop build and smoke`。

根因：本轮 V6 提交 `f78d855` 给 `apps/workbench-desktop/Cargo.toml` 加了 `autobins=false`
并只保留 `nai-v561-voice-workbench` 一个 bin，导致冒烟脚本找的 `nai-workbench-desktop.exe`
不再产出。该不一致此前一直被更早的门控红（先 database-writer、后 clippy）短路掩盖，
直到 step 12 转绿才暴露。

修复：给当前交付的 V6 桌面壳 `nai-v561-voice-workbench` 实现 `--smoke` 轻量初始化模式，
workflow step 16 指向新 bin，冒烟脚本改用新参数与新 ready 串。冒烟现在真正验证当前交付物。

## 1. CI 观测（完成态，约定三件齐）

- run `48561591322`，`head_sha=0d96e790...` 回读一致，`completed/failure`。
- 两次完成态读数（updated `14:28:38Z`）、`Cache-Control: no-cache`、唯一 head_sha 查询参数。
- 逐平台按名字核对步骤：

| 平台 | 结论 | 说明 |
|---|---|---|
| ubuntu-24.04 | **success** | 首次全绿 |
| windows-latest | failure | step 12 workbench **success**；step 16 失败；step 17 OpenSpec validation 被短路 skipped |

- step 12 转绿证实前两轮修复（database-writer 语义订正 + 4 处 clippy）生效。
- 日志下载 API 403（需 admin），annotations 只有 `exit code 1`，故按源码顺序本地复现定位。

## 2. step 16 逐步定位

step 16 两步：① `cargo build --manifest-path apps/workbench-desktop/Cargo.toml --locked`；
② `./scripts/test-workbench-desktop.ps1 -Desktop ... -Engine ... -Foundation ...`。

| 步骤 | 本地同参结果 | 判定 |
|---|---|---|
| ① 构建桌面壳 | rc=0（1m06s） | 通过；CI 全新环境无本机增量锁 warning，应同样通过 |
| ② 冒烟脚本 | 找不到 `nai-workbench-desktop.exe` ⇒ `RF01_BINARY_REQUIRED` | **真正红点** |

## 3. 根因链

| 事实 | 证据 |
|---|---|
| 当前只声明一个 bin | `apps/workbench-desktop/Cargo.toml`：`autobins=false` + `[[bin]] name="nai-v561-voice-workbench"` |
| 冒烟脚本找旧 bin | `.github/workflows/foundation.yml` step 16：`.../nai-workbench-desktop.exe` |
| 旧 bin 不再产出 | `autobins=false` 与显式新 bin 由 `f78d855` 引入；`nai-workbench-desktop.exe` 从此不再构建 |
| 旧壳协议无法直接移植 | `src/main.rs` 的 `--smoke`/`WORKBENCH_PREPARATION_READY` 靠前端 `frontend_ready` command 触发，但新前端 `v561-voice.tsx` 不调用它；新 bin 也不认 `NAI_WORKBENCH_TEST_ROOT`（那是旧 `main.rs` 逻辑） |
| 一直被掩盖 | `c486419`→`11e52d7` 旧 bin 自动编译、冒烟有效；`f78d855` 引入不一致时 CI 红在更早 step 12，从未跑到 step 16 |

定性：**本轮 `f78d855` 引入的真实回归**，非历史遗留；此前被更早门控红短路掩盖。

## 4. 修复（三处）

1. `apps/workbench-desktop/src/bin/v561_voice_workbench.rs`
   - 新增 `run_smoke(data_root)`：`V561DataRoot::open(临时根)` → 在 `cache/` 写 smoke-tts.json
     与 smoke-session.json → 读回校验 `tts_config` 字段。不碰 tauri、设备、模型、网络。
   - `main()` 增加 `--smoke [--data-root <path>]` 分支：成功打印
     `WORKBENCH_VOICE_SMOKE_READY: data_root=ok config=ok`，exit 0；失败 exit 1。
2. `scripts/test-workbench-desktop.ps1`
   - 启动参数改为 `--smoke --data-root <临时目录>`，保留 GUI 子系统（PE subsystem=2）检查；
   - 只要求交付的桌面 bin 存在（engine/foundation 不再是 V6 桌面壳依赖，参数保留兼容调用方）；
   - 期望串改为 V6 语义；finally 清理临时根目录。
3. `.github/workflows/foundation.yml` step 16：`nai-workbench-desktop.exe` →
   `nai-v561-voice-workbench.exe`。

冒烟现在验证的是当前交付 V6 壳的真实启动能力（二进制可启动 + 单数据根可初始化 + 默认配置可落地），
而非一个不再交付的旧壳、也非恒真断言。

## 5. 验证

| 检查 | 结果 |
|---|---|
| `cargo fmt --all --check` | 干净（rc=0） |
| `cargo build --manifest-path apps/workbench-desktop/Cargo.toml --locked` | rc=0 |
| 新 bin 直接 `--smoke --data-root <tmp>` | 输出精确串、exit 0，创建 `nai.db`/`config.json`/2 个配置 JSON |
| PE subsystem 检查 | =2，符合脚本断言 |
| 完整冒烟链（进程启动 + stdout 捕获 + 串匹配 + 退出码 + 临时目录清理） | 通过（本机 PS5.1 用等效 `Arguments` 方式；CI 用 PS7 的 `ArgumentList`） |
| `cargo clippy --manifest-path apps/workbench-desktop/Cargo.toml --bins -- -D warnings` | rc=0（唯一 warning 是本机增量锁 os error 5，非代码） |
| `git diff --check` | 干净（CRLF 为 Git 规范化提示，无实错误） |

本机无 PowerShell 7（仅 5.1），脚本里的 `IsPathFullyQualified`/`ArgumentList` 是 PS7 API；
CI 的 `shell: pwsh` 即 PS7，无此兼容问题。核心逻辑已用 PS5.1 等效方式验证。

## 6. 影响范围与后续

- 只改运行时启动路径 + 冒烟脚本 + workflow + 账本；不改任何业务功能、契约、34 ACC。
- step 16 转绿后，此前被短路的 step 17 OpenSpec validation 首次在 CI 运行，证实本轮修复的
  `TBD` Purpose 归档 spec（cf8b0fc）通过校验。

## 7. 本轮修复的 CI 完成态回填（e675eda）

- 提交 `e675eda41d6aa56ffd63161fe2bbca8b21cea4fc` 推送后触发 run `48571459191`，双平台
  `completed/success`。两次完成态读数（后台 `15:20:55Z`、复核读数）均为 success；唯一查询参数
  + `Cache-Control: no-cache`，40 位 `head_sha` 回读一致。窗口 `created_at=14:44:20Z` →
  `updated_at=15:19:39Z`，约 35.3 分钟。
- 逐平台按名字核对：Windows step 12/14/15/16/17/18 全 success，**step 16 冒烟修复在 CI 真实跑通**；
  Ubuntu step 12/17/18 success、Windows 专属步骤 skipped。
- 结论：本轮三个 CI 红点（database-writer 语义、clippy、step 16 冒烟）全部闭环，无遗留红点。
