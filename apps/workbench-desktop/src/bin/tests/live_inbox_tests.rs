use super::*;

use nai_studio::live_director::DirectorPolicy;

#[test]
fn avatar_requires_prepared_round_and_binds_review_to_request() {
    let mut view = Event {
        busy: true,
        epoch: 4,
        request_sequence: 9,
        code: "PLAYING_PREPARED".into(),
        ..Default::default()
    };
    assert!(AvatarBinding::capture(3, &view).is_none());
    view.content_prepared = true;
    assert!(AvatarBinding::capture(0, &view).is_none());
    let mut inbox = LiveInbox {
        avatar_round: Some(3),
        avatar_binding: AvatarBinding::capture(3, &view),
        smart_review: true,
        auto_speak: true,
        mixed: true,
        conversation: true,
        ..Default::default()
    };
    let now = std::time::Instant::now();
    inbox.enqueue_smart_review(
        LiveReview {
            review_window: None,
            id: 1,
            comment_id: 1,
            revision: 1,
            answer: "答复".into(),
            event: danmaku_bridge::Comment::pending(1),
            round: 0,
            epoch: 0,
            request_sequence: 0,
            voice_only: true,
            semantic_question: None,
            origin: ReplyOrigin::Faq,
            conversation: false,
            gift: false,
            welcome: false,
            follow: false,
            like: false,
            social_members: Vec::new(),
            smart_managed: true,
        },
        now,
    );
    let review = inbox.reviews.current().unwrap();
    assert!(!review.voice_only && review.matches(1, 4, 9, 3, now));
    assert!(!review.matches(1, 4, 10, 3, now));
    assert!(!review.matches(1, 4, 9, 5, now));
    inbox.disable_smart_review();
    assert!(inbox.reviews.is_empty() && inbox.avatar_binding.is_none());
    assert!(!inbox.auto_speak && !inbox.voice_mode && !inbox.mixed);
}

#[test]
fn malformed_decisions_never_look_like_human_referrals() {
    for (code, label) in [
        ("CHAT_INVALID_FIELDS", "invalid_fields"),
        ("CHAT_INVALID_JSON", "invalid_json"),
        ("CHAT_INVALID_TEXT", "invalid_text"),
        ("CHAT_INVALID_REFERENCE", "invalid_reference"),
        ("CHAT_EMPTY_CONTENT", "invalid_response"),
        ("REPLY_RULE_BLOCKED", "reply_blocked"),
        ("CHAT_NEEDS_HUMAN", "needs_human"),
        ("FAQ_CLARIFY", "needs_clarification"),
    ] {
        assert_eq!(review_failure_state(code), Some(label));
    }
    assert_eq!(review_failure_state("LIVE_REVIEW_STALE"), None);
}

#[test]
fn review_wait_pumps_before_completion_and_stops_without_extra_dispatch() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let stopped = AtomicBool::new(false);
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let mut calls = 0;
    wait_for_review(&rx, &stopped, || {
        calls += 1;
        if calls == 1 {
            tx.try_send(()).unwrap();
        } else {
            stopped.store(true, Ordering::Release);
        }
    });
    assert_eq!(calls, 2);
    tx.try_send(()).unwrap();
    wait_for_review(&rx, &stopped, || panic!("stopped clock dispatched"));
}

#[test]
fn timing_keeps_child_offsets_unknown_and_queue_separate() {
    use std::time::{Duration, Instant};
    let at = Instant::now();
    let ms = Duration::from_millis;
    let t = ReplyTiming::new(7, Some(at), (at + ms(10), at + ms(110)), at + ms(135));
    assert_eq!((t.pending_ms, t.review_ms, t.queue_ms), (Some(10), 100, 25));
    assert!(t.tts_pcm_ms.is_none() && t.device_ms.is_none() && t.terminal_ms.is_none());
}

#[test]
fn review_spacing_only_accelerates_an_idle_burst() {
    assert_eq!(review_spacing(1, 0, false).as_secs(), 5);
    assert_eq!(review_spacing(2, 0, false).as_secs(), 2);
    assert_eq!(review_spacing(2, 0, true).as_secs(), 5);
    assert_eq!(review_spacing(3, 1, false).as_secs(), 5);
    assert_eq!(review_spacing(3, 2, false).as_secs(), 8);
    assert_eq!(review_spacing(3, 4, true).as_secs(), 8);
}

#[test]
fn voice_results_require_completion_and_preserve_source() {
    use ReplyOrigin::*;
    for (origin, expected) in [
        (Faq, "answered"),
        (Model, "model_answered"),
        (HumanFallback, "human_fallback"),
        (ModelFallback, "model_fallback"),
        (Thanks, "thanked"),
        (Welcome, "welcomed"),
    ] {
        let mut receipt = LiveVoiceView {
            busy: false,
            completed: true,
            code: "COMPLETED".into(),
        };
        assert_eq!(origin.result(&receipt), expected);
        receipt.completed = false;
        assert_eq!(origin.result(&receipt), "playback_failed");
        for code in ["SOFTWARE_STOPPED", "CANCELLED"] {
            receipt.code = code.into();
            assert_eq!(origin.result(&receipt), "playback_stopped");
        }
    }
}

#[test]
#[ignore = "one real configured LLM call; requires explicit acceptance data root"]
fn configured_chat_decision_once() {
    let root = std::env::var_os("NAI_CHAT_ACCEPTANCE_ROOT").expect("explicit test root");
    let data = open_data_root(Some(root.into())).unwrap();
    let config = active_text_model(&data).unwrap().expect("configured model");
    let op = nai_runtime_core::foundation::Operation::model_task(15000).unwrap();
    let decision = semantic::chat(
        config,
        "早安，主播".into(),
        vec![],
        String::new(),
        String::new(),
        None,
        op,
        None,
    )
    .unwrap();
    assert!(matches!(decision, semantic::ChatDecision::Reply { .. }));
}

#[test]
#[ignore = "one real configured LLM call for synthetic mixed-mode routing"]
fn configured_business_reference_once() {
    let root = std::env::var_os("NAI_CHAT_ACCEPTANCE_ROOT").expect("explicit test root");
    let data = open_data_root(Some(root.into())).unwrap();
    let config = active_text_model(&data).unwrap().expect("configured model");
    let op = nai_runtime_core::foundation::Operation::model_task(15000).unwrap();
    let decision = semantic::chat(
        config,
        "请问订单发出后怎么查看快递进度？".into(),
        vec![],
        String::new(),
        String::new(),
        Some(vec![
            "如何选择衣服尺码？".into(),
            "发货后如何查询订单物流？".into(),
        ]),
        op,
        None,
    )
    .unwrap();
    assert!(matches!(
        decision,
        semantic::ChatDecision::Business { id: Some(1) }
    ));
}

