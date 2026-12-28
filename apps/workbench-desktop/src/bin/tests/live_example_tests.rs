use super::*;

#[test]
fn exports_complete_examples_and_preserves_existing_destination() {
    let parent = tempfile::tempdir().unwrap();
    let folder = parent.path().join("nai-live-session-examples");
    export_live_examples(folder.clone()).unwrap();
    let profile = fs::read(folder.join("live-session.example.json")).unwrap();
    serde_json::from_slice::<nai_workbench_engine::v561_live_control::Profile>(&profile)
        .unwrap();
    assert!(folder.join("README.md").is_file());
    assert!(folder.join("avatar.example.json").is_file());
    assert!(folder.join("tts-cosyvoice.example.json").is_file());
    assert!(folder.join("tts-qwen.example.json").is_file());
    assert_eq!(
        export_live_examples(folder.clone()),
        Err("CONFIG_EXAMPLE_ALREADY_EXISTS".into())
    );
    assert_eq!(
        fs::read(folder.join("live-session.example.json")).unwrap(),
        profile
    );
}
