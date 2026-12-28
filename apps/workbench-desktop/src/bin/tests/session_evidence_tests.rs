use super::*;

#[test]
fn read_only_evidence_actions_never_require_or_create_a_setting_row() {
    let root = tempfile::tempdir().unwrap();
    let data = V561DataRoot::open(root.path()).unwrap();
    apply_session_evidence(&data, EvidenceRequest::Status, 1_000).unwrap();
    assert!(
        data.workbench_setting(V561WorkbenchSetting::SessionEvidence)
            .unwrap()
            .is_none()
    );
    assert!(matches!(
        apply_session_evidence(
            &data,
            EvidenceRequest::Trace {
                request_id: "req-missing".into()
            },
            2_000
        ),
        Err(code) if code == "EVIDENCE_UNKNOWN_REQUEST"
    ));
    assert!(matches!(
        apply_session_evidence(
            &data,
            EvidenceRequest::ExportRedacted {
                salt: "salt".into(),
                request_id: None
            },
            3_000
        ),
        Err(code) if code == "EVIDENCE_NO_SESSION"
    ));
    assert!(
        data.workbench_setting(V561WorkbenchSetting::SessionEvidence)
            .unwrap()
            .is_none()
    );
}

#[test]
fn mutating_evidence_actions_persist_with_entry_snapshot_cas() {
    let root = tempfile::tempdir().unwrap();
    let data = V561DataRoot::open(root.path()).unwrap();
    let started = apply_session_evidence(
        &data,
        EvidenceRequest::StartSession {
            session_id: "session-1".into(),
            policy_version: 1,
        },
        1_000,
    )
    .unwrap();
    assert_eq!(started.view["session"]["session_id"], "session-1");
    apply_session_evidence(
        &data,
        EvidenceRequest::RecordEvent {
            request_id: "req-1".into(),
            stage: TraceStage::Received,
            layer: EvidenceLayer::Local,
            decision: None,
            detail: "received:local".into(),
            device_samples: None,
            failed_at: None,
            actor_uid: None,
            actor_nickname: None,
            comment_text: None,
        },
        2_000,
    )
    .unwrap();
    let reopened = V561DataRoot::open(root.path()).unwrap();
    let status = apply_session_evidence(&reopened, EvidenceRequest::Status, 3_000).unwrap();
    assert_eq!(status.view["event_count"], 1);
    assert_eq!(status.view["request_ids"][0], "req-1");
}
