//! Shared connection pools; API redirects are deliberately disabled so neither
//! credentials nor source text can be forwarded to another origin or to HTTP.
use std::{sync::{Mutex, OnceLock}, time::Duration};
use reqwest::Client;
use crate::{custom_proxy_url, ProxyMode, UserPreferences};

static CLIENT: OnceLock<Mutex<Option<(String, Client)>>> = OnceLock::new();

fn proxy_cache_key(preferences: &UserPreferences) -> Result<String, String> {
    serde_json::to_string(&(
        &preferences.proxy_mode,
        &preferences.proxy_type,
        &preferences.proxy_url,
        &preferences.proxy_host,
        &preferences.proxy_port,
        &preferences.proxy_username,
        &preferences.proxy_password,
        &preferences.proxy_bypass,
    ))
    .map_err(|error| error.to_string())
}

fn configure_proxy(
    builder: reqwest::ClientBuilder,
    preferences: &UserPreferences,
) -> Result<reqwest::ClientBuilder, String> {
    Ok(match preferences.proxy_mode {
        ProxyMode::System => builder,
        ProxyMode::Disabled => builder.no_proxy(),
        ProxyMode::Custom => {
            let proxy_url = custom_proxy_url(preferences)?;
            let mut proxy = reqwest::Proxy::all(&proxy_url)
                .map_err(|_| "无法使用该代理地址，请检查协议、主机和端口。".to_string())?;
            if !preferences.proxy_bypass.trim().is_empty() {
                proxy = proxy.no_proxy(reqwest::NoProxy::from_string(&preferences.proxy_bypass));
            }
            builder.proxy(proxy)
        }
    })
}

/// Shared connection pool keyed only by proxy configuration so callers with
/// different per-request timeouts (translation, health checks, model listing)
/// reuse the same TLS verifier and connection pool instead of evicting each other.
pub(crate) fn shared_http_client(preferences: &UserPreferences) -> Result<Client, String> {
    let cache_key = proxy_cache_key(preferences)?;
    let cache = CLIENT.get_or_init(|| Mutex::new(None));
    let mut cached = cache.lock().unwrap_or_else(|error| error.into_inner());
    if let Some((key, client)) = cached.as_ref() {
        if key == &cache_key {
            return Ok(client.clone());
        }
    }
    let builder = configure_proxy(
        Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .pool_idle_timeout(Duration::from_secs(30))
            .tcp_keepalive(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none()),
        preferences,
    )?;
    let client = builder.build().map_err(|error| format!("无法初始化网络连接：{error}"))?;
    *cached = Some((cache_key, client.clone()));
    Ok(client)
}

