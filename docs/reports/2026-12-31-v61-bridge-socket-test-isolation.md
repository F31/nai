# 2026-12-31 V6.1 订阅桥 socket 测试串口隔离：消除并行偶发 `review_expired` 式假失败

本轮处理 [CR-006 归因报告](2026-12-31-v61-p3-cr006-bridge-reopen-attribution.md) §3 如实记录的既有测试稳定性债：`danmaku_bridge::subscription_reconnect_revokes_stale_candidates` 在 `cargo test -p nai-studio --lib` 默认并行下偶发失败，而串行（`--test-threads=1`，即 `cargo xtask check --profile workbench` 的调用方式）稳定通过。按「先测量再下结论」完成取证与隔离修复，**未改任何生产重连/扫描逻辑，未改命令面、权限表、契约、前端与 34 ACC**。

## 1. 定量取证

- 复现条件：`cargo test --offline --locked -p nai-studio --lib`（默认多线程），并行约每 5 次出现 1 次失败；单独运行该测试 20/20 通过。
- 失败断言位于等待重连后新评论进入复核的 5 s 循环。为定位而给断言补充状态快照后，首次复现读到：
  - `status=Some((true, 1, Some(...), Some(50329)))`（已重连、代次 1）
  - `stats=StreamStats { lines: 1, parsed: 1, connects: 2, parse_errors: 0, ... }`
  - `recent=Ok([(383, "received")])`（仅保留旧评论）
- 解读：`connects=2` 说明本测试桥已接受第二次连接，但 `lines=1` 说明测试写入 `second` 的 `chat-new` 从未到达本测试桥——被另一个并行测试的桥连接消耗了 `TcpListener::accept()`。

## 2. 根因：测试级 loopback 端口互相串扰

`crates/nai-studio/src/danmaku_bridge/mod.rs` 中 `PORT_WINDOW = 11`，`scan_subscription` 会按 `base..base+11` 逐端口探测。并行运行时：

1. `scan_subscription_rejects_impostor_and_adopts_shifted_port` 以 `TcpListener::bind((LOCALHOST, 0))` 取得临时端口 `base`，其 `Bridge::scan_subscription(base, ...)` 扫描 `[base, base+11]`；
2. 其他 socket 测试同样以 `bind(..., 0)` 取临时端口，落到该 11 端口窗口内的概率随并行度上升；
3. 扫描线程连上旁观测试的 `TcpListener`，旁观测试 `accept()` 拿到的是扫描连接而非自己桥的重连连接；于是旁观测试向 `second` 写入的评论进了错误的 socket，本测试桥 `stats.lines` 始终为 1，5 s 后超时。
4. 此外该 impostor 测试用 `std::thread::spawn` 起了永久 `accept()` 循环且从不停止，线程与监听套接字泄漏到后续测试，进一步放大串扰。

## 3. 修复（仅测试代码）

| 改动 | 位置 | 作用 |
| --- | --- | --- |
| `static SOCKET_TEST_LOCK: Mutex<()>` + `socket_test_guard()` | `crates/nai-studio/src/danmaku_bridge/mod.rs`（`#[cfg(test)]`） | 9 个绑定 loopback 临时端口并启动桥线程的测试各在入口持锁，消除跨测试端口窗口重叠；中毒锁自动 `into_inner()`，避免单个 panic 连坐后续测试 |
| impostor 线程有界化 | `scan_subscription_rejects_impostor_and_adopts_shifted_port` | `set_nonblocking(true)` + `AtomicBool` 停止位 + `WouldBlock` 时 20 ms 退避；断言后置停并 `join()`，不再遗留监听线程 |
| `StreamStats` 派生 `Debug`、断言附状态快照 | 同上文件 | 若复发可直接读出 `status/stats/recent`，无需再次插桩 |

生产侧 `run_subscription`、`adopt_stream`、`PORT_WINDOW` 与 `start_with` 均未改动。

## 4. 验证读数

| 检查 | 结果 |
| --- | --- |
| 修复前并行复跑 | 约每 5 次 1 次 `subscription_reconnect_revokes_stale_candidates` 失败（快照 `lines=1, connects=2`） |
| 修复后并行复跑 12 次（默认线程数） | **12/12 全绿**，每次 `112 passed / 0 failed` |
| 单独复跑 20 次（修复前） | 20/20 通过，证明仅在并行端口串扰下暴露 |
| `cargo clippy -p nai-studio --lib --tests -- -D warnings` | 0 警告 |
| `rustfmt --edition 2021 --check` | 通过（CRLF 行尾保持一致） |
| CI `fa0b7bf` / run `52893463754` | **Success**（总时长 33m 17s）；`d020e1d` 的 Windows 单点失败未复现 |
| CI `c5fe31e` / run `52914382063` | **Success**（总时长 22m 51s，双平台完整门控通过） |
| 本机 `cargo xtask check --profile workbench` | 止于未改动的 `adapters/storage-sqlite/src/workbench_store.rs::rejects_symlink_escape_when_parent_exists`：`Os { code: 1314, kind: Uncategorized, message: "客户端没有所需的特权。" }`（本机账户无 `SeCreateSymbolicLinkPrivilege`）；CI Windows runner 同测试通过，按环境权限限制如实记录，不归因于本轮改动 |

## 5. 边界与后续

- 本轮属于技术债分级中的**利息债**（并行开发每次都可能踩到假失败），仅修测试隔离；不触及 34 ACC（保持 `3 passed / 1 blocked / 30 pending`）。
- 其余待定不变：CR-003/004 规格裁定；`ACC-V561-TTS-02` 待操作员试听 5 段 WAV；短句 TTS 方案 A（策略最小输出字数）待裁定；30 项 ACC 与活动实施包待真实平台场次；`SETUP-01` 内存前提。
