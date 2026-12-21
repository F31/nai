## ADDED Requirements
### Requirement: Local reviewed avatar replies
The desktop SHALL support opt-in mixed smart review during eligible local prepared playback, without switching to standalone speech.
#### Scenario: Bound review
- **WHEN** the round, epoch or request changes before dispatch
- **THEN** the candidate cannot play in the new context
#### Scenario: Confirmation
- **WHEN** the host receives a matching answer event with complete positive samples
- **THEN** only that ticket can report successful playback
#### Scenario: Disable
- **WHEN** automatic output is disabled
- **THEN** outstanding automatic video permission is revoked
### Requirement: Bounded Lite weight loading
The Lite worker SHALL scope weight loading to its own initialization and fail visibly on loader errors.
#### Scenario: Initialization ends
- **WHEN** initialization succeeds or throws
- **THEN** the original upstream loader is restored