#[cfg(test)]
pub(crate) fn build_http_client(
    preferences: &UserPreferences,
    timeout: Duration,
) -> Result<Client, String> {
    let builder = configure_proxy(
        Client::builder()
            .timeout(timeout)
            .connect_timeout(Duration::from_secs(10).min(timeout))
            .pool_idle_timeout(Duration::from_secs(30))
            .tcp_keepalive(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none()),
        preferences,
    )?;
    builder.build().map_err(|error| format!("无法初始化网络连接：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::{Read, Write}, net::TcpListener, thread};

    fn server(status: &str, headers: &str, body: &str) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let response = format!("HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        let task = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut bytes = Vec::new();
            loop {
                let mut buffer = [0; 4096];
                let count = socket.read(&mut buffer).unwrap();
                assert!(count > 0);
                bytes.extend_from_slice(&buffer[..count]);
                if let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
                    let length: usize = headers.lines().find_map(|line| line.strip_prefix("content-length:")).map(|value| value.trim().parse().unwrap()).unwrap_or(0);
                    if bytes.len() >= end + 4 + length { break; }
                }
            }
            socket.write_all(response.as_bytes()).unwrap();
            String::from_utf8_lossy(&bytes).into_owned()
        });
        (url, task)
    }

    #[test]
    fn api_redirects_do_not_forward_credentials_or_source_text() {
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        target.set_nonblocking(true).unwrap();
        let (url, task) = server("307 Temporary Redirect", &format!("Location: http://{}/stolen\r\n", target.local_addr().unwrap()), "");
        tauri::async_runtime::block_on(async {
            let client = build_http_client(&UserPreferences::default(), Duration::from_secs(2)).unwrap();
            let response = client.post(url).header("api-key", "dummy-secret").body("private source").send().await.unwrap();
            assert_eq!(response.status(), 307);
        });
        let request = task.join().unwrap();
        assert!(request.contains("dummy-secret"));
        assert_eq!(target.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
    }

    fn multi_response_server(responses: Vec<String>) -> (String, thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let task = thread::spawn(move || {
            let mut requests = Vec::new();
            for response in responses {
                let (mut socket, _) = listener.accept().unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut bytes = Vec::new();
                loop {
                    let mut buffer = [0; 4096];
                    let count = socket.read(&mut buffer).unwrap();
                    assert!(count > 0);
                    bytes.extend_from_slice(&buffer[..count]);
                    if let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
                        let length: usize = headers.lines().find_map(|line| line.strip_prefix("content-length:")).map(|value| value.trim().parse().unwrap()).unwrap_or(0);
                        if bytes.len() >= end + 4 + length { break; }
                    }
                }
                let _ = socket.write_all(response.as_bytes());
                requests.push(String::from_utf8_lossy(&bytes).into_owned());
            }
            requests
        });
        (url, task)
    }

    #[test]
    fn connection_test_rejects_success_status_without_model_output() {
        for body in ["<html>login</html>", r#"{"error":"invalid key"}"#, r#"{"choices":[]}"#] {
            let (url, task) = server("200 OK", "", body);
            let result = tauri::async_runtime::block_on(crate::send_connection_test("openai", "dummy", &url, "test-model", &UserPreferences::default()));
            assert!(result.is_err(), "unexpected success for {body}");
            task.join().unwrap();
        }
    }

    #[test]
    fn connection_test_retries_once_after_truncated_chunked_response() {
        let truncated = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n1\r\n\n\r\n".to_string();
        let ok_body = r#"{"choices":[{"finish_reason":"stop","message":{"content":"OK"}}]}"#;
        let ok = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ok_body}", ok_body.len());
        let (url, task) = multi_response_server(vec![truncated, ok]);
        tauri::async_runtime::block_on(crate::send_connection_test(
            "deepseek",
            "dummy",
            &url,
            "deepseek-flash",
            &UserPreferences::default(),
        ))
        .unwrap();
        let requests = task.join().unwrap();
        assert_eq!(requests.len(), 2);
    }

    #[test]
    fn connection_test_falls_back_when_thinking_parameter_is_rejected() {
        let reject_body = r#"{"error":{"message":"The value of the enable_thinking parameter is restricted to True for this model."}}"#;
        let reject = format!("HTTP/1.1 400 Bad Request\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reject_body}", reject_body.len());
        let ok_body = r#"{"choices":[{"finish_reason":"stop","message":{"content":"OK"}}]}"#;
        let ok = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ok_body}", ok_body.len());
        let (url, task) = multi_response_server(vec![reject, ok]);
        tauri::async_runtime::block_on(crate::send_connection_test(
            "qwen",
            "dummy",
            &url,
            "qwq-plus",
            &UserPreferences::default(),
        ))
        .unwrap();
        let requests = task.join().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].contains("enable_thinking"));
        assert!(!requests[1].contains("enable_thinking"));
    }

    #[test]
    fn translation_repair_preserves_reasoning_content_when_present() {
        let first_body = r#"{"choices":[{"finish_reason":"stop","message":{"reasoning_content":"step 1","content":"Hello 中文"}}]}"#;
        let second_body = r#"{"choices":[{"finish_reason":"stop","message":{"content":"Hello world"}}]}"#;
        let first = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{first_body}", first_body.len());
        let second = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{second_body}", second_body.len());
        let (url, task) = multi_response_server(vec![first, second]);
        let config = crate::StoredProviderConfig {
            vendor_name: "DeepSeek".into(),
            api_key: "dummy".into(),
            base_url: url,
            model: "deepseek-flash".into(),
            models: vec!["deepseek-flash".into()],
        };
        let result = tauri::async_runtime::block_on(crate::request_translation_with_config(
            "deepseek".into(),
            "deepseek-flash".into(),
            "你好世界".into(),
            UserPreferences::default(),
            config,
            crate::TargetLanguage::English,
        ))
        .unwrap();
        assert_eq!(result.translation.as_deref(), Some("Hello world"));
        let requests = task.join().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[1].contains("\"reasoning_content\":\"step 1\""));
    }

    #[test]
    fn streaming_translation_emits_incremental_sse_updates_and_sends_stream_true() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let task = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut bytes = Vec::new();
            loop {
                let mut buffer = [0; 4096];
                let count = socket.read(&mut buffer).unwrap();
                assert!(count > 0);
                bytes.extend_from_slice(&buffer[..count]);
                if let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
                    let length: usize = headers
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .map(|value| value.trim().parse().unwrap())
                        .unwrap_or(0);
                    if bytes.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n")
                .unwrap();
            socket.flush().unwrap();
            // Split a multi-byte UTF-8 Chinese character ("你") across two TCP writes.
            let chunk1 = "data: {\"choices\":[{\"delta\":{\"content\":\"你好\"}}]}\n\n".as_bytes();
            let split_at = chunk1.len() - 8;
            socket.write_all(&chunk1[..split_at]).unwrap();
            socket.flush().unwrap();
            thread::sleep(Duration::from_millis(25));
            socket.write_all(&chunk1[split_at..]).unwrap();
            socket.flush().unwrap();
            thread::sleep(Duration::from_millis(25));
            socket
                .write_all("data: {\"choices\":[{\"delta\":{\"content\":\"，世界\"}}]}\n\n".as_bytes())
                .unwrap();
            socket.flush().unwrap();
            thread::sleep(Duration::from_millis(25));
            socket
                .write_all(b"data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n")
                .unwrap();
            socket.flush().unwrap();
            String::from_utf8_lossy(&bytes).into_owned()
        });
        let config = crate::StoredProviderConfig {
            vendor_name: "DeepSeek".into(),
            api_key: "dummy".into(),
            base_url: url,
            model: "deepseek-flash".into(),
            models: vec!["deepseek-flash".into()],
        };
        let mut updates = Vec::new();
        let result = tauri::async_runtime::block_on(crate::request_translation_with_config_streaming(
            "deepseek".into(),
            "deepseek-flash".into(),
            "Hello world".into(),
            UserPreferences::default(),
            config,
            crate::TargetLanguage::Chinese,
            |update| updates.push(update),
        ))
        .unwrap();
        let request = task.join().unwrap();
        assert!(request.contains("\"stream\":true"));
        assert_eq!(result.translation.as_deref(), Some("你好，世界"));
        assert!(!result.streaming);
        assert_eq!(
            updates,
            vec![
                crate::StreamUpdate::Text("你好".into()),
                crate::StreamUpdate::Text("你好，世界".into()),
            ]
        );
    }

    #[test]
    fn streaming_translation_resets_before_quality_repair_and_streams_corrected_output() {
        let first_sse = concat!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"draft thought\",\"content\":\"Hello 中文\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n"
        )
        .to_string();
        let second_sse = concat!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hello world\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n"
        )
        .to_string();
        let (url, task) = multi_response_server(vec![first_sse, second_sse]);
        let config = crate::StoredProviderConfig {
            vendor_name: "DeepSeek".into(),
            api_key: "dummy".into(),
            base_url: url,
            model: "deepseek-flash".into(),
            models: vec!["deepseek-flash".into()],
        };
        let mut updates = Vec::new();
        let result = tauri::async_runtime::block_on(crate::request_translation_with_config_streaming(
            "deepseek".into(),
            "deepseek-flash".into(),
            "你好世界".into(),
            UserPreferences::default(),
            config,
            crate::TargetLanguage::English,
            |update| updates.push(update),
        ))
        .unwrap();
        let requests = task.join().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[1].contains("\"reasoning_content\":\"draft thought\""));
        assert_eq!(result.translation.as_deref(), Some("Hello world"));
        assert_eq!(
            updates,
            vec![
                crate::StreamUpdate::Text("Hello 中文".into()),
                crate::StreamUpdate::Reset,
                crate::StreamUpdate::Text("Hello world".into()),
            ]
        );
    }

    #[test]
    fn streaming_translation_falls_back_when_stream_param_is_rejected() {
        let reject_body = r#"{"error":{"message":"stream parameter is not supported for this model"}}"#;
        let reject = format!(
            "HTTP/1.1 400 Bad Request\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reject_body}",
            reject_body.len()
        );
        let ok_body = r#"{"choices":[{"finish_reason":"stop","message":{"content":"你好"}}]}"#;
        let ok = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ok_body}",
            ok_body.len()
        );
        let (url, task) = multi_response_server(vec![reject, ok]);
        let config = crate::StoredProviderConfig {
            vendor_name: "OpenAI".into(),
            api_key: "dummy".into(),
            base_url: url,
            model: "custom-model".into(),
            models: vec!["custom-model".into()],
        };
        let result = tauri::async_runtime::block_on(crate::request_translation_with_config_streaming(
            "openai".into(),
            "custom-model".into(),
            "Hello".into(),
            UserPreferences::default(),
            config,
            crate::TargetLanguage::Chinese,
            |_| {},
        ))
        .unwrap();
        let requests = task.join().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].contains("\"stream\":true"));
        assert!(requests[1].contains("\"stream\":false"));
        assert_eq!(result.translation.as_deref(), Some("你好"));
    }
}

