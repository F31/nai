use super::*;

fn seeded_live() -> (tempfile::TempDir, Live) {
    let root = tempfile::tempdir().unwrap();
    let data = V561DataRoot::open(root.path()).unwrap();
    let state = serde_json::json!({
        "schema_version": 1,
        "revision": 1,
        "previous": null,
        "config": {
            "paragraph_min_secs": 20,
            "paragraph_max_secs": 40,
            "sentence_min_secs": 3,
            "sentence_max_secs": 8,
            "chars_per_second": 16
        },
        "topic": "夜航",
        "version": 1,
        "next_request_id": 0,
        "active_branch": "b-1-1",
        "branches": {
            "b-1-1": {
                "id": "b-1-1",
                "version": 1,
                "origin": "topic",
                "outline": ["第一段"],
                "paragraphs": [{
                    "index": 0,
                    "sentences": ["第一句。", "第二句。"],
                    "duration_secs": 20,
                    "approved_at_ms": 10
                }],
                "revoked": false,
                "revoked_at_ms": null
            }
        },
        "prefetch": null,
        "in_flight": [],
        "votes": [],
        "vote_round": 0,
        "vote_closes_at_ms": null,
        "history": [],
        "last_failure": null
    });
    assert!(
        data.compare_workbench_setting(V561WorkbenchSetting::StorySkill, None, &state)
            .unwrap()
    );
    let live = Live {
        controller: Mutex::default(),
        runtime: PathBuf::new(),
        data: Ok(data),
        importing: Arc::default(),
        trial: Mutex::default(),
        live_inbox: Mutex::default(),
        error: Mutex::default(),
        drill: Mutex::default(),
        recording: Mutex::default(),
    };
    (root, live)
}

fn story_narration(sentence_index: usize) -> Narration {
    Narration {
        sentences: vec!["第一句。".into(), "第二句。".into()],
        next: (sentence_index + 1) % 2,
        current: Some(sentence_index),
        failure: None,
        source: NarrationSource::Story(StoryCursor {
            branch_id: "b-1-1".into(),
            version: 1,
            paragraph_index: 0,
            sentence_index,
        }),
    }
}

fn cursor(sentence_index: usize) -> StoryCursor {
    StoryCursor {
        branch_id: "b-1-1".into(),
        version: 1,
        paragraph_index: 0,
        sentence_index,
    }
}

fn story_inbox(receipt: Option<(StoryCursor, PlaybackState)>) -> LiveInbox {
    LiveInbox {
        narration: Some(story_narration(0)),
        story_receipt: receipt,
        ..Default::default()
    }
}

fn history_len(live: &Live) -> usize {
    open_story_skill(live.data.as_ref().unwrap())
        .unwrap()
        .view()
        .history_len
}

#[test]
fn story_complete_receipt_commits_history_and_ends_after_last_sentence() {
    let (_root, live) = seeded_live();
    let mut inbox = story_inbox(Some((cursor(0), PlaybackState::Complete)));
    commit_story_receipt(&live, &mut inbox).unwrap();
    assert_eq!(history_len(&live), 1);
    let narration = inbox.narration.as_ref().unwrap();
    assert_eq!(narration.failure, None);
    assert_eq!(narration.next, 1);
    match &narration.source {
        NarrationSource::Story(active) => assert_eq!(active.sentence_index, 1),
        _ => panic!("expected story source"),
    }

    inbox.story_receipt = Some((cursor(1), PlaybackState::Complete));
    commit_story_receipt(&live, &mut inbox).unwrap();
    assert_eq!(history_len(&live), 2);
    assert!(inbox.narration.is_none());
}

#[test]
fn story_partial_or_unknown_receipt_never_commits_history() {
    let (_root, live) = seeded_live();
    for state in [PlaybackState::Partial, PlaybackState::Unknown] {
        let mut inbox = story_inbox(Some((cursor(0), state)));
        commit_story_receipt(&live, &mut inbox).unwrap();
        assert_eq!(history_len(&live), 0);
        assert_eq!(
            inbox.narration.as_ref().unwrap().failure.as_deref(),
            Some("STORY_PLAYBACK_INCOMPLETE")
        );
        assert!(inbox.narration.is_some());
    }
}

#[test]
fn story_stale_branch_receipt_is_rejected_without_history() {
    let (_root, live) = seeded_live();
    let stale = StoryCursor {
        branch_id: "b-1-1".into(),
        version: 2,
        paragraph_index: 0,
        sentence_index: 0,
    };
    let mut inbox = LiveInbox {
        narration: Some(Narration {
            sentences: vec!["第一句。".into()],
            next: 0,
            current: Some(0),
            failure: None,
            source: NarrationSource::Story(stale.clone()),
        }),
        story_receipt: Some((stale, PlaybackState::Complete)),
        ..Default::default()
    };
    assert_eq!(
        commit_story_receipt(&live, &mut inbox),
        Err("STORY_STALE_BRANCH".into())
    );
    assert_eq!(history_len(&live), 0);
    assert_eq!(
        inbox.narration.as_ref().unwrap().failure.as_deref(),
        Some("STORY_STALE_BRANCH")
    );
}

#[test]
fn story_playback_excludes_mainline_narration() {
    let (_root, live) = seeded_live();
    live.live_inbox.lock().unwrap().narration = Some(story_narration(0));
    assert_eq!(narration_available(&live), Err("LIVE_VOICE_ACTIVE".into()));
    assert_eq!(
        begin_audio_live(&live, "主线文本。".into()),
        Err("LIVE_VOICE_ACTIVE".into())
    );
    let prefetch = StoryPrefetch {
        branch_id: "b-1-1".into(),
        version: 1,
        paragraph_index: 0,
        sentences: vec!["第一句。".into()],
        duration_secs: 20,
    };
    assert_eq!(
        begin_story_live(&live, prefetch),
        Err("LIVE_VOICE_ACTIVE".into())
    );
    let empty = StoryPrefetch {
        branch_id: "b-1-1".into(),
        version: 1,
        paragraph_index: 0,
        sentences: Vec::new(),
        duration_secs: 20,
    };
    live.live_inbox.lock().unwrap().narration = None;
    assert_eq!(
        begin_story_live(&live, empty),
        Err("STORY_POSITION_INVALID".into())
    );
}
