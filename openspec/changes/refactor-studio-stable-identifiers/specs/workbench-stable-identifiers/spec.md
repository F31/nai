## ADDED Requirements

### Requirement: Stable contract namespace
The workbench studio protobuf contracts SHALL live under `schemas/studio` with package `nai.studio.<domain>.v1`, generated into `nai_contracts::studio`, `packages/contracts-ts/src/generated/studio`, `native/contracts/generated/studio` and `packages/contracts-python/src/generated/studio`.

#### Scenario: Schema generation has no version-prefixed studio package
- **WHEN** `cargo xtask schema --check` runs
- **THEN** no descriptor declares `nai.v561.*` and all studio descriptors declare `nai.studio.<domain>.v1`

### Requirement: Stable command surface
All commands registered by the desktop shell SHALL be declared in `schemas/workbench/commands.json` without a `v561_` prefix, and the architecture guard SHALL reject any new version-prefixed command.

#### Scenario: Version-prefixed command rejected
- **WHEN** a command named `v561_live_status` is registered or declared in the catalog
- **THEN** `node scripts/check-workbench-architecture.mjs` fails

### Requirement: Preserved historical identities
The user data root `%LOCALAPPDATA%\nai-v561`, `tests/v561/registry.yaml` and its 34 ACC states, historical reports, ADRs and OpenSpec changes SHALL remain unchanged.

#### Scenario: Acceptance baseline stays frozen
- **WHEN** the deversioning refactor is complete
- **THEN** `node scripts/check-v561-registry.mjs` still reports the same 34 ACC states
