use super::*;

#[test]
fn sqlite_store_persists_authorization_checkpoint_and_rollback() {
    let root = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    fs::write(library.path().join("a.txt"), "第一句。第二句！").unwrap();
    let data = V561DataRoot::open(root.path()).unwrap();
    let mut opened = open_narrative_library(&data).unwrap();
    opened
        .add_reference(library.path().to_owned(), None, 10)
        .unwrap();
    let candidate = opened.next_candidate(11, 3).unwrap();
    opened.mark_pending(&candidate, 0).unwrap();
    assert_eq!(opened.commit_sentence(12), Ok(None));
    let reopened = V561DataRoot::open(root.path()).unwrap();
    let mut after = open_narrative_library(&reopened).unwrap();
    let view = after.catalog(13);
    assert_eq!(view.history, 1);
    assert_eq!(view.round, 1);
    assert_eq!(view.checkpoint.unwrap().sentence_index, 1);
    after.rollback().unwrap();
    let rolled = after.catalog(14);
    assert_eq!(rolled.history, 1);
    assert!(rolled.checkpoint.unwrap().unknown);
}
