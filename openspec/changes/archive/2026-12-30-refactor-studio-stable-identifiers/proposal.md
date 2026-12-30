# Refactor studio stable identifiers

## Why

`v561` is a historical V5.6.1 baseline identifier that spread into production proto package names, generated modules, Tauri commands, permissions, binaries, named pipes, environment variables, engine/crate modules, storage types and UI entry points. The product is V6.1 night studio; the prefix no longer denotes a version and makes each version migration a repository-wide rename. ADR 0211 fixed the stable naming standard; ADR 0212 superseded its whitelist freeze with a positive guard: the historical face keeps version identity read-only while the code surface carries zero `v561`.

## What Changes

- Rename `schemas/v561` to `schemas/studio` and proto packages from `nai.v561.<domain>.v1` to `nai.studio.<domain>.v1`; regenerate Rust, TypeScript, C++ and Python contracts.
- Remove the `v561_` prefix from the 38 Tauri commands, keeping the command catalog (`schemas/workbench/commands.json`) as the single source of truth for name, domain, permission and UI entry points.
- Rename desktop/engine/keeper binaries, named pipes, environment variables, capability, window label and identifier to stable `nai-*` / `workbench` / `NAI_*` identifiers; remove version strings from window title and product name.
- Rename library and storage modules/types (`workbench_store`, `DataRoot`, media/runtime/audio/host modules) and reorganize engine sources into `audio/ avatar/ obs/ display/ speech/ live/` domain directories with explicit `[[bin]]` entries and single-point `ENGINE_CONTROL_EXE`.
- Rename general-purpose scripts (`check-acceptance-registry.mjs`, `check-p2-soak.mjs`, ...), move the acceptance suite to `tests/acceptance`, and rename acceptance schemas, fixtures and examples off the version prefix.
- Rename the operator data root to `%LOCALAPPDATA%\nai-workbench` (`DATA_ROOT_DIRNAME`) without migrating legacy data.
- Keep the historical face (`docs/`, `openspec/`, `tests/legacy/`) read-only with version identity; enforce a code-surface zero-`v561` guard on paths and literals with the `ACC-V561-` numbering exemption.

## Capabilities

### New Capabilities

- `workbench-stable-identifiers`: version-free contract namespace, command surface, executable identities, engine module layout, operator data root and historical-face boundary.

### Modified Capabilities

- `workbench-navigation`: stable command, window and entry identifiers without changing navigation semantics or unsaved-leave guard.

## Impact

Commits span contracts, libraries, engine domain layout, process identity/data root, tooling and acceptance migration, and the engineering ledger. No behavior, command payload, permission semantic or 34 ACC status changes; no dual-name compatibility layer and no legacy data migration; historical evidence documents are not rewritten.
