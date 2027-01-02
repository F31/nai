use base64::Engine as _;
use nai_contracts::workbench::WorkbenchError as Error;
use nai_llm_openai::audiocpp::AudiocppVoice;
use nai_llm_openai::cosyvoice::{self, Config, Delivery, ProviderSpec};
use nai_runtime_core::foundation::Operation;
use std::io::{Cursor, Read, Write as _};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn voice(model: &str, voice: &str, streaming: bool) -> AudiocppVoice {
    AudiocppVoice {
        model: model.into(),
        voice: voice.into(),
        language: "chinese".into(),
        streaming,
    }
}

fn config(url: String, voice_of: &str) -> Config {
    config_of(url, voice("cosyvoice3", voice_of, false), Delivery::Auto)
}

fn config_of(url: String, provider_voice: AudiocppVoice, delivery: Delivery) -> Config {
    Config {
        endpoint: url,
        deadline_ms: 2000,
        max_samples: 480000,
        lookahead: Default::default(),
        delivery,
        provider: ProviderSpec::Audiocpp(provider_voice),
    }
}

fn wav(sample_rate: u32, samples: &[i16]) -> Vec<u8> {
    let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

fn pcm(samples: usize) -> Vec<u8> {
    (0..samples as i16).flat_map(|n| n.to_le_bytes()).collect()
}

fn delta(bytes: &[u8]) -> String {
    format!(
        "data: {}\n\n",
        serde_json::json!({
            "type": "speech.audio.delta",
            "audio": base64::engine::general_purpose::STANDARD.encode(bytes),
        })
    )
}

fn receipt() -> String {
    "data: {\"type\":\"speech.audio.done\",\"timing\":{}}\n\n".into()
}

fn terminator() -> &'static str {
    "data: [DONE]\n\n"
}

/// SSE response written as one chunked body (tiny_http frames it itself).
fn sse_response<R: Read>(body: R) -> tiny_http::Response<R> {
    tiny_http::Response::new(
        tiny_http::StatusCode(200),
        vec![
            tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"text/event-stream"[..]).unwrap(),
        ],
        body,
        None,
        None,
    )
}

#[test]
fn audiocpp_variant_sends_oneshot_body_and_delivers_pcm() {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", server.server_addr());
    let worker = std::thread::spawn(move || {
        let mut r = server
            .recv_timeout(Duration::from_secs(4))
            .unwrap()
            .unwrap();
        assert_eq!(r.url(), "/v1/audio/speech");
        assert!(!r.headers().iter().any(|h| h.field.equiv("Authorization")));
        let mut body = String::new();
        r.as_reader().read_to_string(&mut body).unwrap();
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["model"], "cosyvoice3");
        assert_eq!(value["voice"], "");
        assert_eq!(value["input"], "test");
        assert_eq!(value["language"], "chinese");
        assert_eq!(value["response_format"], "wav");
        let bytes = wav(24_000, &(0..4800).map(|n| n as i16).collect::<Vec<_>>());
        r.respond(tiny_http::Response::from_data(bytes)).unwrap();
        assert!(
            server
                .recv_timeout(Duration::from_millis(100))
                .unwrap()
                .is_none()
        );
    });
    let mut accepted = Vec::new();
    let summary = cosyvoice::stream(
        &config(url, ""),
        "test",
        Operation::model_task(15000).unwrap(),
        |part| {
            accepted.extend_from_slice(part);
            Ok(())
        },
    )
    .unwrap();
    worker.join().unwrap();
    assert_eq!(summary.samples, 4800);
    assert_eq!(accepted.len(), 9600);
    assert_eq!(summary.first_pcm_ms, summary.transport_eof_ms);
}

