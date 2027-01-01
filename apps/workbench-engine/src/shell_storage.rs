//! Shell storage façade: the desktop shell's settings, catalog, chat, video
//! and voice modules read and write `WorkbenchSetting` rows through a
//! `DataRoot` handle and assemble the studio-side SQLite stores. Per the
//! layering decision in ADR 0149 the storage adapter is assembled by the
//! engine layer — domain crates (host, studio) stay storage-free
//! (`FORBIDDEN_DOMAIN_DEPS`) and the shell never names the adapter crate
//! directly (S2 adapter redline, ADR 0231). Both adapter modules are
//! re-exported verbatim: the data shapes (`DataRoot`, `WorkbenchSetting`,
//! `AssetKind`, `ImportOptions`, `StoreError`, the three SQLite stores,
//! `data_path`, `persist_setting_state`, `setting_state`) are the engine's
//! own storage contract, so a mirrored copy would drift — same rule as the
//! host TTS/LLM re-exports.

pub use nai_foundation_sqlite::{studio, workbench_store};

#[cfg(test)]
mod tests {
    use super::*;
    use std::any::TypeId;

    #[test]
    fn reexports_share_the_adapter_types() {
        assert_eq!(
            TypeId::of::<workbench_store::DataRoot>(),
            TypeId::of::<nai_foundation_sqlite::workbench_store::DataRoot>()
        );
        assert_eq!(
            TypeId::of::<studio::SqliteLibraryStore>(),
            TypeId::of::<nai_foundation_sqlite::studio::SqliteLibraryStore>()
        );
    }
}
