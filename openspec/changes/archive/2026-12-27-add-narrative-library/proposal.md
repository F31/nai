# add-narrative-library

## Why

当前 `begin_audio_live` 只接受一次性手输文本，`Narration` 在内存里按句循环，既无授权范围，也无内容身份、播放历史、轮次与断点。按 [ADR 0210](../../../../docs/adr/0210-v61-night-studio-director.md) 与 [V6.1 §16 P2](../../../../docs/nai-V6.1-Harness自主直播智能体与数字人平台完整设计方案.md)，先交付 P2 的授权内容库与最小断点，使 30 分钟纯语音故事电台具备可追溯选材与崩溃后安全处置，而不引入新平台、创作或视频模型依赖。

## What Changes

- 新增纯 Rust 内容库模块：递归索引授权 TXT/Markdown 目录，归一化稳定内容身份，同文多路径去重，绑定版本、授权有效期、权重与播放历史。
- 提供顺序、随机无放回、兴趣加权三种选择策略；一轮耗尽后按显式策略换轮或有界收尾。
- 建立最小断点：选材与已播仅由设备 `Complete` 回执提交；部分与未知位置禁止自动续播；源失效、撤权或版本变化即撤销候选并改选有效来源。
- 宿主增加内容库命令与配置闭环，保留原手输文本入口和 34 ACC 不变；状态采用单数据根设置 CAS，支持显式回滚且保留历史事实。

## Capabilities

### New Capabilities
- narrative-library — 授权内容索引、去重选材、轮次耗尽与最小断点

## Impact

仅改 `adapters/storage-sqlite` 的设置枚举、`apps/workbench-desktop` 的 Rust 宿主与 `ui/v561-voice.tsx` 的最小配置面，新增纯 Rust 模块与测试；不改协议、schema、数据库版本与 [V5.6.1 基线](../../../../docs/design.md)。跨阶段约束见 `implement-v61-night-studio`，本包只定义 P2 细化增量。
