use super::*;

fn live_with(data: V561DataRoot) -> Live {
    Live {
        controller: Mutex::default(),
        runtime: PathBuf::new(),
        data: Ok(data),
        importing: Arc::default(),
        trial: Mutex::default(),
        live_inbox: Mutex::default(),
        error: Mutex::default(),
        drill: Mutex::default(),
        recording: Mutex::default(),
    }
}

#[test]
fn each_program_sentence_marks_pending_and_keeps_its_candidate() {
    let root = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    fs::write(library.path().join("a.txt"), "第一句。第二句！").unwrap();
    fs::write(library.path().join("b.txt"), "第三句。第四句！").unwrap();
    let data = V561DataRoot::open(root.path()).unwrap();
    let mut opened = open_narrative_library(&data).unwrap();
    opened
        .add_reference(library.path().to_owned(), None, 10)
        .unwrap();
    let candidate = opened.next_candidate(11, 3).unwrap();
    assert_eq!(candidate.sentences.len(), 2);
    let candidate_sentences = candidate.sentences.clone();
    let live = live_with(data);
    let mut inbox = LiveInbox {
        narration: Some(Narration {
            sentences: candidate.sentences.clone(),
            next: 1,
            current: Some(0),
            failure: None,
            source: NarrationSource::Program(ProgramCursor {
                content_id: candidate.content_id.clone(),
                round: candidate.round,
            }),
        }),
        pending_candidate: Some(candidate),
        ..Default::default()
    };
    mark_program_pending(&mut inbox, live.data.as_ref().ok(), 0).unwrap();
    inbox.program_receipt = Some(PlaybackState::Complete);
    commit_program_receipt(&live, &mut inbox).unwrap();
    let data = live.data.as_ref().unwrap();
    let first = open_narrative_library(data).unwrap().catalog(20);
    assert_eq!(first.history, 1);
    let checkpoint = first.checkpoint.unwrap();
    assert_eq!(checkpoint.sentence_index, 1);
    assert!(!checkpoint.pending && !checkpoint.unknown);
    assert!(
        inbox.pending_candidate.is_some(),
        "a content keeps its candidate until its last sentence commits"
    );
    mark_program_pending(&mut inbox, Some(data), 1).unwrap();
    assert!(
        open_narrative_library(data)
            .unwrap()
            .catalog(21)
            .checkpoint
            .unwrap()
            .pending
    );
    inbox.program_receipt = Some(PlaybackState::Complete);
    commit_program_receipt(&live, &mut inbox).unwrap();
    let second = open_narrative_library(data).unwrap().catalog(22);
    assert_eq!(second.history, 2);
    let narration = inbox.narration.as_ref().unwrap();
    assert_eq!(narration.sentences.len(), 2);
    assert_ne!(narration.sentences, candidate_sentences);
    assert!(matches!(narration.source, NarrationSource::Program(_)));
    assert_eq!(narration.next, 0);
    assert!(narration.failure.is_none());
}

#[test]
fn program_sentence_without_candidate_refuses_to_start_uncommittable() {
    let mut inbox = LiveInbox {
        narration: Some(Narration {
            sentences: vec!["第一句。".into()],
            next: 0,
            current: None,
            failure: None,
            source: NarrationSource::Program(ProgramCursor {
                content_id: "c".into(),
                round: 1,
            }),
        }),
        ..Default::default()
    };
    assert_eq!(
        mark_program_pending(&mut inbox, None, 0),
        Err("NARRATIVE_PENDING_COMMIT".into())
    );
}
