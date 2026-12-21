## ADDED Requirements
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
