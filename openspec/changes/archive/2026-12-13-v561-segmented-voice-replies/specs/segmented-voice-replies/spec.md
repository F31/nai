## ADDED Requirements
### Requirement: Bounded local speech segments
The workbench SHALL split eligible local voice-only replies at safe boundaries and keep a single operation, device clock and terminal receipt.
#### Scenario: Multi-clause response
- **WHEN** a local reply has several natural parts within the configured limits
- **THEN** all parts are verified in order before one continuous device submission, and no failed prefix is played
#### Scenario: Operator stops
- **WHEN** stop revokes the parent operation during synthesis or playback
- **THEN** queued segments cannot resume and a partial receipt cannot mark the reply answered
#### Scenario: Bad boundary or exhausted budget
- **WHEN** safe segmentation or completion within the budget is impossible
- **THEN** the task fails without truncating the text or claiming a full playback
#### Scenario: Unrelated media
- **WHEN** an avatar session or a hosted provider is selected
- **THEN** existing sample limits and request behavior remain unchanged