#[test]
fn canonical_rate_and_sample_limits_are_enforced() {
    let rate = 16_000u32;
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", server.server_addr());
    let worker = std::thread::spawn(move || {
        let r = server
            .recv_timeout(Duration::from_secs(4))
            .unwrap()
            .unwrap();
        r.respond(tiny_http::Response::from_data(wav(rate, &[1, 2, 3, 4])))
            .unwrap();
    });
    let result = cosyvoice::stream(
        &config(url, ""),
        "test",
        Operation::model_task(15000).unwrap(),
        |_| Ok(()),
    );
    worker.join().unwrap();
    assert!(matches!(result, Err(Error::ProtocolError)));
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", server.server_addr());
    let worker = std::thread::spawn(move || {
        let r = server
            .recv_timeout(Duration::from_secs(4))
            .unwrap()
            .unwrap();
        r.respond(tiny_http::Response::from_data(wav(24_000, &[1; 4800])))
            .unwrap();
    });
    let mut limited = config(url, "");
    limited.max_samples = 2400;
    let mut issues = Vec::new();
    let result = cosyvoice::stream_observed(
        &limited,
        "test",
        Operation::model_task(15000).unwrap(),
        |_| Ok(()),
        |code| issues.push(code),
    );
    worker.join().unwrap();
    assert!(matches!(result, Err(Error::ResourceExhausted)));
    assert_eq!(issues, ["TTS_SAMPLE_LIMIT"]);
}

#[test]
fn old_shape_configs_fail_to_parse() {
    // The retired dual-option shape with request-scoped reference fields is
    // rejected at parse time, never silently mapped.
    let legacy = serde_json::json!({
        "endpoint": "http://127.0.0.1:50000/v1",
        "reference_file": "voice.wav",
        "prompt_text": "<|endofprompt|>",
        "deadline_ms": 2000,
        "max_samples": 480000,
        "audiocpp": {"model": "cosyvoice3", "voice": "", "language": "chinese"}
    });
    assert!(serde_json::from_value::<Config>(legacy).is_err());
    // The tagged provider is the only accepted shape.
    let current = serde_json::json!({
        "endpoint": "http://127.0.0.1:50000/v1",
        "deadline_ms": 2000,
        "max_samples": 480000,
        "provider": {"audiocpp": {"model": "cosyvoice3", "voice": "", "language": "chinese"}}
    });
    let parsed: Config = serde_json::from_value(current).unwrap();
    assert!(matches!(parsed.provider, ProviderSpec::Audiocpp(_)));
    // An unknown provider variant is rejected, never coerced.
    let unknown = serde_json::json!({
        "endpoint": "http://127.0.0.1:50000/v1",
        "deadline_ms": 2000,
        "max_samples": 480000,
        "provider": {"unknown": {"model": "m", "voice": "", "language": "chinese"}}
    });
    assert!(serde_json::from_value::<Config>(unknown).is_err());
    // A payload field the variant does not declare is rejected.
    let extra = serde_json::json!({
        "endpoint": "http://127.0.0.1:50000/v1",
        "deadline_ms": 2000,
        "max_samples": 480000,
        "provider": {"audiocpp": {"model": "cosyvoice3", "voice": "", "language": "chinese", "extra": 1}}
    });
    assert!(serde_json::from_value::<Config>(extra).is_err());
    // Two variants at once cannot parse; dispatch order never picks silently.
    let both = serde_json::json!({
        "endpoint": "http://127.0.0.1:50000/v1",
        "deadline_ms": 2000,
        "max_samples": 480000,
        "provider": {
            "audiocpp": {"model": "cosyvoice3", "voice": "", "language": "chinese"},
            "qwen": {"model": "qwen", "voice": "vivian", "language": "chinese"}
        }
    });
    assert!(serde_json::from_value::<Config>(both).is_err());
}

#[test]
fn wait_idle_reports_health_only() {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", server.server_addr());
    let worker = std::thread::spawn(move || {
        let r = server
            .recv_timeout(Duration::from_secs(4))
            .unwrap()
            .unwrap();
        assert_eq!(r.url(), "/health");
        r.respond(tiny_http::Response::from_string(
            serde_json::json!({"status":"ok"}).to_string(),
        ))
        .unwrap();
    });
    assert_eq!(
        cosyvoice::wait_idle(&config(url, ""), Operation::model_task(15000).unwrap()),
        Ok(())
    );
    worker.join().unwrap();
    assert!(
        cosyvoice::wait_idle(
            &config("http://127.0.0.1:1/v1".into(), ""),
            Operation::model_task(15000).unwrap(),
        )
        .is_err()
    );
}

