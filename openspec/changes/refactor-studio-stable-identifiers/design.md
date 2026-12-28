# Design: studio stable identifiers

Follows [ADR 0211](../../../docs/adr/0211-workbench-command-catalog-and-stable-identifiers.md) and [the deversioning plan](../../../docs/architecture/studio-deversioning-and-modularity-plan.md).

- Contract namespace: `nai.studio.<domain>.v1` in `schemas/studio/*.proto`, distinct from the existing `nai.workbench.v1` delivery protocol and `nai.v1` kernel contract. Generated Rust module is `nai_contracts::studio`, TypeScript namespace prefix `studio*`, Python/C++ directories `studio`.
- Command surface: `schemas/workbench/commands.json` remains the only source. `build.rs` derives `AppManifest::commands`, `scripts/workbench-commands.mjs` renders manual permission blocks, and `scripts/check-workbench-architecture.mjs` enforces catalog = invoke_handler = manifest = grants ⊇ UI literals plus rejection of any `v561_` command name.
- Process and environment: `nai-workbench.exe`, `nai-audio-output.exe`, `nai-stream-audio-output.exe`, `nai-av-diagnostic.exe`, `nai-audition-control.exe`, `\\.\pipe\nai-*`, `NAI_WEBVIEW2_EXTRA_ARGS`, `NAI_AVATAR_PYTHON`, `NAI_AUDIO_TOKEN`.
- Exception boundary: user data root `%LOCALAPPDATA%\nai-v561` is preserved as a single documented constant so existing user settings and persona data remain readable. Acceptance baseline directory `tests/v561`, registry script and historical documents are unchanged.
