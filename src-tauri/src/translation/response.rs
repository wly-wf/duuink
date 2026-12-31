//! Bounded HTTP reads and diagnostic transport error formatting.
//! Displaying 400 characters must not require downloading an arbitrarily large
//! error page first. Limits apply even without Content-Length.
use std::error::Error as StdError;
use reqwest::Response;

pub(crate) const JSON_LIMIT: usize = 4 * 1024 * 1024;
const ERROR_LIMIT: usize = 4096;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ReadError {
    pub(crate) message: String,
    pub(crate) retryable: bool,
}

impl ReadError {
    pub(crate) fn non_retryable(message: impl Into<String>) -> Self {
        Self { message: message.into(), retryable: false }
    }
}

pub(crate) fn is_timeout_error(error: &reqwest::Error) -> bool {
    if error.is_timeout() {
        return true;
    }
    let mut source = StdError::source(error);
    while let Some(cause) = source {
        let text = cause.to_string().to_ascii_lowercase();
        if text.contains("timed out")
            || text.contains("timeout")
            || text.contains("deadline")
            || text.contains("elapsed")
        {
            return true;
        }
        source = cause.source();
    }
    false
}

fn root_cause_detail(error: &reqwest::Error) -> Option<String> {
    let mut deepest = None;
    let mut source = StdError::source(error);
    while let Some(cause) = source {
        let text = cause.to_string();
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            deepest = Some(trimmed.chars().take(160).collect());
        }
        source = cause.source();
    }
    deepest
}

pub(crate) fn is_retryable_transport_error(error: &reqwest::Error) -> bool {
    if is_timeout_error(error) || error.is_builder() || error.is_redirect() {
        return false;
    }
    let mut source = StdError::source(error);
    while let Some(cause) = source {
        let text = cause.to_string().to_ascii_lowercase();
        if text.contains("certificate") || text.contains("tls") || text.contains("dns") {
            return false;
        }
        if text.contains("unexpected eof")
            || text.contains("early eof")
            || text.contains("connection reset")
            || text.contains("connection closed")
            || text.contains("connection aborted")
            || text.contains("forcibly closed")
            || text.contains("broken pipe")
            || text.contains("incomplete message")
            || text.contains("channel closed")
            || text.contains("goaway")
            || text.contains("stream")
        {
            return true;
        }
        source = cause.source();
    }
    error.is_body() || error.is_decode()
}

pub(crate) fn format_send_error(error: reqwest::Error) -> String {
    if is_timeout_error(&error) {
        return "请求超时，请检查网络、代理或稍后重试。".to_string();
    }
    let detail = root_cause_detail(&error);
    let base = error.without_url().to_string();
    match detail {
        Some(detail) if !base.contains(&detail) => format!("{base}（{detail}）"),
        _ => base,
    }
}

pub(crate) fn format_body_error(error: reqwest::Error) -> String {
    if is_timeout_error(&error) {
        return "读取响应超时，服务可能正忙或正在排队，请稍后重试。".to_string();
    }
    match root_cause_detail(&error) {
        Some(detail) => format!("读取响应中断（{detail}）"),
        None => format!("读取响应失败（{}）", error.without_url()),
    }
}

async fn read_bounded(mut response: Response, limit: usize) -> Result<Vec<u8>, ReadError> {
    if response.content_length().is_some_and(|length| length > limit as u64) {
        return Err(ReadError::non_retryable(format!("接口响应超过大小上限（{limit} 字节）。")));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        let retryable = is_retryable_transport_error(&error);
        ReadError {
            message: format_body_error(error),
            retryable,
        }
    })? {
        if chunk.len() > limit.saturating_sub(bytes.len()) {
            return Err(ReadError::non_retryable(format!("接口响应超过大小上限（{limit} 字节）。")));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub(crate) fn parse_json_bytes(bytes: &[u8]) -> Result<serde_json::Value, ReadError> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Err(ReadError {
            message: "接口返回了空响应体，服务可能正忙或连接被提前中断，请稍后重试。".to_string(),
            retryable: true,
        });
    }
    if bytes.starts_with(&[0x1f, 0x8b]) {
        return Err(ReadError::non_retryable(
            "接口返回了未预期的 gzip 压缩响应，请检查代理或网关配置。",
        ));
    }
    serde_json::from_slice(bytes)
        .map_err(|error| ReadError::non_retryable(format!("接口未返回有效的 JSON 响应：{error}")))
}

