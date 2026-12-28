# Refactor studio stable identifiers

## Why

`v561` is a historical V5.6.1 baseline identifier that has spread into production proto package names, generated modules, Tauri commands, permissions, binaries, pipes, environment variables and UI entry points. The current product is V6.1 night studio; the prefix no longer denotes a version and makes each version migration a repository-wide rename. ADR 0211 fixes the stable naming standard and the explicit list of legitimate historical identities.

## What Changes

- Rename `schemas/v561` to `schemas/studio` and proto packages from `nai.v561.<domain>.v1` to `nai.studio.<domain>.v1`; regenerate Rust, TypeScript, C++ and Python contracts.
- Remove the `v561_` prefix from the 38 Tauri commands, keeping the command catalog (`schemas/workbench/commands.json`) as the single source of truth for name, domain, permission and UI entry points.
- Rename desktop/engine/keeper binaries, named pipes, environment variables, capability, window label and identifier to stable `nai-*` / `workbench` / `NAI_*` identifiers; remove version strings from window title and product name.
- Rename desktop UI entry, stylesheet and general-purpose build/inspection scripts.
- Freeze `tests/v561/registry.yaml` (34 ACC), `tests/v561/*` as the V5.6.1 acceptance baseline directory, `scripts/check-v561-registry.mjs`, `schemas/tests/v561-registry.schema.json`, `%LOCALAPPDATA%\nai-v561`, and all historical documents/ADRs/OpenSpec changes.

## Capabilities

### Modified Capabilities
- workbench-navigation — stable command, window and entry identifiers without changing navigation semantics or unsaved-leave guard.

## Impact

Three independently revertable commits: contracts, backend and commands, processes and UI. No behavior, command payload, permission semantic or 34 ACC status change; no dual-name compatibility layer.
