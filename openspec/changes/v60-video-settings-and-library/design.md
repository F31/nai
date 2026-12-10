## Context
FlashHead uses a local worker and local frame/audio contracts. No remote avatar provider or protocol is wired into the workbench.

## Goals / Non-Goals
Keep the local model default, separate asset management, and require a supported adapter before activation of online inference. Do not upload assets or imply the catalog grants broadcast rights.

## Decisions
Reuse local profile selection and checks. Use one physical directory per category under the single data root, native file selection, and bounded streaming import with no replacement. Store supported video files independently from model configuration.

## Risks / Trade-offs
The first catalog manages categories and local copies. Codec playback and remote rendering require separate integration and acceptance.
