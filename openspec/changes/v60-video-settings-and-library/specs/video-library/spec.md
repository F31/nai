## ADDED Requirements

### Requirement: Local video library
The workbench SHALL list local categories and copy operator-selected video files into the selected category without replacing existing files.

#### Scenario: Import into a category
- **WHEN** the operator creates a category and imports a supported video using the native picker
- **THEN** the copy is listed under that category and the original is preserved.

#### Scenario: Duplicate filename
- **WHEN** a category already contains a video with the same filename
- **THEN** the import reports a conflict and preserves the existing video.
