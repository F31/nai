# live-workbench-settings Specification

## Purpose
TBD - created by archiving change v60-settings-navigation. Update Purpose after archive.

## Requirements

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

### Requirement: Console configuration usability
The workbench SHALL offer named voice presets, guided local video setup, and settings that expand with the window.

#### Scenario: Reference a video folder
- **WHEN** the operator selects an existing local directory using the native picker
- **THEN** the workbench lists its video files and subdirectories without copying source media.