#[test]
fn check_holds_the_voices_rule() {
    for (table, voice, expected) in [
        (serde_json::json!([]), "", Ok(())),
        (serde_json::json!([]), "named", Err(Error::InvalidArgument)),
        (serde_json::json!(["named"]), "named", Ok(())),
        (
            serde_json::json!(["named"]),
            "other",
            Err(Error::CapabilityUnavailable),
        ),
    ] {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", server.server_addr());
        let table = table.clone();
        let worker = std::thread::spawn(move || {
            for path in ["/health", "/v1/audio/voices"] {
                let r = server
                    .recv_timeout(Duration::from_secs(4))
                    .unwrap()
                    .unwrap();
                assert_eq!(r.url(), path);
                let body = if path == "/health" {
                    serde_json::json!({"status":"ok"}).to_string()
                } else {
                    serde_json::json!({"voices": table}).to_string()
                };
                r.respond(tiny_http::Response::from_string(body)).unwrap();
            }
        });
        let selected = AudiocppVoice {
            model: "cosyvoice3".into(),
            voice: voice.into(),
            language: "chinese".into(),
            streaming: false,
        };
        assert_eq!(selected.check(&url, 30_000), expected);
        worker.join().unwrap();
    }
}

/// Minimal HTTP/1.1 request reader for a raw listener: headers plus the exact
/// `Content-Length` body, so the reply can be written in manually spaced
/// pieces (the fake server crate buffers its chunked output).
fn accept_request(listener: &std::net::TcpListener) -> (std::net::TcpStream, String) {
    let (mut stream, _) = listener.accept().unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        let n = stream.read(&mut chunk).unwrap();
        assert!(n > 0, "connection closed before the request header");
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|window| window == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let headers = String::from_utf8_lossy(&buf[..header_end]).to_ascii_lowercase();
    let length: usize = headers
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .map(|value| value.trim().parse().unwrap())
        .unwrap_or(0);
    while buf.len() < header_end + length {
        let n = stream.read(&mut chunk).unwrap();
        assert!(n > 0, "connection closed before the request body");
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = String::from_utf8_lossy(&buf[header_end..header_end + length]).into_owned();
    (stream, body)
}

#[test]
fn a_declared_streaming_entry_delivers_each_delta_before_the_receipt() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let (ack_tx, ack_rx) = mpsc::channel::<()>();
    let (seen_tx, seen_rx) = mpsc::channel::<serde_json::Value>();
    let first = pcm(1920);
    let second = pcm(1920);
    let (first_sent, second_sent) = (first.clone(), second.clone());
    let worker = std::thread::spawn(move || {
        let (mut stream, body) = accept_request(&listener);
        seen_tx.send(serde_json::from_str(&body).unwrap()).unwrap();
        let head = delta(&first_sent);
        let rest = format!("{}{}{}", delta(&second_sent), receipt(), terminator());
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            head.len() + rest.len()
        )
        .unwrap();
        stream.write_all(head.as_bytes()).unwrap();
        stream.flush().unwrap();
        // The receipt is only written after the client acknowledged the first
        // delta, so the stream cannot complete unless that delta arrived first.
        ack_rx
            .recv_timeout(Duration::from_secs(4))
            .expect("client did not accept the first delta before completion");
        stream.write_all(rest.as_bytes()).unwrap();
        stream.flush().unwrap();
    });
    let mut accepted = Vec::new();
    let summary = cosyvoice::stream_observed(
        &config_of(url, voice("qwen3-base-stream", "", true), Delivery::Auto),
        "test",
        Operation::model_task(15000).unwrap(),
        |part: &[u8]| {
            if accepted.is_empty() {
                ack_tx.send(()).unwrap();
            }
            accepted.extend_from_slice(part);
            Ok(())
        },
        |_| {},
    )
    .unwrap();
    worker.join().unwrap();
    let request = seen_rx.recv_timeout(Duration::from_secs(4)).unwrap();
    assert_eq!(request["model"], "qwen3-base-stream");
    assert_eq!(request["voice"], "");
    assert_eq!(request["input"], "test");
    assert_eq!(request["language"], "chinese");
    assert_eq!(request["response_format"], "pcm");
    assert_eq!(request["stream_format"], "sse");
    // 20 s budget = 250 frames plus the overrun margin.
    assert_eq!(request["max_tokens"], 275);
    assert_eq!(summary.samples, 3840);
    assert_eq!(accepted.len(), 3840 * 2);
    assert_eq!(accepted[..3840], first[..]);
    assert_eq!(accepted[3840..], second[..]);
}

