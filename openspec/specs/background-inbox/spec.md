# background-inbox Specification

## Purpose
把互动调度时钟从 WebView 移到 Rust，使操作员窗口被遮挡时仍能推进已启用的评论处理，并在窗口恢复时同步列表状态；保留停止与显式开启门控，断线按代次清退，不让后台轮询依赖前台计时器。

## Requirements

### Requirement: Independent interaction clock
The workbench SHALL advance enabled interactions without webview polling and preserve operator stop and opt-in gates.
#### Scenario: Window covered
- **WHEN** a comment arrives while the operator window is covered
- **THEN** the worker can process it without a UI tick and subsequent reads do not replay decisions

### Requirement: Recoverable inbox
The workbench SHALL notify the view of updates, resync on focus and surface stale reads, queue pressure and connection health.
#### Scenario: A quiet or disconnected room
- **WHEN** an idle stream disconnects
- **THEN** the client retries and keeps recent rows without treating silence alone as a disconnect
#### Scenario: Change mode during direct reception
- **WHEN** the operator switches the interaction mode on a running direct stream
- **THEN** recent display rows and counters survive but old candidates cannot be reviewed or spoken
