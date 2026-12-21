## ADDED Requirements
### Requirement: Preflight live frame capacity
The controller SHALL reject prefill beyond the stream frame budget before model preparation.
#### Scenario: Oversized prefill
- **WHEN** a 512 square profile requests 96000 samples
- **THEN** startup rejects the 100 required frames before loading the worker
#### Scenario: Within budget
- **WHEN** the profile meets minimum coverage and fits the pixel and frame budgets
- **THEN** the capacity check allows preparation
