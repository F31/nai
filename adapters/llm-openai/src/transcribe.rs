//! Bounded speech-to-text upload adapter: OpenAI-compatible
//! `POST {base}/audio/transcriptions` with one hand-built `multipart/form-data`
//! body (the workspace does not enable reqwest's multipart feature). No
//! automatic retry/failover, no provider text or credentials in errors.

use futures_util::StreamExt;
use nai_contracts::workbench::WorkbenchError as Error;
use nai_runtime_core::foundation::{Operation, Result};
use std::time::Duration;

/// Upper bound for one upload: 60 s of 16 kHz mono PCM16 WAV plus envelope.
pub const AUDIO_MAX_BYTES: usize = 2 * 1024 * 1024;
const TEXT_MAX_BYTES: usize = 8192;
const RESPONSE_MAX_BYTES: usize = 65_536;

#[derive(Default)]
pub struct Transcription {
    pub text: String,
    pub error: String,
    pub started: bool,
}

/// Caller-supplied transcription request. The audio must already be a RIFF/WAVE
/// clip within [`AUDIO_MAX_BYTES`]; validation happens before any connection.
pub struct TranscribeRequest<'a> {
    pub base_url: &'a str,
    pub model: &'a str,
    pub api_key: &'a [u8],
    pub audio: &'a [u8],
    pub deadline_ms: u32,
    pub connect_ms: u32,
    pub allow_loopback: bool,
    pub proxy: Option<&'a str>,
}

fn boundary_for(audio: &[u8]) -> String {
    let mut salt = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    loop {
        let value = format!("----naiworkbench{salt:032x}");
        if !audio
            .windows(value.len())
            .any(|window| window == value.as_bytes())
        {
            return value;
        }
        salt = salt.wrapping_add(1);
    }
}

fn field(body: &mut Vec<u8>, boundary: &str, name: &str, value: &[u8]) {
    body.extend_from_slice(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n")
            .as_bytes(),
    );
    body.extend_from_slice(value);
    body.extend_from_slice(b"\r\n");
}

