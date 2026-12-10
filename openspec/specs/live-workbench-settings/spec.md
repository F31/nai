# live-workbench-settings Specification

## Purpose
为工作台提供按直播平台、模型、知识库与视频库分区的设置入口，模型配置以可键盘访问的标签分别承载 TTS 与 LLM 并保留未保存改动；提供具名音色预设、引导式本机视频配置与随窗口伸缩的设置界面，视频库只引用本地目录而不复制源媒体。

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