pub(crate) async fn read_json(response: Response) -> Result<serde_json::Value, ReadError> {
    let bytes = read_bounded(response, JSON_LIMIT).await?;
    parse_json_bytes(&bytes)
}

pub(crate) async fn error_detail(mut response: Response) -> String {
    let mut bytes = Vec::new();
    while bytes.len() < ERROR_LIMIT {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                let count = chunk.len().min(ERROR_LIMIT - bytes.len());
                bytes.extend_from_slice(&chunk[..count]);
            }
            _ => break,
        }
    }
    String::from_utf8_lossy(&bytes).chars().take(400).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::{Read, Write}, net::TcpListener, thread, time::Duration};

    fn response_with_timeout(raw: String, timeout: Duration, hold_open: Option<Duration>) -> Response {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut headers = Vec::new();
            let mut byte = [0];
            while socket.read_exact(&mut byte).is_ok() {
                headers.push(byte[0]);
                if headers.ends_with(b"\r\n\r\n") { break; }
            }
            // Early rejection can legitimately close the connection mid-write.
            let _ = socket.write_all(raw.as_bytes());
            let _ = socket.flush();
            if let Some(delay) = hold_open {
                thread::sleep(delay);
            }
        });
        tauri::async_runtime::block_on(async {
            reqwest::Client::builder().no_proxy().timeout(timeout).build().unwrap()
                .get(format!("http://{address}")).send().await.unwrap()
        })
    }

    fn response(raw: String) -> Response {
        response_with_timeout(raw, Duration::from_secs(2), None)
    }

    #[test]
    fn rejects_oversize_declared_and_chunked_bodies() {
        for raw in [
            "HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\n".to_string(),
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n4\r\n1234\r\n4\r\n5678\r\n0\r\n\r\n".to_string(),
        ] {
            let result = tauri::async_runtime::block_on(read_bounded(response(raw), 7));
            assert!(result.unwrap_err().message.contains("大小上限"));
        }
    }

    #[test]
    fn accepts_exact_limit_and_limits_error_preview() {
        let raw = "HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\n1234";
        assert_eq!(tauri::async_runtime::block_on(read_bounded(response(raw.into()), 4)).unwrap(), b"1234");
        let body = "x".repeat(ERROR_LIMIT * 2);
        let raw = format!("HTTP/1.1 500 Error\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        assert_eq!(tauri::async_runtime::block_on(error_detail(response(raw))).len(), 400);
    }

    #[test]
    fn body_timeout_reports_clear_timeout_without_retry() {
        let raw = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\n\n\r\n".to_string();
        let error = tauri::async_runtime::block_on(read_json(response_with_timeout(
            raw,
            Duration::from_millis(120),
            Some(Duration::from_millis(400)),
        )))
        .unwrap_err();
        assert!(error.message.contains("读取响应超时"), "unexpected message: {}", error.message);
        assert!(!error.retryable);
    }

    #[test]
    fn truncated_chunked_body_reports_root_cause_and_is_retryable() {
        let raw = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\n\n\r\n".to_string();
        let error = tauri::async_runtime::block_on(read_json(response(raw))).unwrap_err();
        assert!(error.message.contains("读取响应中断"), "unexpected message: {}", error.message);
        assert!(!error.message.contains("error decoding response body"));
        assert!(error.retryable);
    }

    #[test]
    fn whitespace_keepalive_body_is_handled_for_empty_and_valid_json() {
        let empty = "HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\n\n\n\n".to_string();
        let error = tauri::async_runtime::block_on(read_json(response(empty))).unwrap_err();
        assert!(error.message.contains("空响应体"), "unexpected message: {}", error.message);
        assert!(error.retryable);

        let keepalive_json = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n\n\n\r\na\r\n{\"ok\":1}\n\n\r\n0\r\n\r\n".to_string();
        let payload = tauri::async_runtime::block_on(read_json(response(keepalive_json))).unwrap();
        assert_eq!(payload["ok"], 1);
    }
}