#[test]
fn a_forced_streaming_request_on_an_undeclared_entry_is_refused_before_the_provider() {
    // Nothing listens here, so reaching any transport would end differently.
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", server.server_addr());
    let outcome = cosyvoice::stream_observed(
        &config_of(url, voice("cosyvoice3", "", false), Delivery::Streaming),
        "test",
        Operation::model_task(15000).unwrap(),
        |_| Ok(()),
        |_| {},
    );
    assert_eq!(outcome.err(), Some(Error::InvalidArgument));
    assert!(
        server
            .recv_timeout(Duration::from_millis(150))
            .unwrap()
            .is_none()
    );
}

#[test]
fn an_offline_server_rejection_returns_no_audio() {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", server.server_addr());
    let worker = std::thread::spawn(move || {
        let r = server
            .recv_timeout(Duration::from_secs(4))
            .unwrap()
            .unwrap();
        let body = r#"{"error":{"message":"speech streaming requires a model configured with mode=streaming"}}"#;
        // The live server reports this rejection as a 500, not a 4xx.
        r.respond(
            tiny_http::Response::from_string(body)
                .with_status_code(500)
                .with_header(
                    tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..])
                        .unwrap(),
                ),
        )
        .unwrap();
    });
    let mut accepted = 0usize;
    let outcome = cosyvoice::stream(
        &config_of(url, voice("cosyvoice3", "", true), Delivery::Auto),
        "test",
        Operation::model_task(15000).unwrap(),
        |_: &[u8]| {
            accepted += 1;
            Ok(())
        },
    );
    worker.join().unwrap();
    assert_eq!(outcome.err(), Some(Error::OutcomeUnknown));
    assert_eq!(accepted, 0);
}

fn sse_roundtrip(body: String) -> Result<(cosyvoice::Summary, Vec<u8>), Error> {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", server.server_addr());
    let worker = std::thread::spawn(move || {
        if let Ok(Some(r)) = server.recv_timeout(Duration::from_secs(4)) {
            r.respond(sse_response(Cursor::new(body.into_bytes())))
                .unwrap();
        }
    });
    let mut accepted = Vec::new();
    let outcome = cosyvoice::stream(
        &config_of(url, voice("qwen3-base-stream", "", true), Delivery::Auto),
        "test",
        Operation::model_task(15000).unwrap(),
        |part: &[u8]| {
            accepted.extend_from_slice(part);
            Ok(())
        },
    );
    worker.join().unwrap();
    outcome.map(|summary| (summary, accepted))
}

#[test]
fn malformed_or_truncated_streams_fail_closed() {
    let frame = pcm(1920);
    let one = delta(&frame);
    let odd = base64::engine::general_purpose::STANDARD.encode([1u8, 2, 3]);
    let cases: Vec<(String, Option<Error>)> = vec![
        // Transport EOF before the receipt: a dropped connection must never
        // look like a finished sentence.
        (one.clone(), Some(Error::ProtocolError)),
        (
            format!("{one}data: not-json\n\n{}", receipt()),
            Some(Error::ProtocolError),
        ),
        (
            format!(
                "{one}data: {{\"type\":\"speech.audio.delta\",\"audio\":\"%%%\"}}\n\n{one}{}",
                receipt()
            ),
            Some(Error::ProtocolError),
        ),
        (
            format!(
                "data: {{\"type\":\"speech.audio.delta\",\"audio\":\"{odd}\"}}\n\n{}",
                receipt()
            ),
            Some(Error::ProtocolError),
        ),
        (
            format!(
                "{one}{}data: {{\"type\":\"speech.audio.delta\",\"audio\":\"{}\"}}\n\n{}",
                receipt(),
                base64::engine::general_purpose::STANDARD.encode([0u8, 0]),
                terminator()
            ),
            Some(Error::ProtocolError),
        ),
        (
            format!("{one}data: {{\"type\":\"error\",\"error\":{{}}}}\n\n"),
            Some(Error::ProtocolError),
        ),
        // Terminator without a receipt, and a receipt without any audio.
        (format!("{one}{}", terminator()), Some(Error::ProtocolError)),
        (
            format!("{}{}", receipt(), terminator()),
            Some(Error::ProtocolError),
        ),
        (format!("{one}{}{}", receipt(), terminator()), None),
        // An event this transport never asked for carries no audio and does
        // not break an otherwise intact stream.
        (
            format!(
                "{one}data: {{\"type\":\"speech.text.delta\",\"delta\":\"hi\"}}\n\n{}{}",
                receipt(),
                terminator()
            ),
            None,
        ),
    ];
    for (body, expected) in cases {
        let outcome = sse_roundtrip(body.clone());
        match expected {
            Some(error) => assert_eq!(outcome.err(), Some(error), "{body:?}"),
            None => assert!(outcome.is_ok(), "{body:?}: {:?}", outcome.as_ref().err()),
        }
    }
}

