use super::{
    confirmed_faq::{self, ConfirmedFaq, Document, Entry},
    data_path, persist_setting_state,
};
use nai_workbench_engine::shell_storage::workbench_store::{DataRoot, WorkbenchSetting};
use serde::{Deserialize, Serialize};

const KEY: WorkbenchSetting = WorkbenchSetting::ConfirmedFaqCatalog;

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    edit_version: u32,
    draft: Option<Vec<Entry>>,
    published: Option<Document>,
    previous: Option<Document>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Action {
    Read,
    Save { expected: u32, entries: Vec<Entry> },
    Publish { expected: u32 },
}

#[derive(Serialize)]
pub(super) struct View {
    edit_version: u32,
    published_revision: Option<u32>,
    has_draft: bool,
    entries: Vec<Entry>,
}

fn state(data: &DataRoot) -> Result<(Catalog, Option<serde_json::Value>), String> {
    let old = data.workbench_setting(KEY).map_err(|_| "FAQ_CONFIG_IO")?;
    let mut catalog: Catalog = old
        .clone()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|_| "FAQ_CONFIG_INVALID")?
        .unwrap_or_default();
    if catalog.published.is_none() {
        catalog.published = confirmed_faq::read_document(&data_path(data, "confirmed-faq.json")?)?;
    }
    if let Some(document) = &catalog.published {
        confirmed_faq::compile(document.clone())?;
    }
    Ok((catalog, old))
}

pub(super) fn published(data: &DataRoot) -> Result<ConfirmedFaq, String> {
    state(data)?
        .0
        .published
        .map(confirmed_faq::compile)
        .transpose()
        .map(Option::unwrap_or_default)
        .map_err(str::to_owned)
}

pub(super) fn apply(
    data: &DataRoot,
    action: Action,
) -> Result<(View, Option<ConfirmedFaq>), String> {
    let (mut catalog, old) = state(data)?;
    let mut activated = None;
    let expected = match &action {
        Action::Read => None,
        Action::Save { expected, .. } | Action::Publish { expected } => Some(*expected),
    };
    if expected.is_some_and(|expected| expected != catalog.edit_version) {
        return Err("FAQ_CONFIG_CHANGED".into());
    }
    match action {
        Action::Read => {}
        Action::Save { entries, .. } => {
            confirmed_faq::compile(Document {
                version: 1,
                revision: 1,
                entries: entries.clone(),
            })?;
            catalog.draft = Some(entries);
        }
        Action::Publish { .. } => {
            let entries = catalog.draft.take().ok_or("FAQ_DRAFT_REQUIRED")?;
            let revision = catalog
                .published
                .as_ref()
                .map_or(0, |document| document.revision)
                .checked_add(1)
                .ok_or("FAQ_CONFIG_INVALID")?;
            let document = Document {
                version: 1,
                revision,
                entries,
            };
            activated = Some(confirmed_faq::compile(document.clone())?);
            catalog.previous = catalog.published.replace(document);
        }
    }
    if expected.is_some() {
        catalog.edit_version = catalog
            .edit_version
            .checked_add(1)
            .ok_or("FAQ_CONFIG_INVALID")?;
        persist_setting_state(data, KEY, old.as_ref(), &catalog)?;
    }
    let has_draft = catalog.draft.is_some();
    let published_revision = catalog.published.as_ref().map(|document| document.revision);
    let entries = catalog
        .draft
        .or_else(|| catalog.published.map(|document| document.entries))
        .unwrap_or_default();
    Ok((
        View {
            edit_version: catalog.edit_version,
            published_revision,
            has_draft,
            entries,
        },
        activated,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_draft_unpublished_until_explicit_revision_commit() {
        let root = tempfile::tempdir().unwrap();
        let data = DataRoot::open(root.path()).unwrap();
        let save = |expected, answer| Action::Save {
            expected,
            entries: serde_json::from_value(serde_json::json!([
                {"question":"价格","answer":answer,"confirmed":true}
            ]))
            .unwrap(),
        };
        assert!(apply(&data, save(0, "第一版")).unwrap().0.has_draft);
        assert!(published(&data).unwrap().revision.is_none());
        assert!(
            matches!(apply(&data, save(0, "覆盖")), Err(error) if error == "FAQ_CONFIG_CHANGED")
        );
        let (view, faq) = apply(&data, Action::Publish { expected: 1 }).unwrap();
        assert_eq!(view.published_revision, Some(1));
        assert_eq!(
            faq.unwrap()
                .answer("价格", "", &Default::default())
                .unwrap()
                .text,
            "第一版"
        );
        apply(&data, save(2, "第二版")).unwrap();
        let reopened = DataRoot::open(root.path()).unwrap();
        assert_eq!(
            published(&reopened)
                .unwrap()
                .answer("价格", "", &Default::default())
                .unwrap()
                .text,
            "第一版"
        );
        assert_eq!(
            apply(&reopened, Action::Publish { expected: 3 })
                .unwrap()
                .0
                .published_revision,
            Some(2)
        );
        assert_eq!(
            published(&reopened)
                .unwrap()
                .answer("价格", "", &Default::default())
                .unwrap()
                .text,
            "第二版"
        );
    }
}
