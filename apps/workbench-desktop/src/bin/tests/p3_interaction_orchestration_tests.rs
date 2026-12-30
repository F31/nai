use super::live_director::Permit;
use super::*;
use std::time::Duration;

fn complete(permit: Permit, samples: u64) -> PlaybackReceipt {
    PlaybackReceipt {
        permit_id: permit.id,
        epoch: permit.epoch,
        state: PlaybackState::Complete,
        played_samples: samples,
        expected_samples: samples,
    }
}

#[test]
fn social_and_reply_contend_for_one_permit_and_mainline_yields_to_nothing() {
    let mut director = LiveDirector::default();
    let mut sequence = 0;
    let now = director_now();
    let social = director_request(
        &mut director,
        &mut sequence,
        DirectorTask::AutoSocial,
        false,
    )
    .unwrap();
    let permit = director.commit_grant(now, social).unwrap();
    assert!(
        director_request(&mut director, &mut sequence, DirectorTask::Reply, false).is_err()
    );
    assert_eq!(director.settle(complete(permit, 120)), Ok(()));

    let reply =
        director_request(&mut director, &mut sequence, DirectorTask::Reply, false).unwrap();
    let permit = director.commit_grant(now, reply).unwrap();
    assert_eq!(permit.task, DirectorTask::Reply);
    assert!(director.settle(complete(permit, 240)).is_ok());

    let mut inbox = LiveInbox {
        director,
        narration: Some(Narration {
            sentences: vec!["主线第一句。".into()],
            next: 0,
            current: None,
            failure: None,
            source: NarrationSource::Plain,
        }),
        ..Default::default()
    };
    let blocked = director_request(
        &mut inbox.director,
        &mut inbox.director_request,
        DirectorTask::AutoSocial,
        true,
    );
    assert_eq!(blocked, Err("BUSY".into()));
    assert!(
        request_director_permit(&mut inbox, DirectorTask::Narration, true).is_ok(),
        "mainline must remain playable when no interaction permit is active"
    );
}

#[test]
fn protection_window_blocks_interaction_requests_from_host_helper() {
    let mut director = LiveDirector::default();
    let mut sequence = 0;
    let base = Duration::from_secs(100);
    for id in 1..=3 {
        let request = DirectorRequest {
            request_id: sequence + 1,
            epoch: director.epoch(),
            task: DirectorTask::Reply,
            has_mainline: false,
            deadline: base
                + Duration::from_secs(id * 10)
                + director.policy().candidate_deadline,
        };
        sequence += 1;
        let at = base + Duration::from_secs(id * 10);
        let permit = director.commit_grant(at, request).unwrap();
        assert!(director.settle(complete(permit, 100)).is_ok());
    }
    assert!(director.main_protection_active(base + Duration::from_secs(30)));
    let mut inbox = LiveInbox {
        director,
        director_request: sequence,
        ..Default::default()
    };
    assert_eq!(
        director_request(
            &mut inbox.director,
            &mut inbox.director_request,
            DirectorTask::Reply,
            false,
        ),
        Err("BUSY".into())
    );
    assert_eq!(
        director_request(
            &mut inbox.director,
            &mut inbox.director_request,
            DirectorTask::AutoSocial,
            false,
        ),
        Err("BUSY".into())
    );
    assert!(
        request_director_permit(&mut inbox, DirectorTask::Narration, true).is_ok(),
        "mainline advances during protection"
    );
}

#[test]
fn revocation_and_stale_epoch_block_late_receipts_and_reuse() {
    let mut director = LiveDirector::default();
    let mut sequence = 0;
    let request =
        director_request(&mut director, &mut sequence, DirectorTask::Reply, false).unwrap();
    let permit = director.commit_grant(director_now(), request).unwrap();
    director.set_muted(true);
    assert_eq!(
        director.settle(complete(permit, 120)),
        Err(DirectorError::StaleReceipt)
    );
    assert_eq!(
        director_request(&mut director, &mut sequence, DirectorTask::Reply, false),
        Err("BUSY".into())
    );
    director.set_muted(false);
    let epoch = director.bump_epoch();
    let stale = DirectorRequest {
        request_id: sequence + 1,
        epoch: epoch - 1,
        task: DirectorTask::Reply,
        has_mainline: false,
        deadline: director_now() + director.policy().candidate_deadline,
    };
    assert_eq!(
        director.can_grant(director_now(), stale),
        Err(DirectorError::StaleEpoch)
    );
    assert!(
        director_request(&mut director, &mut sequence, DirectorTask::Reply, false).is_ok(),
        "fresh epoch may speak again"
    );
}