fn multipart(boundary: &str, model: &str, audio: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(audio.len() + 512);
    field(&mut body, boundary, "model", model.as_bytes());
    field(&mut body, boundary, "response_format", b"json");
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"question.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(audio);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

fn model_valid(model: &str) -> bool {
    let model = model.trim();
    !model.is_empty()
        && model.len() <= 128
        && model.chars().all(|ch| ch.is_ascii_graphic() && ch != '"')
}

pub fn transcribe(request: TranscribeRequest<'_>, cancel: Operation) -> Transcription {
    let mut result = Transcription::default();
    let key = zeroize::Zeroizing::new(request.api_key.to_vec());
    let execute = (|| -> Result<()> {
        let mut url = crate::endpoint(request.base_url, request.allow_loopback)?;
        url.set_path(&format!(
            "{}/audio/transcriptions",
            url.path().trim_end_matches('/')
        ));
        if request.deadline_ms == 0
            || request.deadline_ms > 15000
            || request.connect_ms == 0
            || request.connect_ms > 15000
            || !model_valid(request.model)
            || key.is_empty()
            || key.len() > 4096
            || request.audio.len() < 44
            || request.audio.len() > AUDIO_MAX_BYTES
            || &request.audio[0..4] != b"RIFF"
            || &request.audio[8..12] != b"WAVE"
        {
            return Err(Error::InvalidArgument);
        }
        if let Some(proxy) = request.proxy {
            crate::validate_proxy(proxy)?;
        }
        let secret = std::str::from_utf8(&key).map_err(|_| Error::InvalidArgument)?;
        let boundary = boundary_for(request.audio);
        let body = multipart(&boundary, request.model.trim(), request.audio);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| Error::CapabilityUnavailable)?;
        runtime.block_on(async {
            let network_ms = cancel.remaining_ms()?.min(request.deadline_ms);
            let builder = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .connect_timeout(Duration::from_millis(
                    request.connect_ms.min(network_ms).into(),
                ))
                .timeout(Duration::from_millis(network_ms.into()));
            let loopback = request.allow_loopback
                && url.scheme() == "http"
                && matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
            let builder = if loopback {
                builder.no_proxy()
            } else if let Some(proxy) = request.proxy {
                builder
                    .no_proxy()
                    .proxy(reqwest::Proxy::all(proxy).map_err(|_| Error::InvalidArgument)?)
            } else {
                builder
            };
            let client = builder.build().map_err(|_| Error::CapabilityUnavailable)?;
            cancel.check()?;
            let mut auth = reqwest::header::HeaderValue::from_str(&format!("Bearer {secret}"))
                .map_err(|_| Error::InvalidArgument)?;
            auth.set_sensitive(true);
            result.started = true;
            let network = async {
                let response = client
                    .post(url)
                    .header(reqwest::header::AUTHORIZATION, auth)
                    .header(
                        reqwest::header::CONTENT_TYPE,
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(body)
                    .send()
                    .await
                    .map_err(|error| {
                        if error.is_timeout() {
                            Error::DeadlineExceeded
                        } else {
                            Error::OutcomeUnknown
                        }
                    })?;
                if !response.status().is_success() {
                    result.error = crate::failure::response(response).await;
                    return Err(Error::OutcomeUnknown);
                }
                let mut bytes = Vec::new();
                let mut stream = response.bytes_stream();
                while let Some(part) = stream.next().await {
                    let part = part.map_err(|_| Error::OutcomeUnknown)?;
                    if bytes.len() + part.len() > RESPONSE_MAX_BYTES {
                        return Err(Error::ResourceExhausted);
                    }
                    bytes.extend_from_slice(&part);
                }
                let value: serde_json::Value = match serde_json::from_slice(&bytes) {
                    Ok(value) => value,
                    Err(_) => {
                        result.error = "RESPONSE_INVALID_JSON".into();
                        return Err(Error::ProtocolError);
                    }
                };
                let text = match value["text"].as_str() {
                    Some(text) if !text.trim().is_empty() => text.trim(),
                    _ => {
                        result.error = "RESPONSE_EMPTY_CONTENT".into();
                        return Err(Error::ProtocolError);
                    }
                };
                if text.len() > TEXT_MAX_BYTES {
                    return Err(Error::ResourceExhausted);
                }
                if text.contains(secret) {
                    result.error = "RESPONSE_SENSITIVE_CONTENT".into();
                    return Err(Error::ProtocolError);
                }
                result.text = text.to_owned();
                Ok(())
            };
            tokio::select! {
                reply = network => reply,
                error = async {
                    loop {
                        if let Err(error) = cancel.check() {
                            break error;
                        }
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                } => Err(error),
                _ = tokio::time::sleep(Duration::from_millis(network_ms.into())) => Err(Error::DeadlineExceeded),
            }
        })
    })();
    let execute = execute.and_then(|()| cancel.check());
    if let Err(error) = execute {
        if result.error.is_empty() {
            result.error = error.as_str_name().into();
        }
        result.text.clear();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(payload: &[u8]) -> Vec<u8> {
        let mut bytes = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        bytes.extend_from_slice(&[0u8; 32]);
        bytes.extend_from_slice(payload);
        bytes
    }

    fn request<'a>(url: &'a str, audio: &'a [u8]) -> TranscribeRequest<'a> {
        TranscribeRequest {
            base_url: url,
            model: "whisper-1",
            api_key: b"synthetic-key",
            audio,
            deadline_ms: 5000,
            connect_ms: 3000,
            allow_loopback: true,
            proxy: None,
        }
    }

    #[test]
    fn upload_is_single_multipart_audio_request_with_auth() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", server.server_addr());
        let worker =
            std::thread::spawn(move || {
                let mut r = server
                    .recv_timeout(Duration::from_secs(4))
                    .unwrap()
                    .expect("upload arrives");
                assert_eq!(r.url(), "/v1/audio/transcriptions");
                assert!(r.headers().iter().any(|h| h.field.equiv("Authorization")
                    && h.value.as_str() == "Bearer synthetic-key"));
                let content_type = r
                    .headers()
                    .iter()
                    .find(|h| h.field.equiv("Content-Type"))
                    .map(|h| h.value.as_str().to_owned())
                    .expect("content type");
                let boundary = content_type
                    .strip_prefix("multipart/form-data; boundary=")
                    .expect("multipart content type")
                    .to_owned();
                let mut body = Vec::new();
                r.as_reader().read_to_end(&mut body).unwrap();
                let text = String::from_utf8_lossy(&body);
                assert!(text.contains("name=\"model\"\r\n\r\nwhisper-1\r\n"));
                assert!(text.contains("name=\"response_format\"\r\n\r\njson\r\n"));
                assert!(text.contains("name=\"file\"; filename=\"question.wav\""));
                assert!(text.contains("Content-Type: audio/wav"));
                let tail = format!("--{boundary}--\r\n");
                assert!(text.ends_with(&tail));
                assert!(body.windows(4).any(|window| window == b"RIFF"));
                r.respond(tiny_http::Response::from_string(
                    serde_json::json!({"text": "请介绍一下产品"}).to_string(),
                ))
                .unwrap();
                assert!(
                    server
                        .recv_timeout(Duration::from_millis(100))
                        .unwrap()
                        .is_none()
                );
            });
        let clip = wav(b"payload-bytes");
        let reply = transcribe(request(&url, &clip), Operation::model_task(15000).unwrap());
        worker.join().unwrap();
        assert_eq!(reply.error, "");
        assert_eq!(reply.text, "请介绍一下产品");
        assert!(reply.started);
    }

    #[test]
    fn response_text_is_returned_and_errors_map_without_provider_details() {
        let cases = [
            (
                200,
                serde_json::json!({"text": " 请介绍一下产品 "}).to_string(),
                "",
            ),
            (401, "synthetic-key".to_owned(), "HTTP_401"),
            (404, "not found".to_owned(), "HTTP_404"),
            (429, "slow down".to_owned(), "HTTP_429"),
            (200, "not json".to_owned(), "RESPONSE_INVALID_JSON"),
            (
                200,
                serde_json::json!({"text": "  "}).to_string(),
                "RESPONSE_EMPTY_CONTENT",
            ),
            (
                200,
                serde_json::json!({"text": "synthetic-key"}).to_string(),
                "RESPONSE_SENSITIVE_CONTENT",
            ),
        ];
        for (status, body, expected) in cases {
            let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
            let url = format!("http://{}/v1", server.server_addr());
            let thread = std::thread::spawn(move || {
                let mut r = server
                    .recv_timeout(Duration::from_secs(4))
                    .unwrap()
                    .unwrap();
                let mut input = Vec::new();
                r.as_reader().read_to_end(&mut input).unwrap();
                r.respond(tiny_http::Response::from_string(body).with_status_code(status))
                    .unwrap();
                assert!(
                    server
                        .recv_timeout(Duration::from_millis(100))
                        .unwrap()
                        .is_none()
                );
            });
            let clip = wav(b"payload-bytes");
            let reply = transcribe(request(&url, &clip), Operation::model_task(15000).unwrap());
            thread.join().unwrap();
            assert_eq!(reply.error, expected);
            assert!(reply.started);
            if expected.is_empty() {
                assert_eq!(reply.text, "请介绍一下产品");
            } else {
                assert!(reply.text.is_empty());
                assert!(!reply.error.contains("synthetic-key"));
            }
        }
    }

    #[test]
    fn invalid_audio_budget_and_url_never_dispatch() {
        let clip = wav(b"payload-bytes");
        let short = &clip[..20];
        for (url, audio, deadline, connect) in [
            (
                "http://example.com/v1".to_owned(),
                clip.as_slice(),
                5000,
                3000,
            ),
            ("http://127.0.0.1:9/v1".to_owned(), short, 5000, 3000),
            ("http://127.0.0.1:9/v1".to_owned(), clip.as_slice(), 0, 3000),
            ("http://127.0.0.1:9/v1".to_owned(), clip.as_slice(), 5000, 0),
        ] {
            let mut req = request(&url, audio);
            req.deadline_ms = deadline;
            req.connect_ms = connect;
            let reply = transcribe(req, Operation::model_task(15000).unwrap());
            assert!(!reply.started);
            assert!(reply.text.is_empty());
            assert!(!reply.error.is_empty());
        }
    }
}
