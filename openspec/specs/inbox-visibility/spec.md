# inbox-visibility Specification

## Purpose
在宽屏桌面下保持互动开关与可滚动评论列表可达可操作，使后台最小化期间的真实完播能被核对；以显式开启的调试证据区分模型决策结果与设备实际完播，不收集观众内容。

## Requirements

### Requirement: Reachable inbox and verifiable playback
The workbench SHALL expose interaction controls and a scrollable table at desktop widths and distinguish model results from actual audio completion in opt-in debug evidence.
#### Scenario: Expanded voice controls
- **WHEN** the operator activates voice interaction on a wide screen
- **THEN** controls and the table remain reachable regardless of the left panel height
#### Scenario: Background voice acceptance
- **WHEN** debug tracing is enabled during automatic interaction
- **THEN** a model failure cannot be reported as model success and the device receipt excludes viewer text

### Requirement: Speech-friendly model requests
The model prompt SHALL target a short spoken sentence within the six second playback buffer without truncating or retrying replies.
#### Scenario: Ordinary greeting
- **WHEN** conversation or mixed mode requests a model decision
- **THEN** the prompt requests a brief natural answer and preserves compliance and routing rules
