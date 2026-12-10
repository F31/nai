## ADDED Requirements

### Requirement: Video model settings
The model section SHALL provide a video model tab with local inference selected by default.

#### Scenario: Online model is unavailable
- **WHEN** there is no supported online adapter
- **THEN** the workbench explains that online inference is unavailable and retains the local model configuration.

### Requirement: Independent video and portrait controls
The video model settings SHALL configure the local model directory independently of live portraits.

#### Scenario: Choose a live portrait
- **WHEN** the operator confirms usage rights and imports a portrait on the live workbench
- **THEN** the portrait is stored locally and can be selected for the current live setup without preparing a JSON file.
