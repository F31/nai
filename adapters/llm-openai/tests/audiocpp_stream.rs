use nai_contracts::workbench::WorkbenchError as Error;
use nai_llm_openai::audiocpp::AudiocppVoice;
use nai_llm_openai::cosyvoice::{self, Config, ProviderSpec};
use nai_runtime_core::foundation::Operation;
use std::time::Duration;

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

fn config(url: String, voice: &str) -> Config {
    Config {
        endpoint: url,
        deadline_ms: 2000,
        max_samples: 480000,
        lookahead: Default::default(),
        delivery: Default::default(),
        provider: ProviderSpec::Audiocpp(AudiocppVoice {
            model: "cosyvoice3".into(),
            voice: voice.into(),
            language: "chinese".into(),
        }),
    }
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
    for (rate, expected) in [(16_000u32, Error::ProtocolError)] {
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
        assert!(matches!(result, Err(error) if error == expected));
    }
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
        let voice = AudiocppVoice {
            model: "cosyvoice3".into(),
            voice: voice.into(),
            language: "chinese".into(),
        };
        assert_eq!(voice.check(&url, 30_000), expected);
        worker.join().unwrap();
    }
}
