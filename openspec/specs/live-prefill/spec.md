# live-prefill Specification

## Purpose
在模型准备与本机 TTS 预热之前按播放帧预算校验预填样本数，超限直接拒绝，避免已通过启动校验的配置在耗费 GPU 与合成时间后才因帧上限失败。

## Requirements

### Requirement: Preflight live frame capacity
The controller SHALL reject prefill beyond the stream frame budget before model preparation.
#### Scenario: Oversized prefill
- **WHEN** a 512 square profile requests 96000 samples
- **THEN** startup rejects the 100 required frames before loading the worker
#### Scenario: Within budget
- **WHEN** the profile meets minimum coverage and fits the pixel and frame budgets
- **THEN** the capacity check allows preparation