#[test]
fn missing_voice_under_active_permit_marks_unknown_and_blocks_resumption() {
    let mut inbox = LiveInbox {
        narration: Some(Narration {
            sentences: vec!["主线第一句。".into(), "主线第二句。".into()],
            next: 1,
            current: Some(0),
            failure: None,
            source: NarrationSource::Plain,
        }),
        ..Default::default()
    };
    let request = request_director_permit(&mut inbox, DirectorTask::Narration, true).unwrap();
    let permit = inbox
        .director
        .commit_grant(director_now(), request)
        .unwrap();
    assert_eq!(inbox.settle_director(), Some(PlaybackState::Unknown));
    assert!(inbox.director.unknown_position());
    assert_eq!(
        request_director_permit(&mut inbox, DirectorTask::Narration, true),
        Err("BUSY".into())
    );
    let stale = direct_stale_receipt(permit);
    assert_eq!(
        inbox.director.settle(stale),
        Err(DirectorError::StaleReceipt)
    );
}

#[test]
fn sentence_boundary_reply_complete_then_mainline_resumes_at_exact_position() {
    let mut director = LiveDirector::default();
    let mut sequence = 0;
    let now = director_now();
    let reply =
        director_request(&mut director, &mut sequence, DirectorTask::Reply, false).unwrap();
    let permit = director.commit_grant(now, reply).unwrap();
    assert!(director.settle(complete(permit, 4800)).is_ok());
    assert_eq!(director.last_played_sample(), Some(4800));
    assert!(director.active_permit().is_none());

    let mainline =
        director_request(&mut director, &mut sequence, DirectorTask::Narration, true).unwrap();
    let permit = director.commit_grant(now, mainline).unwrap();
    assert_eq!(permit.task, DirectorTask::Narration);
    assert!(director.settle(complete(permit, 9600)).is_ok());
    assert_eq!(director.last_played_sample(), Some(9600));
}

fn direct_stale_receipt(permit: Permit) -> PlaybackReceipt {
    PlaybackReceipt {
        permit_id: permit.id,
        epoch: permit.epoch,
        state: PlaybackState::Complete,
        played_samples: 100,
        expected_samples: 100,
    }
}

#[test]
fn aborted_reply_without_audio_does_not_block_the_next_review_request() {
    let view = LiveVoiceView {
        busy: false,
        completed: false,
        code: "WORKBENCH_ERROR_TRUNCATED".into(),
    };
    assert_eq!(
        settled_playback_state(DirectorTask::Reply, &view, None, 0),
        PlaybackState::Aborted
    );
    assert_eq!(
        settled_playback_state(DirectorTask::AutoSocial, &view, None, 0),
        PlaybackState::Aborted
    );
    assert_eq!(
        settled_playback_state(DirectorTask::Reply, &view, Some(48000), 0),
        PlaybackState::Unknown
    );
    assert_eq!(
        settled_playback_state(DirectorTask::Narration, &view, None, 0),
        PlaybackState::Unknown,
        "narration keeps the strict unknown-position protection"
    );
    let mut inbox = LiveInbox::default();
    let first = request_director_permit(&mut inbox, DirectorTask::Reply, false).unwrap();
    let permit = inbox
        .director
        .commit_grant(director_now(), first)
        .unwrap();
    assert_eq!(
        inbox.director.settle(PlaybackReceipt {
            permit_id: permit.id,
            epoch: permit.epoch,
            state: settled_playback_state(DirectorTask::Reply, &view, None, 0),
            played_samples: 0,
            expected_samples: 0,
        }),
        Ok(())
    );
    assert!(!inbox.director.unknown_position());
    assert!(
        request_director_permit(&mut inbox, DirectorTask::Narration, true).is_ok(),
        "a failed reply with no audio must not park later spoken work as BUSY"
    );
}
