## ADDED Requirements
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