#[test]
fn a_non_event_stream_response_is_a_protocol_fault() {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", server.server_addr());
    let worker = std::thread::spawn(move || {
        let r = server
            .recv_timeout(Duration::from_secs(4))
            .unwrap()
            .unwrap();
        r.respond(tiny_http::Response::from_string("{}")).unwrap();
    });
    let outcome = cosyvoice::stream(
        &config_of(url, voice("qwen3-base-stream", "", true), Delivery::Auto),
        "test",
        Operation::model_task(15000).unwrap(),
        |_: &[u8]| Ok(()),
    );
    worker.join().unwrap();
    assert_eq!(outcome.err(), Some(Error::ProtocolError));
}

#[test]
fn exceeding_the_configured_sample_budget_reports_the_fixed_issue_code() {
    let frame = vec![0u8; 1920];
    let body = format!(
        "{}{}{}{}{}",
        delta(&frame),
        delta(&frame),
        delta(&frame),
        receipt(),
        terminator()
    );
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", server.server_addr());
    let worker = std::thread::spawn(move || {
        let r = server
            .recv_timeout(Duration::from_secs(4))
            .unwrap()
            .unwrap();
        r.respond(sse_response(Cursor::new(body.into_bytes())))
            .unwrap();
    });
    let mut bounded = config_of(url, voice("qwen3-base-stream", "", true), Delivery::Auto);
    bounded.max_samples = 1920;
    let mut accepted = 0usize;
    let mut issues = Vec::new();
    let outcome = cosyvoice::stream_observed(
        &bounded,
        "test",
        Operation::model_task(15000).unwrap(),
        |part: &[u8]| {
            accepted += part.len();
            Ok(())
        },
        |code| issues.push(code),
    );
    worker.join().unwrap();
    assert_eq!(outcome.err(), Some(Error::ResourceExhausted));
    assert_eq!(issues, ["TTS_SAMPLE_LIMIT"]);
    assert_eq!(accepted, 2 * 1920);
}

#[test]
fn a_sealed_entry_keeps_the_complete_clip_transport_when_streaming_is_declared() {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", server.server_addr());
    let (seen_tx, seen_rx) = mpsc::channel::<serde_json::Value>();
    let worker = std::thread::spawn(move || {
        let mut request = server
            .recv_timeout(Duration::from_secs(4))
            .unwrap()
            .unwrap();
        assert_eq!(request.url(), "/v1/audio/speech");
        let mut body = String::new();
        request.as_reader().read_to_string(&mut body).unwrap();
        seen_tx.send(serde_json::from_str(&body).unwrap()).unwrap();
        let clip = wav(24_000, &(0..4800).map(|n| n as i16).collect::<Vec<_>>());
        request
            .respond(tiny_http::Response::from_data(clip))
            .unwrap();
    });
    let mut accepted = Vec::new();
    let summary = cosyvoice::sealed_observed(
        &config_of(url, voice("qwen3-base-stream", "", true), Delivery::Auto),
        "test",
        Operation::model_task(15000).unwrap(),
        |part: &[u8]| {
            accepted.extend_from_slice(part);
            Ok(())
        },
        |_| {},
    )
    .unwrap();
    worker.join().unwrap();
    let request = seen_rx.recv_timeout(Duration::from_secs(4)).unwrap();
    assert_eq!(request["response_format"], "wav");
    assert!(request.get("stream_format").is_none());
    assert!(request.get("max_tokens").is_none());
    assert_eq!(summary.samples, 4800);
    assert_eq!(accepted.len(), 9600);
    // The complete clip was already in hand when the first block was released.
    assert_eq!(summary.first_pcm_ms, summary.transport_eof_ms);
}