#[test]
fn imports_current_model_files_once_and_prefers_sqlite_after_reopen() {
    let root = tempfile::tempdir().unwrap();
    let data = DataRoot::open(root.path()).unwrap();
    let legacy = data.resolve("semantic-model.json").unwrap();
    std::fs::write(&legacy, r#"{"base_url":"http://127.0.0.1:11434/v1","model":"first","api_key_ref":"keyring:nai/test","deadline_ms":15000}"#).unwrap();
    let old = text_model_state(&data).unwrap().unwrap();
    assert_eq!(old["models"]["已保存模型"]["model"], "first");
    let mut next = old.clone();
    next["models"]["已保存模型"]["model"] = "database".into();
    persist_setting_state(&data, WorkbenchSetting::TextModels, Some(&old), &next).unwrap();
    let tts = data.resolve("tts-settings.json").unwrap();
    std::fs::write(
        &tts,
        r#"{"endpoint":"http://127.0.0.1:50000/v1","provider":{"audiocpp":{"model":"cosyvoice3","voice":"","language":"chinese"}}}"#,
    )
    .unwrap();
    let tts_initial = speech_model_state(&data).unwrap().unwrap();
    assert_eq!(tts_initial["active"], "audiocpp 默认");
    let reopened = DataRoot::open(root.path()).unwrap();
    assert_eq!(text_model_state(&reopened).unwrap().unwrap(), next);
    assert_eq!(speech_model_state(&reopened).unwrap().unwrap(), tts_initial);
    assert!(legacy.is_file() && tts.is_file());
}

#[test]
fn stopped_semantic_review_cannot_overwrite_a_later_operation() {
    use nai_runtime_core::foundation::Operation;
    let previous = Operation::model_task(1000).unwrap();
    let next = Operation::model_task(1000).unwrap();
    let mut inbox = LiveInbox {
        semantic: Some((1, previous.clone())),
        ..Default::default()
    };
    inbox.close();
    assert!(previous.check().is_err());
    inbox.semantic = Some((2, next.clone()));
    assert_eq!(inbox.finish_semantic(1), Err("LIVE_REVIEW_STALE"));
    next.check().unwrap();
    assert_eq!(inbox.finish_semantic(2), Ok(()));
    assert!(inbox.semantic.is_none());
}

#[test]
fn inbox_notification_coalesces_and_recovers_from_send_failure() {
    let clock = InboxClock::default();
    clock.notify(|| false);
    clock.notify(|| true);
    assert!(clock.pending.load(std::sync::atomic::Ordering::Acquire));
    clock.notify(|| panic!("duplicate signal while view suspended"));
    clock
        .pending
        .store(false, std::sync::atomic::Ordering::Release);
    clock.notify(|| true);
    assert!(clock.pending.load(std::sync::atomic::Ordering::Acquire));
}

#[test]
fn voice_receipt_requires_complete_positive_device_samples() {
    use nai_contracts::studio_audition::{Event as AudioEvent, Kind as AudioKind};
    let mut event = AudioEvent {
        kind: AudioKind::Completed as i32,
        code: "COMPLETED".into(),
        samples: Some(480),
        played_samples: Some(479),
        ..Default::default()
    };
    assert!(!LiveVoiceView::from(event.clone()).completed);
    event.played_samples = Some(480);
    assert!(LiveVoiceView::from(event.clone()).completed);
    event.busy = true;
    assert!(!LiveVoiceView::from(event).completed);
}

#[test]
fn safety_mute_and_takeover_are_independent_and_revoke_active_permit() {
    use super::*;
    let mut inbox = LiveInbox::default();
    let request = request_director_permit(&mut inbox, DirectorTask::Reply, false).unwrap();
    let permit = inbox
        .director
        .commit_grant(director_now(), request)
        .unwrap();
    assert_eq!(
        inbox.director.active_permit().map(|active| active.id),
        Some(permit.id)
    );
    let receipt = inbox.apply_safety(LiveSafetyAction::Mute);
    assert_eq!((receipt.muted, receipt.takeover), (true, false));
    assert!(inbox.director.active_permit().is_none());
    assert!(matches!(
        inbox.director.can_grant(director_now(), request),
        Err(DirectorError::Muted)
    ));
    let receipt = inbox.apply_safety(LiveSafetyAction::Takeover);
    assert_eq!((receipt.muted, receipt.takeover), (true, true));

    let mut takeover = LiveInbox::default();
    let receipt = takeover.apply_safety(LiveSafetyAction::Takeover);
    assert_eq!((receipt.muted, receipt.takeover), (false, true));
    assert_eq!(
        request_director_permit(&mut takeover, DirectorTask::Reply, false),
        Err("BUSY".into())
    );
}

#[test]
fn safety_resume_releases_both_latches_without_fabricating_a_permit() {
    use super::*;
    let mut inbox = LiveInbox::default();
    // Narration avoids reply-spacing throttling so the post-resume grant check
    // isolates the safety latches only.
    let request = request_director_permit(&mut inbox, DirectorTask::Narration, false).unwrap();
    let permit = inbox
        .director
        .commit_grant(director_now(), request)
        .unwrap();

    let receipt = inbox.apply_safety(LiveSafetyAction::Mute);
    assert_eq!((receipt.muted, receipt.takeover), (true, false));
    assert!(inbox.director.active_permit().is_none());
    let receipt = inbox.apply_safety(LiveSafetyAction::Takeover);
    assert_eq!((receipt.muted, receipt.takeover), (true, true));
    assert!(matches!(
        inbox.director.can_grant(director_now(), request),
        Err(DirectorError::Muted)
    ));

    let receipt = inbox.apply_safety(LiveSafetyAction::Resume);
    assert_eq!((receipt.muted, receipt.takeover), (false, false));
    assert!(inbox.director.active_permit().is_none());
    assert!(inbox.director.can_grant(director_now(), request).is_ok());
    let resumed = inbox
        .director
        .commit_grant(director_now(), request)
        .unwrap();
    assert_ne!(resumed.id, permit.id);

    // Resume is idempotent and never re-arms auto-speak or automatic voice.
    inbox.auto_speak = false;
    inbox.automatic_voice = false;
    let receipt = inbox.apply_safety(LiveSafetyAction::Resume);
    assert_eq!((receipt.muted, receipt.takeover), (false, false));
    assert!(!inbox.auto_speak);
    assert!(!inbox.automatic_voice);
}

#[test]
fn live_inbox_receives_stops_and_excludes_private_rehearsal() {
    let root = tempfile::tempdir().unwrap();
    let live = Live {
        controller: Mutex::default(),
        runtime: PathBuf::new(),
        data: Ok(DataRoot::open(root.path()).unwrap()),
        importing: Arc::default(),
        trial: Mutex::default(),
        live_inbox: Mutex::default(),
        error: Mutex::default(),
        drill: Mutex::default(),
        recording: Mutex::default(),
    };
    let idle = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
    assert!(!idle.listening && idle.comments.is_empty());
    assert!(!idle.smart_review && !idle.auto_speak);
    assert!(live_inbox_action(&live, LiveInboxAction::EnableAutoSpeak, None, None).is_err());
    assert_eq!(idle.address, "http://127.0.0.1:8796");
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let configured_url = format!("http://{address}");
    assert!(matches!(
        live_inbox_action(&live, LiveInboxAction::ConfigureAddress, None, Some("http://0.0.0.0:18876")),
        Err(reason) if reason == "BRIDGE_ADDRESS_INVALID"
    ));
    let applied = live_inbox_action(
        &live,
        LiveInboxAction::ConfigureAddress,
        None,
        Some(&configured_url),
    )
    .unwrap();
    assert_eq!(applied.address, configured_url);
    *live.live_inbox.lock().unwrap() = LiveInbox::default();
    let started = live_inbox_action(&live, LiveInboxAction::Start, None, None).unwrap();
    assert_eq!(started.address, configured_url);
    assert!(started.listening);
    assert!(matches!(
        live_inbox_action(&live, LiveInboxAction::ConfigureAddress, None, Some("http://127.0.0.1:18876")),
        Err(reason) if reason == "BRIDGE_ADDRESS_ACTIVE"
    ));
    use std::io::Write;
    let send = |body: &str| {
        let mut client = std::net::TcpStream::connect(address).unwrap();
        client
            .set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .unwrap();
        write!(client, "POST /api/danmaku HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        let (_, json) = response.split_once("\r\n\r\n").unwrap();
        serde_json::from_str::<serde_json::Value>(json).unwrap()
    };
    assert_eq!(
        send(r#"{"platform":"抖音","content":"直播页样例"}"#)["queued"],
        true
    );
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let mut event = serde_json::json!({
        "version": 1, "source": "danmaku", "platform": "抖音", "kind": "join",
        "room": "room1", "generation": 1, "event_id": "entry1", "occurred_at_ms": unix,
        "nick": "示例", "uid": "same-viewer"
    });
    assert_eq!(send(&event.to_string())["queued"], true);
    event["kind"] = "gift".into();
    event["event_id"] = "gift1".into();
    event["gift_item"] = "小心心".into();
    event["gift_num"] = 7.into();
    event["settled"] = true.into();
    assert_eq!(send(&event.to_string())["queued"], true);
    assert_eq!(send(&event.to_string())["reason"], "duplicate");
    event["generation"] = 2.into();
    assert_eq!(send(&event.to_string())["reason"], "scope_mismatch");
    let changed_name = serde_json::json!({
        "platform":"抖音", "content":"之后的互动", "nick":"改名",
        "uid":"same-viewer", "room":"room1", "generation":1
    });
    assert_eq!(send(&changed_name.to_string())["queued"], true);
    let other_user = serde_json::json!({
        "platform":"抖音", "content":"之后的互动", "nick":"改名",
        "uid":"other-viewer", "room":"room1", "generation":1
    });
    assert_eq!(send(&other_user.to_string())["queued"], true);
    let connected = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
    assert!(connected.listening);
    assert_eq!(connected.comments[0].event.content, "直播页样例");
    let rows = serde_json::to_value(&connected.comments).unwrap();
    assert_eq!(rows[1]["kind"], "join");
    assert_eq!(rows[2]["gift_num"], 7);
    assert_eq!(rows[3]["previous_activity"]["joins"], 1);
    assert_eq!(rows[3]["previous_activity"]["gift_units"], 7);
    assert!(rows[3].get("uid").is_none());
    assert!(rows[4].get("previous_activity").is_none());

    {
        let mut inbox = live.live_inbox.lock().unwrap();
        inbox
            .save_conversation_preferences(
                &live,
                ConversationPreferences {
                    remember_gifters: true,
                    ..ConversationPreferences::default()
                },
            )
            .unwrap();
        inbox.refresh_gift_memory(&live).unwrap();
        assert!(
            live.data
                .as_ref()
                .unwrap()
                .workbench_setting(WorkbenchSetting::ViewerGiftMemory)
                .unwrap()
                .is_none()
        );
    }
    event["generation"] = 1.into();
    event["event_id"] = "gift-after-opt-in".into();
    assert_eq!(send(&event.to_string())["queued"], true);
    {
        let mut inbox = live.live_inbox.lock().unwrap();
        inbox.refresh_gift_memory(&live).unwrap();
        let data = DataRoot::open(root.path()).unwrap();
        let stored = data
            .workbench_setting(WorkbenchSetting::ViewerGiftMemory)
            .unwrap()
            .unwrap();
        let body = stored.to_string();
        assert!(
            !body.contains("same-viewer") && !body.contains("小心心") && !body.contains("room1")
        );
        let memory: viewer_memory::GiftMemory = serde_json::from_value(stored).unwrap();
        let now = viewer_memory::wall_time_ms().unwrap();
        assert!(memory.active(&viewer_memory::viewer_key("room1", "same-viewer"), now));
        assert!(!memory.active(&viewer_memory::viewer_key("room2", "same-viewer"), now));
    }
    let faq_path = root.path().join("confirmed-faq.json");
    fs::write(&faq_path, r#"{"version":1,"revision":1,"entries":[{"question":"直播页样例","answer":"测试答复","confirmed":true},{"question":"之后的互动","answer":"第二条答复","confirmed":true}]}"#).unwrap();
    *live.controller.lock().unwrap() = Some(SelectedSession {
        controller: None,
        profile: PathBuf::new(),
        _profile_files: Vec::new(),
        faq: confirmed_faq::load(&faq_path),
        memory: confirmed_faq::Memory::default(),
    });
    live_inbox_action(&live, LiveInboxAction::StartVoice, None, None).unwrap();
    let gift_id = connected.comments[2].event.id;
    let gift = live_inbox_action(&live, LiveInboxAction::PreviewGift, Some(gift_id), None).unwrap();
    let gift_review = gift.review.unwrap();
    assert!(gift_review.gift);
    assert!(gift_review.answer.contains("小心心"));
    assert!(live_inbox_action(&live, LiveInboxAction::PreviewGift, Some(gift_id), None).is_err());
    let enabled_gifts =
        live_inbox_action(&live, LiveInboxAction::EnableAutoGifts, None, None).unwrap();
    assert!(enabled_gifts.auto_gifts);
    assert!(
        !advance_auto_social(&live),
        "must leave the manual gift candidate untouched"
    );
    let disabled_gifts =
        live_inbox_action(&live, LiveInboxAction::DisableAutoGifts, None, None).unwrap();
    assert!(!disabled_gifts.auto_gifts && disabled_gifts.review.is_some());
    live.live_inbox.lock().unwrap().reviews.clear();
    let join_id = connected.comments[1].event.id;
    let welcome =
        live_inbox_action(&live, LiveInboxAction::PreviewWelcome, Some(join_id), None).unwrap();
    assert!(
        welcome
            .review
            .as_ref()
            .is_some_and(|review| review.welcome && review.answer.contains("示例"))
    );
    let enabled_welcome =
        live_inbox_action(&live, LiveInboxAction::EnableAutoWelcome, None, None).unwrap();
    assert!(enabled_welcome.auto_welcome && !enabled_welcome.auto_gifts);
    assert!(!advance_auto_social(&live));
    live_inbox_action(&live, LiveInboxAction::DisableAutoWelcome, None, None).unwrap();
    let enabled_follow =
        live_inbox_action(&live, LiveInboxAction::EnableAutoFollow, None, None).unwrap();
    assert!(enabled_follow.auto_follow && !enabled_follow.auto_like);
    let enabled_likes =
        live_inbox_action(&live, LiveInboxAction::EnableAutoLikes, None, None).unwrap();
    assert!(enabled_likes.auto_like && enabled_likes.auto_follow);
    let disabled_follow =
        live_inbox_action(&live, LiveInboxAction::DisableAutoFollow, None, None).unwrap();
    assert!(!disabled_follow.auto_follow && disabled_follow.auto_like);
    live_inbox_action(&live, LiveInboxAction::DisableAutoLikes, None, None).unwrap();
    live.live_inbox.lock().unwrap().reviews.clear();
    let enabled = live_inbox_action(&live, LiveInboxAction::EnableSmart, None, None).unwrap();
    assert!(enabled.smart_review && !enabled.auto_speak);
    let snapshot = live_inbox_action(&live, LiveInboxAction::Tick, None, None).unwrap();
    assert!(
        snapshot.review.is_none(),
        "snapshot must not run a decision"
    );
    tauri::async_runtime::block_on(advance_inbox(&live));
    let reviewed = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
    assert_eq!(reviewed.review.as_ref().unwrap().answer, "测试答复");
    assert_eq!(
        serde_json::to_value(&reviewed.comments).unwrap()[0]["state"],
        "candidate"
    );
    assert!(reviewed.voice.is_none());
    assert!(reviewed.review.as_ref().unwrap().review_window.is_some());
    pump_ready_voice(&live);
    {
        let mut inbox = live.live_inbox.lock().unwrap();
        assert!(inbox.reviews.is_occupied() && inbox.voice.is_none());
        inbox.auto_speak = true;
        inbox.spoken_event = Some((999, ReplyOrigin::Faq));
        dispatch_review(&live, &mut inbox, std::time::Instant::now());
        assert!(inbox.reviews.is_occupied() && inbox.voice.is_none());
        inbox.spoken_event = None;
        inbox.auto_speak = false;
    }
    live.live_inbox.lock().unwrap().last_smart_review = None;
    tauri::async_runtime::block_on(advance_smart_review(&live));
    let reviewed = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
    assert_eq!(reviewed.queued_reviews, 1);
    assert_eq!(reviewed.review.as_ref().unwrap().answer, "测试答复");
    assert_eq!(
        serde_json::to_value(&reviewed.comments).unwrap()[3]["state"],
        "queued_review"
    );
    live.live_inbox
        .lock()
        .unwrap()
        .reviews
        .current_mut()
        .unwrap()
        .event
        .expires = std::time::Instant::now();
    let promoted = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
    assert_eq!(promoted.queued_reviews, 0);
    assert_eq!(promoted.review.as_ref().unwrap().answer, "第二条答复");
    let disabled = live_inbox_action(&live, LiveInboxAction::DisableSmart, None, None).unwrap();
    assert!(!disabled.smart_review && !disabled.auto_speak && disabled.review.is_none());
    let event = connected.comments[0].event.clone();
    let now = std::time::Instant::now();
    let candidate = LiveReview {
        review_window: None,
        id: 1,
        comment_id: event.id,
        revision: 1,
        answer: "测试答复".into(),
        event,
        round: 2,
        epoch: 3,
        request_sequence: 4,
        voice_only: false,
        semantic_question: None,
        origin: ReplyOrigin::Faq,
        conversation: false,
        gift: false,
        welcome: false,
        follow: false,
        like: false,
        social_members: Vec::new(),
        smart_managed: false,
    };
    assert!(candidate.matches(1, 3, 4, 2, now));
    assert!(!candidate.matches(2, 3, 4, 2, now));
    assert!(!candidate.matches(1, 4, 4, 2, now));
    assert!(!candidate.matches(1, 3, 5, 2, now));
    assert!(!candidate.matches(1, 3, 4, 3, now));
    assert!(!candidate.matches(1, 3, 4, 2, candidate.event.expires));
    live.live_inbox.lock().unwrap().reviews.set(candidate);
    live.live_inbox.lock().unwrap().voice_mode = true;
    assert_eq!(
        live_action(&live, |_| panic!("AV callback must not run")),
        Err("LIVE_VOICE_ACTIVE".into())
    );
    live.controller.lock().unwrap().as_mut().unwrap().faq =
        Ok(confirmed_faq::ConfirmedFaq::default());
    let chat = live_inbox_action(&live, LiveInboxAction::StartChat, None, None).unwrap();
    assert!(chat.conversation && chat.voice_mode && chat.listening);
    assert!(chat.review.is_none() && chat.comments.is_empty());
    assert!(!chat.smart_review && !chat.auto_speak);
    live.controller.lock().unwrap().as_mut().unwrap().faq = confirmed_faq::load(&faq_path);
    let mixed = live_inbox_action(&live, LiveInboxAction::StartMixed, None, None).unwrap();
    assert!(mixed.mixed && mixed.conversation && mixed.voice_mode && !mixed.auto_speak);
    assert_eq!(
        send(r#"{"platform":"抖音","content":"直播页样例"}"#)["queued"],
        true
    );
    live_inbox_action(&live, LiveInboxAction::EnableSmart, None, None).unwrap();
    tauri::async_runtime::block_on(advance_smart_review(&live));
    let mixed = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
    assert!(
        mixed
            .review
            .is_some_and(|candidate| !candidate.conversation && candidate.answer == "测试答复")
    );
    for index in 0..=DirectorPolicy::DEFAULT.spoken_queue_limit {
        let comment = serde_json::json!({
            "platform": "抖音", "content": "直播页样例", "uid": format!("queue-{index}"),
        });
        assert_eq!(send(&comment.to_string())["queued"], true);
        live.live_inbox.lock().unwrap().last_smart_review = None;
        tauri::async_runtime::block_on(advance_smart_review(&live));
    }
    let full = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
    assert!(full.review_queue_full);
    assert_eq!(
        full.queued_reviews,
        DirectorPolicy::DEFAULT.spoken_queue_limit
    );
    let rows = serde_json::to_value(&full.comments).unwrap();
    assert_eq!(rows.as_array().unwrap().last().unwrap()["state"], "pending");
    live.live_inbox
        .lock()
        .unwrap()
        .reviews
        .current_mut()
        .unwrap()
        .event
        .expires = std::time::Instant::now();
    let freed = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
    assert!(!freed.review_queue_full);
    assert_eq!(
        freed.queued_reviews,
        DirectorPolicy::DEFAULT.spoken_queue_limit - 1
    );
    assert_eq!(freed.review.unwrap().comment_id, full.comments[1].event.id);
    live.live_inbox.lock().unwrap().last_smart_review = None;
    tauri::async_runtime::block_on(advance_smart_review(&live));
    assert!(
        live_inbox_action(&live, LiveInboxAction::Status, None, None)
            .unwrap()
            .review_queue_full
    );
    let stopped = live_inbox_action(&live, LiveInboxAction::Stop, None, None).unwrap();
    assert!(
        !stopped.listening
            && !stopped.voice_mode
            && stopped.comments.is_empty()
            && stopped.review.is_none()
            && stopped.queued_reviews == 0
            && !stopped.review_queue_full
    );
    {
        let mut inbox = live.live_inbox.lock().unwrap();
        inbox.conversation = true;
        inbox.smart_review = true;
        inbox
            .save_conversation_preferences(
                &live,
                ConversationPreferences {
                    mode: ConversationMode::Mixed,
                    persona: "  简洁友好  ".into(),
                    remember_gifters: false,
                    ..ConversationPreferences::default()
                },
            )
            .unwrap();
        assert!(!inbox.smart_review);
        let mut reopened = LiveInbox::default();
        reopened.load_conversation_preferences(&live).unwrap();
        let prefs = reopened.conversation_preferences.unwrap();
        assert!(matches!(prefs.mode, ConversationMode::Mixed));
        assert_eq!(prefs.persona, "简洁友好");
        assert!(
            inbox
                .save_conversation_preferences(
                    &live,
                    ConversationPreferences {
                        mode: ConversationMode::Business,
                        persona: "字".repeat(241),
                        remember_gifters: false,
                        ..ConversationPreferences::default()
                    }
                )
                .is_err()
        );
        inbox.close();
    }
    live.trial.lock().unwrap().enter().unwrap();
    assert!(matches!(
        live_inbox_action(&live, LiveInboxAction::Start, None, None),
        Err(error) if error == "TRIAL_ACTIVE"
    ));
    assert!(
        !live_inbox_action(&live, LiveInboxAction::Stop, None, None)
            .unwrap()
            .listening
    );
}

#[test]
fn status_ignores_a_held_trial_lock_while_listening_changes_wait() {
    let root = tempfile::tempdir().unwrap();
    let live = Live {
        controller: Mutex::default(),
        runtime: PathBuf::new(),
        data: Ok(DataRoot::open(root.path()).unwrap()),
        importing: Arc::default(),
        trial: Mutex::default(),
        live_inbox: Mutex::default(),
        error: Mutex::default(),
        drill: Mutex::default(),
        recording: Mutex::default(),
    };
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    let configured_url = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let held = live.trial.lock().unwrap();
    // A trial transition merely in flight must not surface as `BUSY` on the
    // read/stop paths that never consult the rehearsal state.
    let status = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
    assert!(!status.listening);
    assert!(
        !live_inbox_action(&live, LiveInboxAction::Tick, None, None)
            .unwrap()
            .listening
    );
    assert!(
        !live_inbox_action(&live, LiveInboxAction::Stop, None, None)
            .unwrap()
            .listening
    );
    // Actions that consult the rehearsal stay serialized with it.
    for action in [
        LiveInboxAction::Start,
        LiveInboxAction::ConfigureAddress,
        LiveInboxAction::EnableSmart,
    ] {
        assert!(
            matches!(
                live_inbox_action(&live, action, None, Some(&configured_url)),
                Err(ref reason) if reason == "BUSY"
            ),
            "expected BUSY while the trial lock is held"
        );
    }
    drop(held);
    let applied = live_inbox_action(
        &live,
        LiveInboxAction::ConfigureAddress,
        None,
        Some(&configured_url),
    )
    .unwrap();
    assert_eq!(applied.address, configured_url);
}

#[test]
fn enable_smart_reports_trial_active_inside_trial() {
    let root = tempfile::tempdir().unwrap();
    let live = Live {
        controller: Mutex::default(),
        runtime: PathBuf::new(),
        data: Ok(DataRoot::open(root.path()).unwrap()),
        importing: Arc::default(),
        trial: Mutex::default(),
        live_inbox: Mutex::default(),
        error: Mutex::default(),
        drill: Mutex::default(),
        recording: Mutex::default(),
    };
    live.trial.lock().unwrap().enter().unwrap();
    for (action, label) in [
        (LiveInboxAction::EnableSmart, "enable_smart"),
        (LiveInboxAction::EnableAutoSpeak, "enable_auto_speak"),
    ] {
        assert!(
            matches!(
                live_inbox_action(&live, action, None, None),
                Err(ref reason) if reason == "TRIAL_ACTIVE"
            ),
            "expected TRIAL_ACTIVE for {label} while rehearsal is open"
        );
    }
    assert!(
        !live_inbox_action(&live, LiveInboxAction::Status, None, None)
            .unwrap()
            .listening
    );
}

#[test]
fn narration_splits_on_sentence_marks_and_merges_beyond_limit() {
    assert!(split_narration("  \n ").is_empty());
    assert_eq!(split_narration("只有一句"), vec!["只有一句".to_owned()]);
    assert_eq!(
        split_narration("第一句。第二句！第三句?\n\n第四句；"),
        vec![
            "第一句。".to_owned(),
            "第二句！".to_owned(),
            "第三句?".to_owned(),
            "第四句；".to_owned()
        ]
    );
    let long = "句。".repeat(NARRATION_SENTENCE_LIMIT + 2);
    let split = split_narration(&long);
    assert_eq!(split.len(), NARRATION_SENTENCE_LIMIT);
    assert_eq!(split.last().unwrap().chars().count(), 3 * 2);
}

#[test]
fn narration_waits_for_replies_audit_and_device() {
    let mut inbox = LiveInbox::default();
    assert!(!narration_ready(&inbox, false));
    inbox.narration = Some(Narration {
        sentences: vec!["一句。".into()],
        next: 0,
        current: None,
        failure: None,
        source: NarrationSource::Plain,
    });
    assert!(narration_ready(&inbox, false));
    assert!(!narration_ready(&inbox, true));
    inbox.narration.as_mut().unwrap().failure = Some("TTS_FAILED".into());
    assert!(!narration_ready(&inbox, false));
    inbox.narration.as_mut().unwrap().failure = None;
    inbox.smart_inflight = Some(1);
    assert!(!narration_ready(&inbox, false));
    inbox.smart_inflight = None;
    inbox.reviews.push(LiveReview {
        review_window: None,
        id: 1,
        comment_id: 1,
        revision: 1,
        answer: "答复".into(),
        event: danmaku_bridge::Comment::pending(1),
        round: 0,
        epoch: 0,
        request_sequence: 0,
        voice_only: true,
        semantic_question: None,
        origin: ReplyOrigin::Faq,
        conversation: false,
        gift: false,
        welcome: false,
        follow: false,
        like: false,
        social_members: Vec::new(),
        smart_managed: true,
    });
    // A queued review no longer starves the mainline indefinitely; bounded
    // interaction protection is arbitrated by LiveDirector instead.
    assert!(narration_ready(&inbox, false));
}

#[test]
fn begin_audio_validates_text_and_excludes_busy_sessions() {
    let root = tempfile::tempdir().unwrap();
    let live = Live {
        controller: Mutex::default(),
        runtime: PathBuf::new(),
        data: Ok(DataRoot::open(root.path()).unwrap()),
        importing: Arc::default(),
        trial: Mutex::default(),
        live_inbox: Mutex::default(),
        error: Mutex::default(),
        drill: Mutex::default(),
        recording: Mutex::default(),
    };
    assert_eq!(
        begin_audio_live(&live, "  ".into()),
        Err("TEXT_INVALID".into())
    );
    let oversized = "字".repeat(1025);
    assert_eq!(
        begin_audio_live(&live, oversized),
        Err("TEXT_INVALID".into())
    );
    assert_eq!(
        begin_audio_live(&live, "大家好。".into()),
        Err("CONFIG_REQUIRED".into())
    );
    live.live_inbox.lock().unwrap().narration = Some(Narration {
        sentences: vec!["一句。".into()],
        next: 0,
        current: None,
        failure: None,
        source: NarrationSource::Plain,
    });
    assert_eq!(
        begin_audio_live(&live, "大家好。".into()),
        Err("LIVE_VOICE_ACTIVE".into())
    );
    assert_eq!(
        live_action(&live, |_| panic!("AV callback must not run")),
        Err("LIVE_VOICE_ACTIVE".into())
    );
    live.trial.lock().unwrap().enter().unwrap();
    live.live_inbox.lock().unwrap().narration = None;
    assert_eq!(
        begin_audio_live(&live, "大家好。".into()),
        Err("TRIAL_ACTIVE".into())
    );
    // Trial guard precedes candidate resolution; rejection must not refresh or
    // persist the narrative library state.
    assert_eq!(begin_program_live(&live), Err("TRIAL_ACTIVE".into()));
    assert!(
        live.data
            .as_ref()
            .unwrap()
            .workbench_setting(WorkbenchSetting::NarrativeLibrary)
            .unwrap()
            .is_none()
    );
}

#[test]
fn program_start_entry_guard_does_not_mask_library_state_with_voice_active() {
    let root = tempfile::tempdir().unwrap();
    let live = Live {
        controller: Mutex::default(),
        runtime: PathBuf::new(),
        data: Ok(DataRoot::open(root.path()).unwrap()),
        importing: Arc::default(),
        trial: Mutex::default(),
        live_inbox: Mutex::default(),
        error: Mutex::default(),
        drill: Mutex::default(),
        recording: Mutex::default(),
    };
    live.live_inbox.lock().unwrap().narration = Some(Narration {
        sentences: vec!["一句。".into()],
        next: 0,
        current: None,
        failure: None,
        source: NarrationSource::Plain,
    });
    // The slot-occupancy guard still applies to the general narration entry.
    assert_eq!(narration_available(&live), Err("LIVE_VOICE_ACTIVE".into()));
    // `begin_program_live` must reach library resolution: the entry guard does
    // not mask library state with LIVE_VOICE_ACTIVE (next stop: CONFIG_REQUIRED).
    assert_eq!(
        narration_entry_available(&live),
        Err("CONFIG_REQUIRED".into())
    );
    assert_eq!(begin_program_live(&live), Err("CONFIG_REQUIRED".into()));
    // Trial occupancy remains the first rejection even when the slot is busy.
    live.trial.lock().unwrap().enter().unwrap();
    assert_eq!(begin_program_live(&live), Err("TRIAL_ACTIVE".into()));
}

#[test]
fn conversation_defaults_are_mixed_and_auto_fallback() {
    let prefs = ConversationPreferences::default();
    assert!(matches!(prefs.mode, ConversationMode::Mixed));
    assert!(
        prefs.speak_refusal,
        "LLM failures must speak a fallback by default"
    );
    let legacy: ConversationPreferences = serde_json::from_str("{}").unwrap();
    assert!(matches!(legacy.mode, ConversationMode::Mixed));
    assert!(legacy.speak_refusal);
}

#[test]
fn llm_failure_stages_refusal_candidate_instead_of_needs_human() {
    let bridge = danmaku_bridge::Bridge::test_bridge(vec![danmaku_bridge::Comment::pending(9)]);
    let mut inbox = LiveInbox {
        bridge: Some(bridge),
        conversation_preferences: Some(ConversationPreferences::default()),
        ..Default::default()
    };
    assert!(stage_llm_fallback(&mut inbox, 9, std::time::Instant::now()));
    let review = inbox.reviews.take().expect("fallback staged");
    assert_eq!(review.origin, ReplyOrigin::ModelFallback);
    assert_eq!(review.comment_id, 9);
    assert!(review.conversation && review.smart_managed);
    assert_eq!(review.answer, DEFAULT_REFUSAL);
    assert!(inbox.bridge.as_ref().is_some_and(|bridge| bridge.running()));
}

#[test]
fn reply_rules_validate_bounds_and_guard_output() {
    let prefs = ConversationPreferences::default();
    assert!(prefs.reply_permitted(&"字".repeat(96)));
    assert!(prefs.reply_permitted("正常回复"));
    assert_eq!(prefs.refusal_text(), DEFAULT_REFUSAL);

    let limited = ConversationPreferences {
        max_reply_chars: Some(16),
        ..Default::default()
    }
    .normalize()
    .unwrap();
    assert!(limited.reply_permitted(&"字".repeat(16)));
    assert!(!limited.reply_permitted(&"字".repeat(17)));

    let blocked = ConversationPreferences {
        blocked_words: vec![" 加微信 ".into(), "加微信".into(), "刷单".into()],
        ..Default::default()
    }
    .normalize()
    .unwrap();
    assert_eq!(
        blocked.blocked_words,
        vec!["加微信".to_owned(), "刷单".to_owned()]
    );
    assert!(!blocked.reply_permitted("请加微信有优惠"));
    assert!(blocked.blocks("私聊加微信"));
    assert!(!blocked.blocks("正常使用"));

    assert!(
        ConversationPreferences {
            max_reply_chars: Some(97),
            ..Default::default()
        }
        .normalize()
        .is_err()
    );
    assert!(
        ConversationPreferences {
            max_reply_chars: Some(15),
            ..Default::default()
        }
        .normalize()
        .is_err()
    );
    assert!(
        ConversationPreferences {
            rules: "字".repeat(481),
            ..Default::default()
        }
        .normalize()
        .is_err()
    );
    assert!(
        ConversationPreferences {
            refusal: "字".repeat(97),
            ..Default::default()
        }
        .normalize()
        .is_err()
    );
    assert!(
        ConversationPreferences {
            blocked_words: vec!["词".repeat(33)],
            ..Default::default()
        }
        .normalize()
        .is_err()
    );
    let custom = ConversationPreferences {
        refusal: "稍后请主播解答。".into(),
        speak_refusal: true,
        ..Default::default()
    }
    .normalize()
    .unwrap();
    assert_eq!(custom.refusal_text(), "稍后请主播解答。");
}

#[test]
fn policy_revisions_reject_stale_writes_and_persist() {
    let root = tempfile::tempdir().unwrap();
    let live = Live {
        controller: Mutex::default(),
        runtime: PathBuf::new(),
        data: Ok(DataRoot::open(root.path()).unwrap()),
        importing: Arc::default(),
        trial: Mutex::default(),
        live_inbox: Mutex::default(),
        error: Mutex::default(),
        drill: Mutex::default(),
        recording: Mutex::default(),
    };
    let mut inbox = LiveInbox::default();
    inbox.bridge_address(&live).unwrap();
    inbox.load_policy_revisions(&live).unwrap();
    let view = live_inbox_view(&inbox, std::time::Instant::now()).unwrap();
    assert_eq!((view.conversation_revision, view.gift_revision), (0, 0));

    // Every save must name the revision its draft was based on.
    assert_eq!(
        inbox.apply_conversation_preferences(&live, ConversationPreferences::default(), None),
        Err("POLICY_REVISION_REQUIRED".into())
    );
    let first = ConversationPreferences {
        mode: ConversationMode::Business,
        ..ConversationPreferences::default()
    };
    assert_eq!(
        inbox.apply_conversation_preferences(&live, first.clone(), Some(0)),
        Ok(1)
    );
    // Saving an identical policy is idempotent and keeps the revision.
    assert_eq!(
        inbox.apply_conversation_preferences(&live, first.clone(), Some(1)),
        Ok(1)
    );
    // A stale draft is refused and cannot overwrite the newer value.
    let second = ConversationPreferences {
        mode: ConversationMode::Chat,
        ..ConversationPreferences::default()
    };
    assert_eq!(
        inbox.apply_conversation_preferences(&live, second.clone(), Some(0)),
        Err("POLICY_REVISION_STALE".into())
    );
    let stored = DataRoot::open(root.path())
        .unwrap()
        .workbench_setting(WorkbenchSetting::ConversationPreferences)
        .unwrap()
        .unwrap();
    let stored: ConversationPreferences = serde_json::from_value(stored).unwrap();
    assert!(matches!(stored.mode, ConversationMode::Business));
    assert_eq!(
        inbox.apply_conversation_preferences(&live, second, Some(1)),
        Ok(2)
    );

    // The gift policy has its own revision so editing one form never
    // invalidates a draft of the other.
    let policy = gift_thanks::Policy::default();
    assert_eq!(
        inbox.apply_gift_policy(&live, policy.clone(), None),
        Err("POLICY_REVISION_REQUIRED".into())
    );
    assert_eq!(
        inbox.apply_gift_policy(&live, policy.clone(), Some(0)),
        Ok(0)
    );
    let changed: gift_thanks::Policy = serde_json::from_value(serde_json::json!({
        "priority_gifts": [],
        "ordinary": "谢谢{昵称}送来的{礼物}！！",
        "priority": "{昵称}，谢谢你送来的{礼物}，这份支持我收到了！"
    }))
    .unwrap();
    assert_eq!(
        inbox.apply_gift_policy(&live, changed.clone(), Some(0)),
        Ok(1)
    );
    assert_eq!(
        inbox.apply_gift_policy(&live, changed.clone(), Some(1)),
        Ok(1)
    );
    assert_eq!(
        inbox.apply_gift_policy(&live, changed.clone(), Some(0)),
        Err("POLICY_REVISION_STALE".into())
    );
    assert_eq!(
        inbox.apply_gift_policy(&live, policy.clone(), Some(1)),
        Ok(2)
    );
    assert_eq!(
        inbox.load_policy_revisions(&live).unwrap(),
        PolicyRevisions {
            conversation: 2,
            gift: 2
        }
    );

    // A reopened inbox reads the persisted revisions back from the data root.
    let mut reopened = LiveInbox::default();
    assert!(reopened.policy_revisions.is_none());
    assert_eq!(
        reopened.load_policy_revisions(&live).unwrap(),
        PolicyRevisions {
            conversation: 2,
            gift: 2
        }
    );
    reopened.bridge_address(&live).unwrap();
    let view = live_inbox_view(&reopened, std::time::Instant::now()).unwrap();
    assert_eq!((view.conversation_revision, view.gift_revision), (2, 2));
}

#[test]
fn policy_revision_mode_applies_to_next_decision_without_interrupting_in_flight() {
    let root = tempfile::tempdir().unwrap();
    let live = Live {
        controller: Mutex::default(),
        runtime: PathBuf::new(),
        data: Ok(DataRoot::open(root.path()).unwrap()),
        importing: Arc::default(),
        trial: Mutex::default(),
        live_inbox: Mutex::default(),
        error: Mutex::default(),
        drill: Mutex::default(),
        recording: Mutex::default(),
    };
    let mut inbox = LiveInbox::default();
    inbox.bridge_address(&live).unwrap();
    inbox.load_conversation_preferences(&live).unwrap();
    inbox.load_policy_revisions(&live).unwrap();
    assert_eq!(
        inbox.conversation_preferences.as_ref().unwrap().mode,
        ConversationMode::Mixed
    );

    // Apply Business before any session runs: there is no routing to change yet.
    let mut applied = inbox.conversation_preferences.clone().unwrap();
    applied.mode = ConversationMode::Business;
    assert_eq!(
        inbox.apply_conversation_preferences(&live, applied.clone(), Some(0)),
        Ok(1)
    );
    assert!(!inbox.conversation && !inbox.mixed);

    // Avatar mode binds its own mixed routing; a saved mode revision must not
    // rewrite that binding.
    inbox.conversation = true;
    inbox.mixed = true;
    inbox.smart_review = true;
    inbox.auto_speak = true;
    let mut chat = applied.clone();
    chat.mode = ConversationMode::Chat;
    assert_eq!(
        inbox.apply_conversation_preferences(&live, chat.clone(), Some(1)),
        Ok(2)
    );
    assert!(inbox.conversation && inbox.mixed);
    assert!(inbox.smart_review && inbox.auto_speak);

    // A live voice session in Chat mode with playback and candidates in flight.
    let candidate = |id: u32, smart_managed: bool, gift: bool| LiveReview {
        review_window: None,
        id,
        comment_id: id,
        revision: 0,
        answer: "测试答复".into(),
        event: danmaku_bridge::Comment::pending(id),
        round: 0,
        epoch: 0,
        request_sequence: 0,
        voice_only: true,
        semantic_question: None,
        origin: ReplyOrigin::Faq,
        conversation: false,
        gift,
        welcome: false,
        follow: false,
        like: false,
        social_members: Vec::new(),
        smart_managed,
    };
    let now = std::time::Instant::now();
    inbox.voice_mode = true;
    inbox.conversation = true;
    inbox.mixed = false;
    inbox.auto_gifts = true;
    inbox.automatic_gift_in_flight = true;
    inbox.automatic_voice = true;
    inbox.spoken_event = Some((7, ReplyOrigin::Faq));
    inbox.recent_chat.push_back("上一轮回答".to_owned());
    inbox.narration = Some(Narration {
        sentences: vec!["讲稿".into()],
        next: 0,
        current: None,
        failure: None,
        source: NarrationSource::Plain,
    });
    inbox.enqueue_smart_review(candidate(11, true, false), now);
    inbox.enqueue_smart_review(candidate(12, true, false), now);
    assert_eq!(inbox.reviews.current().map(|review| review.id), Some(11));
    assert_eq!(inbox.reviews.queued_len(), 1);
    let request = request_director_permit(&mut inbox, DirectorTask::Reply, true).unwrap();
    let permit = inbox
        .director
        .commit_grant(director_now(), request)
        .unwrap();
    let epoch = inbox.director.epoch();

    // Switching to Business is applied to the routing flags for the next
    // judgement; in-flight playback, judged candidates and runtime switches
    // stay exactly as they were.
    let mut business = chat.clone();
    business.mode = ConversationMode::Business;
    assert_eq!(
        inbox.apply_conversation_preferences(&live, business.clone(), Some(2)),
        Ok(3)
    );
    assert!(!inbox.conversation && !inbox.mixed);
    assert!(inbox.voice_mode && inbox.smart_review && inbox.auto_speak);
    assert!(inbox.auto_gifts && inbox.automatic_voice && inbox.automatic_gift_in_flight);
    assert_eq!(inbox.spoken_event, Some((7, ReplyOrigin::Faq)));
    assert_eq!(inbox.reviews.current().map(|review| review.id), Some(11));
    assert_eq!(inbox.reviews.queued_len(), 1);
    assert_eq!(inbox.recent_chat.len(), 1);
    assert!(inbox.narration.is_some());
    assert_eq!(inbox.director.epoch(), epoch);
    assert_eq!(
        inbox.director.active_permit().map(|active| active.id),
        Some(permit.id)
    );

    // A stale draft cannot switch routing or overwrite the persisted mode.
    let mut mixed = business.clone();
    mixed.mode = ConversationMode::Mixed;
    assert_eq!(
        inbox.apply_conversation_preferences(&live, mixed.clone(), Some(2)),
        Err("POLICY_REVISION_STALE".into())
    );
    assert!(!inbox.conversation && !inbox.mixed);
    assert_eq!(
        inbox.load_policy_revisions(&live).unwrap(),
        PolicyRevisions {
            conversation: 3,
            gift: 0
        }
    );
    let stored = DataRoot::open(root.path())
        .unwrap()
        .workbench_setting(WorkbenchSetting::ConversationPreferences)
        .unwrap()
        .unwrap();
    let stored: ConversationPreferences = serde_json::from_value(stored).unwrap();
    assert_eq!(stored.mode, ConversationMode::Business);

    // Applying Mixed on the current revision switches routing again without
    // touching the director permit or the in-flight state.
    assert_eq!(
        inbox.apply_conversation_preferences(&live, mixed.clone(), Some(3)),
        Ok(4)
    );
    assert!(inbox.conversation && inbox.mixed);
    assert_eq!(inbox.spoken_event, Some((7, ReplyOrigin::Faq)));
    assert!(inbox.smart_review && inbox.auto_speak && inbox.automatic_voice);
    assert_eq!(inbox.reviews.current().map(|review| review.id), Some(11));
    assert_eq!(inbox.reviews.queued_len(), 1);
    assert_eq!(inbox.director.epoch(), epoch);
    assert_eq!(
        inbox.director.active_permit().map(|active| active.id),
        Some(permit.id)
    );

    // A gift revision clears a pending social preview (stale wording) but
    // never interrupts in-flight playback or the conversation routing.
    inbox.reviews.set(candidate(21, false, true));
    let policy = gift_thanks::Policy::default();
    assert_eq!(
        inbox.apply_gift_policy(&live, policy.clone(), Some(0)),
        Ok(0)
    );
    let changed: gift_thanks::Policy = serde_json::from_value(serde_json::json!({
        "priority_gifts": [],
        "ordinary": "谢谢{昵称}送来的{礼物}！！",
        "priority": "{昵称}，谢谢你送来的{礼物}，这份支持我收到了！"
    }))
    .unwrap();
    assert_eq!(
        inbox.apply_gift_policy(&live, changed.clone(), Some(0)),
        Ok(1)
    );
    assert!(
        !inbox.reviews.is_occupied(),
        "pending social preview must be cleared"
    );
    assert!(inbox.smart_review && inbox.auto_speak && inbox.automatic_voice);
    assert!(inbox.automatic_gift_in_flight && inbox.auto_gifts);
    assert_eq!(inbox.spoken_event, Some((7, ReplyOrigin::Faq)));
    assert!(inbox.conversation && inbox.mixed);
    assert_eq!(inbox.director.epoch(), epoch);
    assert_eq!(
        inbox.director.active_permit().map(|active| active.id),
        Some(permit.id)
    );
    assert_eq!(
        inbox.load_policy_revisions(&live).unwrap(),
        PolicyRevisions {
            conversation: 4,
            gift: 1
        }
    );

    // Changing the host style keeps the documented behavior (pauses smart
    // processing, clears recent chat and smart candidates) and keeps the
    // applied routing mode.
    inbox.reviews.set(candidate(31, true, false));
    inbox.reviews.push(candidate(32, true, false));
    let mut style = mixed.clone();
    style.persona = "更活泼".into();
    assert_eq!(
        inbox.apply_conversation_preferences(&live, style.clone(), Some(4)),
        Ok(5)
    );
    assert!(!inbox.smart_review && !inbox.auto_speak);
    assert!(!inbox.automatic_voice);
    assert!(inbox.recent_chat.is_empty());
    assert!(inbox.reviews.is_empty());
    assert!(inbox.conversation && inbox.mixed);
    assert_eq!(
        inbox.load_policy_revisions(&live).unwrap(),
        PolicyRevisions {
            conversation: 5,
            gift: 1
        }
    );

    let mut reopened = LiveInbox::default();
    assert_eq!(
        reopened.load_policy_revisions(&live).unwrap(),
        PolicyRevisions {
            conversation: 5,
            gift: 1
        }
    );
    reopened.load_conversation_preferences(&live).unwrap();
    let prefs = reopened.conversation_preferences.unwrap();
    assert_eq!(prefs.mode, ConversationMode::Mixed);
    assert_eq!(prefs.persona, "更活泼");
}
