# 2026-12-26 同场纯语音点验 run07 实测记录

## 结论

**FAILED（非实现缺陷，唯一缺口：600s 窗口内没有操作员发出约定测试评论）。**
机器前置与采集链全部正常，执行器真实启动（非 `0 tests` 空跑）。`ACC-V561-TTS-01` 保持 `pending`，`v561-tts-audiocpp-backend` 不归档、不勾选 task。

## 前置核对（全部 PASS）

- 仓库：干净于 `1ee72ba`，与远端一致。
- TTS：`http://127.0.0.1:8080/health` → `ok/cuda/models:1`，systemd 使用正式目录 `/opt/audiocpp/bin/audiocpp_server`（PID 226）。
- danmaku：`E:/projects/danmaku/logs/.event_port` = `8796`，端口在监听；`node scripts/check-real-device-readiness.mjs --seconds 10 --root <隔离根>` 输出 `RESULT: READY`（10s 内 53 行 / 53 JSON / 53 条含 `platform` 的 v1 信封）；带 `--root` 门禁打印的 `--exact` 命令使用全名 `v561_same_room_acceptance::real_same_room_voice_receipt_and_stop`。
- 隔离数据根：`E:/projects/nai/target-windows/v60-same-room-acceptance-run07` 预创建，`config.json` / `session.json` / `tts.json` / `nai.db` 正常生成；`logs/danmaku-bridge.log` 记录 `connected port 8796`。

## 本轮处理的环境问题（不改代码）

1. **`tauri::generate_context!` 找不到 `frontendDist`**：`target-windows/v561-voice-ui`（12-21 构建）在 12-23 之后消失，导致编译报 `The frontendDist configuration is set to "../../../target-windows/v561-voice-ui" but this path doesn't exist`。用 `node scripts/build-v561-voice.mjs` 重建（4.31s）后恢复；`target-windows/build`、`tool-cache`、`flashhead-venv` 均完好，未执行 `cargo clean`。
2. **并行 rustc 崩溃**：首次 `cargo test` 在多 crate 上报 `0xc0000409 STATUS_STACK_BUFFER_OVERRUN`（Windows 可用提交内存不足），改用 `-j 1` 单作业编译成功（不改断言、不降指纹），得到 `deps/nai_v561_voice_workbench-2669dbcb3ae0bbb8.exe`。

## 执行与证据

直接运行已编译测试二进制（工作目录 `apps/workbench-desktop`，`NAI_SAME_ROOM_ROOT` 指向隔离根）：

```text
running 1 test
{"ms":0,"phase":1,"result":null,"stage":"waiting_for_operator_comment"}
```

确认执行器真实进入 phase1 等待（不是 `--exact` 短名导致的 `0 tests` 静默空跑）。600s 后：

```text
panicked at src\bin\v561_same_room_acceptance.rs:47:13: did not observe the authorized test comment
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 95 filtered out; finished in 600.10s
```

失败后只读采样事件流 15s：15 行 / 3 条 `Chat`，两条精确文案命中数均为 `0`，关键词（`纯语音` / `完播` / `停止` / `测试`）命中数均为 `0`（不输出观众原文）。由此区分「采集断流」与「未发测试评论」：采集链正常，窗口内确实没有约定评论，与 12-08 run06 缺口同构。

## 复跑条件

保持房间开播、8796 事件流活跃、8080 TTS 在线；操作员就位后运行带 `--root` 的只读门禁，输出 `RESULT: READY` 并确认执行器打印 `running 1 test` 与 `waiting_for_operator_comment` 后，依次在房间发出：

1. `请做一次纯语音完播测试`（等完播回执）
2. `请做一次纯语音中途停止测试`（设备有样本后自动 Stop，断言 `SOFTWARE_STOPPED`）

两阶段证据齐全后才可升级 `ACC-V561-TTS-01` 并归档对应 change。本记录不修改任何 change / task / ACC 状态。
