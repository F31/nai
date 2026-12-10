## ADDED Requirements

### Requirement: Settings navigation
The workbench SHALL provide distinct settings sections for livestream platform, models, knowledge base, and video library.

#### Scenario: Select a settings section
- **WHEN** the operator selects a settings section
- **THEN** its configuration appears in the content panel and other configuration forms are hidden.

### Requirement: Model configuration tabs
The models section SHALL present TTS and LLM configuration in separate keyboard-accessible tabs.

#### Scenario: Switch model tabs
- **WHEN** the operator switches between TTS and LLM during the same settings visit
- **THEN** only the selected model form is visible and unsaved changes are preserved when switching back.
