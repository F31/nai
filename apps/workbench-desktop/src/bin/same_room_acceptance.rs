use super::*;
use std::time::{Duration, Instant};

#[test]
#[ignore = "requires active local danmaku stream with real chat, no model calls"]
fn real_desktop_passive_inbox() {
    let root = tempfile::tempdir().unwrap();
    let live = Live {
        controller: Mutex::new(None),
        runtime: root.path().to_owned(),
        data: Ok(DataRoot::open(root.path()).unwrap()),
        importing: Arc::default(),
        trial: Mutex::default(),
        live_inbox: Mutex::default(),
        error: Mutex::default(),
        drill: Mutex::default(),
        recording: Mutex::default(),
    };
    let act = |action| live_inbox_action(&live, action, None, None).unwrap();
    let start = act(LiveInboxAction::Start);
    assert!(start.listening && start.direct);
    let began = Instant::now();
    let received = loop {
        let view = act(LiveInboxAction::Status);
        assert!(!view.smart_review && !view.auto_speak && !view.avatar_auto);
        let rows = serde_json::to_value(&view.comments).unwrap();
        let chats = rows
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| {
                row["display"]["kind"] == "Chat"
                    && row["display"]["body"]
                        .as_str()
                        .is_some_and(|s| !s.trim().is_empty())
            })
            .count();
        if view.stream_connected && chats > 0 {
            println!(
                "port={:?} rows={} chats={chats}",
                view.stream_port,
                view.comments.len()
            );
            break true;
        }
        if began.elapsed() >= Duration::from_secs(45) {
            break false;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    assert!(!act(LiveInboxAction::Stop).listening);
    assert!(received, "no visible direct chat within 45 seconds");
}

#[test]
#[ignore = "operator-authorized real room and local voice device"]
fn real_same_room_voice_receipt_and_stop() {
    let root = PathBuf::from(std::env::var_os("NAI_SAME_ROOM_ROOT").expect("验收数据目录"));
    let tts = root.join("tts.json");
    fs::write(
        &tts,
        serde_json::to_vec(&serde_json::json!({
            "endpoint": "http://127.0.0.1:8080/v1",
            "provider": {"audiocpp": {"model": "cosyvoice3", "voice": "", "language": "chinese"}},
            "deadline_ms": 30000,
            "max_samples": 480000
        }))
        .unwrap(),
    )
    .unwrap();
    let profile = root.join("session.json");
    fs::write(
        &profile,
        serde_json::to_vec(&serde_json::json!({"tts_config":tts})).unwrap(),
    )
    .unwrap();
    let faq = confirmed_faq::compile(serde_json::from_value(serde_json::json!({
        "version": 1, "revision": 1, "entries": [
            {"question":"请做一次纯语音完播测试","answer":"你好，这是数字人直播。","confirmed":true},
            {"question":"请做一次纯语音中途停止测试","answer":"你好，这是数字人直播。","confirmed":true}
        ]
    })).unwrap()).unwrap();
    let live = Live {
        controller: Mutex::new(Some(SelectedSession {
            controller: None,
            profile,
            _profile_files: Vec::new(),
            faq: Ok(faq),
            memory: confirmed_faq::Memory::default(),
        })),
        runtime: root.clone(),
        data: Ok(DataRoot::open(&root).unwrap()),
        importing: Arc::default(),
        trial: Mutex::default(),
        live_inbox: Mutex::default(),
        error: Mutex::default(),
        drill: Mutex::default(),
        recording: Mutex::default(),
    };
    let started = live_inbox_action(&live, LiveInboxAction::StartVoice, None, None).unwrap();
    assert!(started.direct && started.listening && started.voice_mode);
    // 生产宿主启动节目时会开启智能审核准入（问句优先、队列满时让位非问句），
    // 这里显式启用同一准入策略，避免高流量房间下测试问句被普通聊天挤满丢弃。
    live.live_inbox
        .lock()
        .unwrap()
        .bridge
        .as_ref()
        .unwrap()
        .smart_admission(Some(&[]));
    let session = Instant::now();
    let log = |stage, phase, result: serde_json::Value| {
        println!(
            "{}",
            serde_json::json!({"stage":stage,"phase":phase,"ms":session.elapsed().as_millis(),"result":result})
        );
    };
    let stop_only = std::env::var_os("NAI_SAME_ROOM_STOP_ONLY").is_some();
    for (phase, question) in [
        (1, "请做一次纯语音完播测试？"),
        (2, "请做一次纯语音中途停止测试？"),
    ] {
        if stop_only && phase == 1 {
            continue;
        }
        log(
            "waiting_for_operator_comment",
            phase,
            serde_json::Value::Null,
        );
        let deadline = Instant::now() + Duration::from_secs(600);
        let (id, review) = loop {
            if Instant::now() >= deadline {
                let summary = {
                    let guard = live.live_inbox.lock().unwrap();
                    guard.bridge.as_ref().map(|bridge| {
                        let stats = bridge.stats();
                        let rows =
                            serde_json::to_value(bridge.recent(Instant::now()).unwrap()).unwrap();
                        let chats: Vec<String> = rows
                            .as_array()
                            .map(|rows| {
                                rows.iter()
                                    .filter(|row| row["display"]["kind"] == "Chat")
                                    .filter_map(|row| {
                                        row["display"]["body"].as_str().map(str::to_owned)
                                    })
                                    .take(8)
                                    .collect()
                            })
                            .unwrap_or_default();
                        serde_json::json!({
                            "dropped_chat": stats.dropped_chat,
                            "grouped_chat": stats.grouped_chat,
                            "repeated_chat": stats.repeated_chat,
                            "filtered": stats.filtered,
                            "recent_chats": chats,
                        })
                    })
                };
                if let Some(summary) = summary {
                    log("waiting_timeout", phase, summary);
                }
                panic!("did not observe the authorized test comment");
            }
            let now = Instant::now();
            // 只取仍可预览的候选：已过期（含早于本阶段到达、等不到本阶段而被 TTL 淘汰）的旧行不再匹配，
            // 避免拿旧评论去 Preview 得到 BRIDGE_COMMENT_STALE 而误判失败。
            let candidate = live
                .live_inbox
                .lock()
                .unwrap()
                .bridge
                .as_ref()
                .unwrap()
                .recent(now)
                .unwrap()
                .into_iter()
                .find(|row| {
                    row.event.expires > now
                        && confirmed_faq::key(&row.event.content) == confirmed_faq::key(question)
                });
            let Some(row) = candidate else {
                std::thread::sleep(Duration::from_millis(40));
                continue;
            };
            let id = row.event.id;
            match live_inbox_action(&live, LiveInboxAction::Preview, Some(id), None) {
                Ok(preview) => break (id, preview.review.unwrap()),
                Err(reason)
                    if matches!(
                        reason.as_str(),
                        "BUSY" | "BRIDGE_COMMENT_STALE" | "LIVE_REVIEW_STALE"
                    ) =>
                {
                    log(
                        "review_retry",
                        phase,
                        serde_json::json!({"event_id": id, "reason": reason}),
                    );
                    std::thread::sleep(Duration::from_millis(40));
                }
                Err(reason) => panic!("preview failed: {reason}"),
            }
        };
        log("received", phase, serde_json::json!({"event_id": id}));
        assert_eq!(review.revision, 1);
        log(
            "exact_faq_review",
            phase,
            serde_json::json!({"revision":review.revision}),
        );
        live_inbox_action(&live, LiveInboxAction::Confirm, Some(review.id), None).unwrap();
        let deadline = Instant::now() + Duration::from_secs(38);
        let mut stop_at = None;
        loop {
            assert!(Instant::now() < deadline, "waiting on device receipt");
            let event = live
                .live_inbox
                .lock()
                .unwrap()
                .voice
                .as_ref()
                .unwrap()
                .status();
            if event.played_samples.unwrap_or(0) > 0 && phase == 2 && stop_at.is_none() {
                log(
                    "stop_after_device_samples",
                    phase,
                    serde_json::json!({"played":event.played_samples}),
                );
                stop_at = Some(Instant::now());
                live_inbox_action(&live, LiveInboxAction::Stop, None, None).unwrap();
            }
            if !event.busy {
                log(
                    "terminal_device_receipt",
                    phase,
                    serde_json::json!({
                        "code":event.code,"samples":event.samples,"played":event.played_samples,
                        "stop_ms":stop_at.map(|at| at.elapsed().as_millis()),
                    }),
                );
                if phase == 1 {
                    assert!(LiveVoiceView::from(event).completed);
                } else {
                    assert!(stop_at.is_some() && event.code == "SOFTWARE_STOPPED");
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
        // libtest 下没有宿主时钟泵（run_inbox_clock），需手动结算本阶段的场控许可与播报结果；
        // 否则第二阶段 Confirm 会因上一阶段许可仍占用（场控 SlotBusy → BUSY）被拒。
        live.live_inbox.lock().unwrap().settle_voice();
    }
    let ended = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
    assert!(!ended.listening && ended.comments.is_empty());
}