#[test]
fn check_verifies_the_declared_streaming_model_mode() {
    for (mode, expected) in [
        ("streaming", Ok(())),
        ("offline", Err(Error::CapabilityUnavailable)),
    ] {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", server.server_addr());
        let worker = std::thread::spawn(move || {
            for path in ["/health", "/v1/audio/voices", "/v1/models"] {
                let r = server
                    .recv_timeout(Duration::from_secs(4))
                    .unwrap()
                    .unwrap();
                assert_eq!(r.url(), path);
                let body = match path {
                    "/health" => serde_json::json!({"status":"ok"}).to_string(),
                    "/v1/audio/voices" => serde_json::json!({"voices":[]}).to_string(),
                    _ => serde_json::json!({
                        "object": "list",
                        "data": [
                            {"id": "other", "mode": "offline"},
                            {"id": "qwen3-base-stream", "mode": mode},
                        ],
                    })
                    .to_string(),
                };
                r.respond(tiny_http::Response::from_string(body)).unwrap();
            }
        });
        let declared = voice("qwen3-base-stream", "", true);
        assert_eq!(declared.check(&url, 30_000), expected);
        worker.join().unwrap();
    }
}

#[test]
#[ignore = "requires the live qwen3 streaming service (127.0.0.1:50004)"]
fn live_streaming_entry_yields_pcm_before_completion() {
    let endpoint = std::env::var("NAI_TTS_STREAM_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:50004/v1".into());
    let mut live = config_of(
        endpoint,
        voice("qwen3-base-stream", "", true),
        Delivery::Auto,
    );
    live.deadline_ms = 30_000;
    let started = Instant::now();
    let mut parts = 0usize;
    let mut bytes = 0usize;
    let mut first_delta = None;
    let outcome = cosyvoice::stream(
        &live,
        "你好，这是流式语音合成测试。",
        Operation::model_task(30_000).unwrap(),
        |part: &[u8]| {
            first_delta.get_or_insert(started.elapsed());
            parts += 1;
            bytes += part.len();
            Ok(())
        },
    );
    let first = first_delta.expect("no audio delta reached the sink");
    let wall_ms = started.elapsed().as_millis();
    match outcome {
        Ok(summary) => {
            assert!(
                parts > 1,
                "expected incremental deltas, got {parts} part(s)"
            );
            assert_eq!(bytes as u64, summary.samples * 2);
            assert!(summary.first_pcm_ms <= summary.complete_ms);
            println!(
                "live streaming: complete parts={parts} samples={} audio_ms={} first_delta_at_ms={} complete_ms={} wall_ms={wall_ms}",
                summary.samples,
                summary.samples * 1000 / 24_000,
                first.as_millis(),
                summary.complete_ms
            );
        }
        Err(Error::ResourceExhausted) => {
            // Qwen3-TTS does not reliably emit EOS. Generation stops at the
            // requested frame bound, and the budget check turns the overrun
            // into a loud verdict instead of silently accepting a run-on clip.
            assert!(
                parts > 1,
                "expected incremental deltas, got {parts} part(s)"
            );
            println!(
                "live streaming: over-budget parts={parts} samples={} audio_ms={} first_delta_at_ms={} wall_ms={wall_ms}",
                bytes / 2,
                (bytes / 2) * 1000 / 24_000,
                first.as_millis()
            );
        }
        Err(error) => panic!("unexpected streaming outcome: {error:?}"),
    }
}

#[test]
#[ignore = "requires the live qwen3 streaming service (127.0.0.1:50004) and cosyvoice3 (127.0.0.1:8080)"]
fn live_check_accepts_the_streaming_model_and_rejects_an_offline_declaration() {
    let streaming = std::env::var("NAI_TTS_STREAM_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:50004/v1".into());
    let offline = std::env::var("NAI_TTS_OFFLINE_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:8080/v1".into());
    assert_eq!(
        voice("qwen3-base-stream", "", true).check(&streaming, 30_000),
        Ok(())
    );
    // The offline entry is a valid complete-clip provider ...
    assert_eq!(
        voice("cosyvoice3", "", false).check(&offline, 30_000),
        Ok(())
    );
    // ... but the same model must not be declared streaming.
    assert_eq!(
        voice("cosyvoice3", "", true).check(&offline, 30_000),
        Err(Error::CapabilityUnavailable)
    );
}
