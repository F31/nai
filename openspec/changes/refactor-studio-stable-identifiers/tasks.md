## 1. Contracts

- [x] 1.1 Create OpenSpec change and ADR 0211 naming standard.
- [x] 1.2 `git mv schemas/v561 schemas/studio`, rename proto packages to `nai.studio.<domain>.v1`, update `xtask/src/schema.rs` Python proto filter and regenerate all four language outputs.
- [x] 1.3 Adapt all contract import paths and package-name assertions; verify `cargo xtask schema --check` and three-language interoperability.

## 2. Backend and commands

- [x] 2.1 Remove `v561_` from the 38 catalog commands and all Rust/Tauri/permission/UI call sites; invert the architecture guard to reject version-prefixed commands.
- [ ] 2.2 Rename domain Rust modules and `V561*` types to stable domain names; keep command payloads and permission semantics unchanged.

## 3. Processes and UI

- [x] 3.1 Rename binaries, named pipes, environment variables, capability, window label/identifier, product name and window title.
- [x] 3.2 Rename UI entry/stylesheet/build config and general-purpose scripts; update CI workflow and test fixtures; keep the acceptance baseline directory and 34 ACC states frozen.
