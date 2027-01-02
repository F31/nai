//! Trusted static HTTPS adapter. No DB, legacy ABI or automatic retry/failover.
pub mod audiocpp;
pub mod cosyvoice;
pub mod credential;
mod failure;
pub mod qwen;
pub mod sse;
pub mod transcribe;
pub mod vault;
use futures_util::StreamExt;
use nai_contracts::workbench::{LlmWorkerRequest, LlmWorkerResult, WorkbenchError as Error};
use nai_runtime_core::foundation::{Operation, Result};
use std::time::Duration;
pub fn endpoint(value: &str, allow_loopback: bool) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(value).map_err(|_| Error::InvalidArgument)?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.host_str().is_none()
    {
        return Err(Error::InvalidArgument);
    }
    let test = allow_loopback
        && url.scheme() == "http"
        && matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
    if url.scheme() != "https" && !test {
        return Err(Error::InvalidArgument);
    }
    Ok(url)
}
pub fn run(request: LlmWorkerRequest, cancel: Operation, allow_loopback: bool) -> LlmWorkerResult {
    execute(
        request,
        cancel,
        allow_loopback,
        3000,
        OutputLimit::Fixed(256),
        None,
    )
}
/// Connection establishment shares the caller's finite network deadline.
/// Existing callers retain their three-second connection budget through `run`.
pub fn run_with_connect_budget(
    request: LlmWorkerRequest,
    cancel: Operation,
    allow_loopback: bool,
    connect_ms: u32,
) -> LlmWorkerResult {
    run_via_connect_budget(request, cancel, allow_loopback, connect_ms, None)
}
/// Caller-provided proxy variant of `run` (fixed three-second connect budget).
/// An explicit proxy replaces environment proxies for the call; loopback
/// targets stay direct regardless of the setting.
pub fn run_via(
    request: LlmWorkerRequest,
    cancel: Operation,
    allow_loopback: bool,
    proxy: Option<&str>,
) -> LlmWorkerResult {
    execute(
        request,
        cancel,
        allow_loopback,
        3000,
        OutputLimit::Fixed(256),
        proxy,
    )
}
/// Caller-bounded connect budget with an optional explicit proxy, used by
/// live chat, FAQ selection and story completions.
pub fn run_via_connect_budget(
    request: LlmWorkerRequest,
    cancel: Operation,
    allow_loopback: bool,
    connect_ms: u32,
    proxy: Option<&str>,
) -> LlmWorkerResult {
    execute(
        request,
        cancel,
        allow_loopback,
        connect_ms,
        OutputLimit::AtMost(4096),
        proxy,
    )
}
/// Validates an explicit proxy URL: http(s) only, host required, no query or
/// fragment, at most 256 bytes. Userinfo is allowed for authenticated proxies.
pub fn validate_proxy(value: &str) -> Result<()> {
    let url = reqwest::Url::parse(value).map_err(|_| Error::InvalidArgument)?;
    if value.len() > 256
        || !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(Error::InvalidArgument);
    }
    Ok(())
}
enum OutputLimit {
    Fixed(u32),
    AtMost(u32),
}
impl OutputLimit {
    fn accepts(&self, value: u32) -> bool {
        match *self {
            Self::Fixed(n) => value == n,
            Self::AtMost(n) => value > 0 && value <= n,
        }
    }
}
fn execute(
    mut request: LlmWorkerRequest,
    cancel: Operation,
    allow_loopback: bool,
    connect_ms: u32,
    output: OutputLimit,
    proxy: Option<&str>,
) -> LlmWorkerResult {
    let id = request.task_id.clone();
    let key = zeroize::Zeroizing::new(std::mem::take(&mut request.api_key));
    let mut result = LlmWorkerResult {
        task_id: id,
        ..Default::default()
    };
    let execute = (|| -> Result<()> {
        let mut url = endpoint(&request.base_url, allow_loopback)?;
        url.set_path(&format!(
            "{}/chat/completions",
            url.path().trim_end_matches('/')
        ));
        if request.deadline_ms == 0
            || request.deadline_ms > 15000
            || !output.accepts(request.max_output_tokens)
            || request.input.len() > 4096
            || key.is_empty()
            || key.len() > 4096
            || connect_ms == 0
            || connect_ms > 15000
        {
            return Err(Error::InvalidArgument);
        }
        if let Some(proxy) = proxy {
            validate_proxy(proxy)?;
        }
        let secret = std::str::from_utf8(&key).map_err(|_| Error::InvalidArgument)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| Error::CapabilityUnavailable)?;
        runtime.block_on(async{
   let network_ms=cancel.remaining_ms()?.min(request.deadline_ms);
   let builder=reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).retry(reqwest::retry::never()).connect_timeout(Duration::from_millis(connect_ms.min(network_ms).into())).timeout(Duration::from_millis(network_ms.into()));
   let loopback=allow_loopback&&url.scheme()=="http"&&matches!(url.host_str(),Some("127.0.0.1"|"[::1]"|"localhost"));
   let builder=if loopback{builder.no_proxy()}
       else if let Some(proxy)=proxy{builder.no_proxy().proxy(reqwest::Proxy::all(proxy).map_err(|_|Error::InvalidArgument)?)}
       else{builder};
   let client=builder.build().map_err(|_|Error::CapabilityUnavailable)?;
   cancel.check()?;
   let mut auth=reqwest::header::HeaderValue::from_str(&format!("Bearer {secret}")).map_err(|_|Error::InvalidArgument)?;auth.set_sensitive(true);
   let mut body=serde_json::json!({"model":request.model,"stream":false,"max_tokens":request.max_output_tokens,"response_format":{"type":"json_object"},"messages":[{"role":"system","content":request.system},{"role":"user","content":request.input}]});
   if request.connection_test { body.as_object_mut().ok_or(Error::ProtocolError)?.remove("response_format"); }
   if request.disable_thinking && !request.connection_test {
       body["chat_template_kwargs"]=serde_json::json!({"enable_thinking":false});
   }
   result.request_started=true;
   let network=async{
    let response=client.post(url).header(reqwest::header::AUTHORIZATION,auth).json(&body).send().await.map_err(|e|if e.is_timeout(){Error::DeadlineExceeded}else{Error::OutcomeUnknown})?;
    if !response.status().is_success(){result.error=failure::response(response).await;return Err(Error::OutcomeUnknown);}
    let mut bytes=Vec::new();let mut stream=response.bytes_stream();while let Some(part)=stream.next().await{let part=part.map_err(|_|Error::OutcomeUnknown)?;if bytes.len()+part.len()>65536{return Err(Error::ResourceExhausted);}bytes.extend_from_slice(&part);}
    let value:serde_json::Value=match serde_json::from_slice(&bytes){Ok(v)=>v,Err(_)=>{result.error="RESPONSE_INVALID_JSON".into();return Err(Error::ProtocolError);}};
    if let(Some(input),Some(output))=(value["usage"]["prompt_tokens"].as_u64(),value["usage"]["completion_tokens"].as_u64())&&input<=1000000000&&output<=1000000000{result.input_tokens=input;result.output_tokens=output;result.usage_known=true;}
    if value["choices"][0]["finish_reason"]!="stop"{result.error=if value["choices"][0]["finish_reason"]=="length"{"RESPONSE_TRUNCATED"}else{"RESPONSE_FINISH_UNEXPECTED"}.into();return Err(Error::ProtocolError);}
    let text=match value["choices"][0]["message"]["content"].as_str(){Some(t) if !t.trim().is_empty()=>t,_=>{result.error="RESPONSE_EMPTY_CONTENT".into();return Err(Error::ProtocolError);}};if text.contains(secret){result.error="RESPONSE_SENSITIVE_CONTENT".into();return Err(Error::ProtocolError);}
    if text.len()>8192{return Err(Error::ResourceExhausted);}result.text=text.into();Ok(())
   };
   tokio::select!{r=network=>r,e=async{loop{if let Err(e)=cancel.check(){break e;}tokio::time::sleep(Duration::from_millis(20)).await;}}=>Err(e),_=tokio::time::sleep(Duration::from_millis(network_ms.into()))=>Err(Error::DeadlineExceeded)}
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
    #[test]
    fn live_generation_budget_is_bounded_and_legacy_budget_remains_fixed() {
        for tokens in [0, 4097] {
            let mut r = request("https://example.invalid/v1".into());
            r.max_output_tokens = tokens;
            let result =
                run_with_connect_budget(r, Operation::model_task(15000).unwrap(), false, 15000);
            assert!(!result.request_started);
        }
        let mut r = request("https://example.invalid/v1".into());
        r.max_output_tokens = 512;
        assert!(!run(r, Operation::model_task(15000).unwrap(), false).request_started);
    }
    #[test]
    fn live_generation_sends_configured_budget_and_rejects_partial_response() {
        for (tokens, truncated) in [(512, false), (512, true), (4096, false), (4096, true)] {
            let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
            let url = format!("http://{}/v1", server.server_addr());
            let worker = std::thread::spawn(move || {
                let mut r = server
                    .recv_timeout(Duration::from_secs(4))
                    .unwrap()
                    .unwrap();
                let mut body = String::new();
                r.as_reader().read_to_string(&mut body).unwrap();
                let v: serde_json::Value = serde_json::from_str(&body).unwrap();
                assert_eq!(v["max_tokens"], tokens);
                r.respond(tiny_http::Response::from_string(serde_json::json!({"choices":[{"finish_reason":if truncated{"length"}else{"stop"},"message":{"content":"{\"text\":\"支持插问。\"}"}}],"usage":{"prompt_tokens":10,"completion_tokens":300}}).to_string())).unwrap();
                assert!(
                    server
                        .recv_timeout(Duration::from_millis(100))
                        .unwrap()
                        .is_none()
                );
            });
            let mut r = request(url);
            r.max_output_tokens = tokens;
            let result =
                run_with_connect_budget(r, Operation::model_task(15000).unwrap(), true, 15000);
            worker.join().unwrap();
            assert_eq!(
                result.error,
                if truncated { "RESPONSE_TRUNCATED" } else { "" }
            );
            assert_eq!(result.text.is_empty(), truncated);
            assert_eq!(result.output_tokens, 300);
        }
    }
    #[test]
    fn disable_thinking_sends_openai_compatible_chat_template_kwargs() {
        for (disable_thinking, connection_test, expect_disable) in [
            (true, false, true),
            (false, false, false),
            (true, true, false),
        ] {
            let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
            let url = format!("http://{}/v1", server.server_addr());
            let worker = std::thread::spawn(move || {
                let mut r = server
                    .recv_timeout(Duration::from_secs(4))
                    .unwrap()
                    .unwrap();
                let mut body = String::new();
                r.as_reader().read_to_string(&mut body).unwrap();
                let v: serde_json::Value = serde_json::from_str(&body).unwrap();
                assert_eq!(
                    v.get("chat_template_kwargs")
                        .and_then(|kwargs| kwargs["enable_thinking"].as_bool()),
                    expect_disable.then_some(false)
                );
                r.respond(tiny_http::Response::from_string(serde_json::json!({"choices":[{"finish_reason":"stop","message":{"content":"{\"text\":\"支持插问。\"}"}}],"usage":{"prompt_tokens":10,"completion_tokens":300}}).to_string())).unwrap();
            });
            let mut r = request(url);
            r.disable_thinking = disable_thinking;
            r.connection_test = connection_test;
            let result =
                run_with_connect_budget(r, Operation::model_task(15000).unwrap(), true, 15000);
            worker.join().unwrap();
            assert_eq!(result.error, "");
        }
    }
    #[test]
    fn invalid_connection_budget_never_dispatches_a_request() {
        for connect_ms in [0, 15001] {
            let result = run_with_connect_budget(
                request("https://example.invalid/v1".into()),
                Operation::model_task(15000).unwrap(),
                false,
                connect_ms,
            );
            assert!(!result.request_started);
            assert!(result.text.is_empty());
        }
    }
    #[test]
    fn proxy_validation_rejects_non_http_schemes_and_junk() {
        for bad in [
            "ftp://127.0.0.1:7890",
            "socks5://127.0.0.1:7890",
            "not a url",
            "http://127.0.0.1:7890?pool=x",
            "https://127.0.0.1:7890#frag",
            "",
        ] {
            assert!(validate_proxy(bad).is_err(), "{bad}");
        }
        for good in [
            "http://127.0.0.1:7890",
            "https://proxy.example.com",
            "http://user:pass@127.0.0.1:7890",
        ] {
            assert!(validate_proxy(good).is_ok(), "{good}");
        }
    }
    #[test]
    fn invalid_proxy_never_dispatches_a_request() {
        let mut r = request("https://example.invalid/v1".into());
        r.max_output_tokens = 512;
        let result = run_via_connect_budget(
            r,
            Operation::model_task(15000).unwrap(),
            false,
            15000,
            Some("ftp://nope"),
        );
        assert!(!result.request_started);
        assert!(result.text.is_empty());
    }
    #[test]
    fn loopback_target_stays_direct_even_with_an_explicit_proxy() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", server.server_addr());
        let worker = std::thread::spawn(move || {
            let r = server
                .recv_timeout(Duration::from_secs(4))
                .unwrap()
                .unwrap();
            let body = serde_json::json!({"choices":[{"finish_reason":"stop","message":{"content":"NAI_OK"}}],"usage":{"prompt_tokens":1,"completion_tokens":1}}).to_string();
            r.respond(tiny_http::Response::from_string(body)).unwrap();
        });
        // Dead proxy port: if the loopback target were routed through it the
        // request would fail instead of completing.
        let result = run_via(
            request(url),
            Operation::model_task(15000).unwrap(),
            true,
            Some("http://127.0.0.1:9"),
        );
        worker.join().unwrap();
        assert!(result.error.is_empty(), "{}", result.error);
        assert_eq!(result.text, "NAI_OK");
    }
    fn request(url: String) -> LlmWorkerRequest {
        LlmWorkerRequest {
            task_id: "test-task".into(),
            connection_test: false,
            base_url: url,
            model: "test-model".into(),
            api_key: b"synthetic-key".to_vec(),
            system: "constraints".into(),
            input: "facts".into(),
            max_output_tokens: 256,
            deadline_ms: 2000,
            disable_thinking: false,
        }
    }
    #[test]
    fn model_probe_classifies_response_without_retry_or_json_mode() {
        for (status, body, expected) in [
            (200, serde_json::json!({"choices":[{"finish_reason":"stop","message":{"content":"NAI_OK"}}],"usage":{"prompt_tokens":8,"completion_tokens":3}}).to_string(), ""),
            (401, "do not disclose raw error or synthetic-key".into(), "HTTP_401"),
            (200, "not json".into(), "RESPONSE_INVALID_JSON"),
            (200, serde_json::json!({"choices":[{"finish_reason":"length","message":{"content":"partial"}}]}).to_string(), "RESPONSE_TRUNCATED"),
            (200, serde_json::json!({"choices":[{"finish_reason":"stop","message":{"content":""}}]}).to_string(), "RESPONSE_EMPTY_CONTENT"),
            (200, serde_json::json!({"choices":[{"finish_reason":"stop","message":{"content":"synthetic-key"}}]}).to_string(), "RESPONSE_SENSITIVE_CONTENT"),
        ] {
            let server=tiny_http::Server::http("127.0.0.1:0").unwrap();let url=format!("http://{}/v1",server.server_addr());
            let thread=std::thread::spawn(move||{let mut r=server.recv_timeout(Duration::from_secs(4)).unwrap().unwrap();let mut input=String::new();r.as_reader().read_to_string(&mut input).unwrap();let v:serde_json::Value=serde_json::from_str(&input).unwrap();assert!(v.get("response_format").is_none());assert_eq!(v["max_tokens"],256);r.respond(tiny_http::Response::from_string(body).with_status_code(status)).unwrap();assert!(server.recv_timeout(Duration::from_millis(50)).unwrap().is_none());});
            let mut r=request(url);r.connection_test=true;let reply=run(r,Operation::model_task(15000).unwrap(),true);thread.join().unwrap();assert_eq!(reply.error,expected);assert!(reply.request_started);if expected.is_empty(){assert_eq!(reply.text,"NAI_OK");assert!(reply.usage_known);}else{assert!(reply.text.is_empty());}
        }
    }
    #[test]
    fn endpoint_has_no_credentials_query_or_insecure_production_fallback() {
        for url in [
            "http://example.com/v1",
            "https://user:secret@example.com/v1",
            "https://example.com/v1?key=test",
            "https://example.com/#fragment",
        ] {
            assert!(endpoint(url, false).is_err());
        }
        assert!(endpoint("https://example.invalid/v1", false).is_ok());
        assert!(endpoint("http://127.0.0.1:1234/v1", true).is_ok());
    }
    #[test]
    fn deadline_leaves_sent_usage_unknown_and_never_retries() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let mut r = request(format!("http://{}/v1", server.server_addr()));
        r.deadline_ms = 500;
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let worker = std::thread::spawn(move || {
            let _ = tx.send(run(r, Operation::model_task(15000).unwrap(), true));
        });
        let held = server
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
            .expect("request dispatched");
        let result = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("bounded deadline");
        assert!(result.request_started);
        assert!(!result.usage_known);
        assert!(result.text.is_empty());
        assert!(matches!(
            result.error.as_str(),
            "WORKBENCH_ERROR_DEADLINE_EXCEEDED" | "WORKBENCH_ERROR_OUTCOME_UNKNOWN"
        ));
        assert!(
            server
                .recv_timeout(Duration::from_millis(150))
                .unwrap()
                .is_none()
        );
        drop(held);
        worker.join().unwrap();
    }
    #[test]
    fn real_local_http_is_single_request_and_reports_usage_without_claiming_truth() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", server.server_addr());
        let thread = std::thread::spawn(move || {
            let mut r = server
                .recv_timeout(Duration::from_secs(4))
                .unwrap()
                .expect("test HTTP request must arrive");
            assert_eq!(r.url(), "/v1/chat/completions");
            assert!(
                r.headers().iter().any(|h| h.field.equiv("Authorization")
                    && h.value.as_str() == "Bearer synthetic-key")
            );
            let mut bytes = String::new();
            r.as_reader().read_to_string(&mut bytes).unwrap();
            let value: serde_json::Value = serde_json::from_str(&bytes).unwrap();
            assert_eq!(value["stream"], false);
            assert_eq!(value["max_tokens"], 256);
            assert_eq!(value["messages"][0]["role"], "system");
            let body=serde_json::json!({"choices":[{"finish_reason":"stop","message":{"content":"{\"text\":\"标准款500毫升\",\"fact_ids\":[\"capacity\"]}"}}],"usage":{"prompt_tokens":100,"completion_tokens":20}}).to_string();
            r.respond(tiny_http::Response::from_string(body)).unwrap();
            assert!(
                server
                    .recv_timeout(Duration::from_millis(100))
                    .unwrap()
                    .is_none()
            );
        });
        let reply = run(request(url), Operation::model_task(15000).unwrap(), true);
        thread.join().unwrap();
        assert!(reply.error.is_empty());
        assert!(reply.usage_known);
        assert_eq!(reply.input_tokens, 100);
        assert_eq!(reply.output_tokens, 20);
        assert!(reply.request_started);
    }
    #[test]
    fn cancel_returns_promptly_and_never_retries() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", server.server_addr());
        let cancel = Operation::model_task(15000).unwrap();
        let flag = cancel.clone();
        let child = cancel.model_child(15000).unwrap();
        let thread = std::thread::spawn(move || {
            let r = server
                .recv_timeout(Duration::from_secs(4))
                .unwrap()
                .expect("test HTTP request must arrive");
            flag.cancel();
            std::thread::sleep(Duration::from_millis(200));
            drop(r);
            assert!(
                server
                    .recv_timeout(Duration::from_millis(100))
                    .unwrap()
                    .is_none()
            );
        });
        let start = std::time::Instant::now();
        let reply = run(request(url), child, true);
        assert!(start.elapsed() < Duration::from_millis(1000));
        assert!(!reply.usage_known);
        assert!(reply.request_started);
        assert!(!reply.error.is_empty());
        thread.join().unwrap();
    }
    #[test]
    fn missing_usage_and_truncated_generation_are_not_complete() {
        for valid in [true, false] {
            let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
            let url = format!("http://{}/v1", server.server_addr());
            let thread = std::thread::spawn(move || {
                server.recv_timeout(Duration::from_secs(4)).unwrap().expect("test HTTP request must arrive").respond(tiny_http::Response::from_string(serde_json::json!({"choices":[{"finish_reason":if valid{"stop"}else{"length"},"message":{"content":"{}"}}]}).to_string())).unwrap();
            });
            let reply = run(request(url), Operation::model_task(15000).unwrap(), true);
            assert!(!reply.usage_known);
            assert_eq!(reply.error.is_empty(), valid);
            thread.join().unwrap();
        }
    }
    #[test]
    fn short_parent_deadline_stops_longer_network_child_without_retry() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", server.server_addr());
        let (arrived, wait) = std::sync::mpsc::sync_channel(1);
        let (release, gate) = std::sync::mpsc::sync_channel(1);
        let service = std::thread::spawn(move || {
            let r = server
                .recv_timeout(Duration::from_secs(3))
                .unwrap()
                .unwrap();
            arrived.send(()).unwrap();
            gate.recv_timeout(Duration::from_secs(3)).unwrap();
            drop(r);
            assert!(
                server
                    .recv_timeout(Duration::from_millis(50))
                    .unwrap()
                    .is_none()
            );
        });
        let parent = Operation::model_task(250).unwrap();
        let child = parent.model_child(15000).unwrap();
        let start = std::time::Instant::now();
        let worker = std::thread::spawn(move || run(request(url), child, true));
        wait.recv_timeout(Duration::from_secs(2)).unwrap();
        let reply = worker.join().unwrap();
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(reply.request_started);
        assert!(reply.text.is_empty());
        assert_eq!(reply.error, Error::DeadlineExceeded.as_str_name());
        release.send(()).unwrap();
        service.join().unwrap();
    }
}

pub mod tts;
