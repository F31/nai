## ADDED Requirements
### Requirement: Independent reviewed voice dispatch
The clock SHALL continue checking ready reviewed speech during model waits with one review cycle and one voice task at most.
#### Scenario: Ready answer
- **WHEN** review completes with automatic speech enabled and an idle device
- **THEN** dispatch is checked immediately through existing gates without a full clock sleep
#### Scenario: Stopped or busy
- **WHEN** automatic speech is disabled or voice remains busy
- **THEN** no new voice task starts
### Requirement: Stage observations
The local console SHALL report review and queue durations separately from child voice observations.
#### Scenario: Missing child timing
- **WHEN** a reviewed voice result has no device observation
- **THEN** the console reports the missing duration as unknown
