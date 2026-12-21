## ADDED Requirements
### Requirement: Local interrupted playback evidence
A local failed sentence report SHALL preserve the last accepted device playback position separately from completion.
#### Scenario: Stop after playback starts
- **WHEN** playback is interrupted after a positive accepted clock
- **THEN** the local report retains positive progress and the host reports stopped without claiming completion
