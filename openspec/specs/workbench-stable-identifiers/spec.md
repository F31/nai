# workbench-stable-identifiers Specification

## Purpose
定义工作台去版本化后的稳定标识符契约：studio protobuf 命名空间 `nai.studio.<domain>.v1`、38 条无版本前缀的桌面命令目录、引擎 6 域目录与稳定 `nai-*` 二进制、操作员数据根 `%LOCALAPPDATA%\nai-workbench`、`tests/acceptance` 验收工具路径，以及「历史面（`docs/`、`openspec/`、`tests/legacy/`）只读保留版本身份 + 代码面零 `v561`」正向守卫（`ACC-V561-` 编号豁免）。

## Requirements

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

### Requirement: Version-free code surface
Production paths, module and type names, executables, scripts and acceptance tooling SHALL NOT carry the `v561` version prefix. Engine sources SHALL be grouped into `audio/`, `avatar/`, `obs/`, `display/`, `speech/` and `live/` domain directories; the control executable SHALL be `nai-live-control.exe` (`ENGINE_CONTROL_EXE`); acceptance tooling SHALL use `tests/acceptance`, `scripts/check-acceptance-registry.mjs` and `schemas/tests/acceptance-*` names.

#### Scenario: Architecture guard rejects version-prefixed code surface
- **WHEN** a tracked code path or code literal introduces `v561` outside the historical face and the `ACC-V561-` numbering exemption
- **THEN** `node scripts/check-workbench-architecture.mjs` fails

#### Scenario: Domain module layout and stable executable identity
- **WHEN** the workspace is built and `node scripts/check-workbench-architecture.mjs` runs
- **THEN** engine modules resolve under the six domain directories, binaries are declared with stable `nai-*` names, and `ENGINE_CONTROL_EXE` equals `nai-live-control.exe`

### Requirement: Stable operator data root
The default operator data root SHALL be `%LOCALAPPDATA%\nai-workbench` (`DATA_ROOT_DIRNAME`). The desktop shell MUST NOT read, migrate or alias the legacy `%LOCALAPPDATA%\nai-v561` root.

#### Scenario: Operator data root uses the stable name
- **WHEN** the desktop shell resolves its default data root without `--data-root`
- **THEN** it uses `%LOCALAPPDATA%\nai-workbench` and does not read or migrate `%LOCALAPPDATA%\nai-v561`

### Requirement: Historical face stays read-only
The historical evidence trees `docs/`, `openspec/` and `tests/legacy/` SHALL retain their version-prefixed paths and text unchanged by the refactor, while the 34 ACC identifiers remain `ACC-V561-*` and their states stay untouched in `tests/acceptance/registry.yaml`.

#### Scenario: Historical trees keep version identity
- **WHEN** the deversioning guard inspects paths under `docs/`, `openspec/` or `tests/legacy/`
- **THEN** version-prefixed historical paths remain allowed and unchanged

#### Scenario: Acceptance baseline keeps 34 ACC states
- **WHEN** the deversioning refactor is complete
- **THEN** `node scripts/check-acceptance-registry.mjs` reports the same 34 ACC entries and states
