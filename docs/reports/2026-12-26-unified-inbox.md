# 统一控制台与真实弹幕收件

Windows 本机日期 2026-12-26。使用 Rust 1.96.0、Node 22.23.1、pnpm 8.15.0。前端类型检查、Vite、单作业离线开发构建成功。target-windows/build/debug/nai-v561-voice-workbench.exe 共 34290688 字节，隔离目录 --smoke 退出码 0。桌面串行回归 91 通过，6 忽略。日志位于 target-windows/tmp/unified-1226.log、desktop-1226.log 和 inbox-1226.log。

原有 danmaku 在 8796 监听，抖音采集器在 1089 监听。独立 12 秒只读抽样收到 v1 评论 14、进房 17、点赞 4、关注 1。新增显式忽略测试 real_desktop_passive_inbox，通过桌面 Start、Status、Stop 和临时数据库验证直连状态、序列化列表正文与关闭接收。单独运行通过，0.30 秒，列表 2 条，均为评论。未保存观众正文，未核验屏幕实际渲染。

WSL 中途退出，重启现有 Ubuntu 实例后 audiocpp-cosyvoice3.service active，Windows 8080 health 返回 ok 和 cuda。最后采样可用物理内存约 3.18 GiB、可用提交空间约 6.24 GiB，低于此前独立加载测得的 3.95 GiB 工作集和 18.45 GiB 提交峰值。未终止用户程序。未调用 LLM 或合成语音，未推流。真实评论到音画插播、恢复讲解及长时稳定性仍待测。34 ACC 状态未变。
