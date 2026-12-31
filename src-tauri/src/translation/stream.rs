//! OpenAI-compatible Server-Sent Events (SSE) and fallback JSON stream reader.
use std::time::{Duration, Instant};

use super::{
    api::{extract_content_text, validate_finish_reason, validated_translation_text},
    response::{
        format_body_error, is_retryable_transport_error, parse_json_bytes, ReadError, JSON_LIMIT,
    },
};

const STREAM_EMIT_INTERVAL: Duration = Duration::from_millis(16);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StreamUpdate {
    Text(String),
    Reset,
}

#[derive(Debug)]
pub(super) enum StreamReadError {
    Transport(ReadError),
    Validation(String),
}

pub(super) struct StreamedCompletion {
    pub(super) text: String,
    pub(super) reasoning_content: Option<String>,
}

#[derive(Default)]
struct SseStreamState {
    data_buf: String,
    accumulated: String,
    reasoning_buf: String,
    refusal_buf: String,
    finish_reason: Option<String>,
    saw_any_event: bool,
    done: bool,
    last_emit: Option<Instant>,
    last_emitted_len: usize,
    emitted_any: bool,
}

fn sse_error_message(payload: &serde_json::Value) -> Option<String> {
    let error = payload.get("error").filter(|value| !value.is_null())?;
    let message = error
        .as_str()
        .or_else(|| error.get("message").and_then(serde_json::Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| error.to_string());
    Some(message.chars().take(400).collect())
}

fn maybe_emit_stream_text(
    state: &mut SseStreamState,
    on_update: &mut dyn FnMut(StreamUpdate),
    force: bool,
) {
    let visible = state.accumulated.trim_start();
    if visible.is_empty() || visible.len() == state.last_emitted_len {
        return;
    }
    let now = Instant::now();
    let should_emit = force
        || match state.last_emit {
            None => true,
            Some(previous) => now.duration_since(previous) >= STREAM_EMIT_INTERVAL,
        };
    if should_emit {
        state.last_emit = Some(now);
        state.last_emitted_len = visible.len();
        state.emitted_any = true;
        on_update(StreamUpdate::Text(visible.to_string()));
    }
}

fn process_sse_json(
    payload: &serde_json::Value,
    state: &mut SseStreamState,
) -> Result<(), StreamReadError> {
    state.saw_any_event = true;
    if payload.pointer("/choices/0").is_none() {
        if let Some(detail) = sse_error_message(payload) {
            return Err(StreamReadError::Validation(format!("请求失败：{detail}")));
        }
        return Ok(());
    }
    let choice = &payload["choices"][0];
    if let Some(reason) = choice
        .get("finish_reason")
        .and_then(serde_json::Value::as_str)
        .filter(|reason| !reason.is_empty())
    {
        state.finish_reason = Some(reason.to_string());
    }
    if let Some(delta) = choice.get("delta") {
        if let Some(reasoning) = delta
            .get("reasoning_content")
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.is_empty())
        {
            state.reasoning_buf.push_str(reasoning);
        }
        if let Some(refusal) = delta
            .get("refusal")
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.is_empty())
        {
            state.refusal_buf.push_str(refusal);
        }
        let content = delta
            .get("content")
            .and_then(|value| extract_content_text(value, false))
            .or_else(|| {
                delta
                    .get("text")
                    .and_then(|value| extract_content_text(value, false))
            });
        if let Some(piece) = content {
            state.accumulated.push_str(&piece);
        }
    } else {
        if let Some(reasoning) = choice
            .pointer("/message/reasoning_content")
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.is_empty())
        {
            if state.reasoning_buf.is_empty() {
                state.reasoning_buf.push_str(reasoning);
            }
        }
        if let Some(refusal) = choice
            .pointer("/message/refusal")
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.is_empty())
        {
            if state.refusal_buf.is_empty() {
                state.refusal_buf.push_str(refusal);
            }
        }
        if state.accumulated.is_empty() {
            let content = choice
                .pointer("/message/content")
                .and_then(|value| extract_content_text(value, false))
                .or_else(|| {
                    choice
                        .get("text")
                        .and_then(|value| extract_content_text(value, false))
                });
            if let Some(piece) = content {
                state.accumulated.push_str(&piece);
            }
        }
    }
    Ok(())
}

fn process_sse_payload(
    payload: &str,
    state: &mut SseStreamState,
) -> Result<(), StreamReadError> {
    let trimmed = payload.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if trimmed == "[DONE]" {
        state.saw_any_event = true;
        state.done = true;
        return Ok(());
    }
    let value: serde_json::Value = serde_json::from_str(trimmed).map_err(|error| {
        StreamReadError::Transport(ReadError::non_retryable(format!(
            "接口未返回有效的流式 JSON 数据：{error}"
        )))
    })?;
    process_sse_json(&value, state)
}

fn process_sse_line(
    line: &str,
    state: &mut SseStreamState,
) -> Result<(), StreamReadError> {
    if line.is_empty() {
        if !state.data_buf.is_empty() {
            let payload = std::mem::take(&mut state.data_buf);
            process_sse_payload(&payload, state)?;
        }
        return Ok(());
    }
    if line.starts_with(':') {
        return Ok(());
    }
    if let Some(rest) = line.strip_prefix("data:") {
        let data = rest.strip_prefix(' ').unwrap_or(rest);
        if data.trim() == "[DONE]" {
            if !state.data_buf.is_empty() {
                let payload = std::mem::take(&mut state.data_buf);
                process_sse_payload(&payload, state)?;
            }
            state.saw_any_event = true;
            state.done = true;
            return Ok(());
        }
        if state.data_buf.is_empty() {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(data) {
                process_sse_json(&value, state)?;
                return Ok(());
            }
            state.data_buf.push_str(data);
        } else {
            state.data_buf.push('\n');
            state.data_buf.push_str(data);
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&state.data_buf) {
                state.data_buf.clear();
                process_sse_json(&value, state)?;
            }
        }
    }
    Ok(())
}

fn finalize_json_completion(bytes: &[u8]) -> Result<StreamedCompletion, StreamReadError> {
    let payload = parse_json_bytes(bytes).map_err(StreamReadError::Transport)?;
    let text = validated_translation_text(&payload).map_err(StreamReadError::Validation)?;
    let reasoning_content = payload
        .pointer("/choices/0/message/reasoning_content")
        .and_then(serde_json::Value::as_str)
        .filter(|reasoning| !reasoning.is_empty())
        .map(str::to_string);
    Ok(StreamedCompletion { text, reasoning_content })
}

pub(super) async fn read_chat_completion_stream(
    mut response: reqwest::Response,
    chunk_timeout: Duration,
    on_update: &mut (dyn FnMut(StreamUpdate) + Send),
) -> Result<StreamedCompletion, StreamReadError> {
    if response.content_length().is_some_and(|length| length > JSON_LIMIT as u64) {
        return Err(StreamReadError::Transport(ReadError::non_retryable(format!(
            "接口响应超过大小上限（{JSON_LIMIT} 字节）。"
        ))));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum StreamMode {
        Detecting,
        Sse,
        Json,
    }
    let mut mode = if content_type.contains("text/event-stream") {
        StreamMode::Sse
    } else if content_type.contains("application/json") {
        StreamMode::Json
    } else {
        StreamMode::Detecting
    };
    let mut total_bytes: usize = 0;
    let mut raw_buf: Vec<u8> = Vec::new();
    let mut state = SseStreamState::default();

    loop {
        let next_chunk = match tokio::time::timeout(chunk_timeout, response.chunk()).await {
            Ok(Ok(chunk)) => chunk,
            Ok(Err(error)) => {
                let retryable = !state.emitted_any && is_retryable_transport_error(&error);
                return Err(StreamReadError::Transport(ReadError {
                    message: format_body_error(error),
                    retryable,
                }));
            }
            Err(_) => {
                return Err(StreamReadError::Transport(ReadError::non_retryable(
                    "读取响应超时，服务可能正忙或正在排队，请稍后重试。",
                )));
            }
        };
        let Some(chunk) = next_chunk else {
            break;
        };
        if chunk.len() > JSON_LIMIT.saturating_sub(total_bytes) {
            return Err(StreamReadError::Transport(ReadError::non_retryable(format!(
                "接口响应超过大小上限（{JSON_LIMIT} 字节）。"
            ))));
        }
        total_bytes += chunk.len();
        raw_buf.extend_from_slice(&chunk);

        if total_bytes == raw_buf.len() && raw_buf.starts_with(&[0x1f, 0x8b]) {
            return Err(StreamReadError::Transport(ReadError::non_retryable(
                "接口返回了未预期的 gzip 压缩响应，请检查代理或网关配置。",
            )));
        }

        if mode == StreamMode::Detecting {
            if let Some(&first_byte) = raw_buf.iter().find(|byte| !byte.is_ascii_whitespace()) {
                mode = if matches!(first_byte, b'{' | b'[') {
                    StreamMode::Json
                } else {
                    StreamMode::Sse
                };
            }
        }

        if mode == StreamMode::Sse {
            while let Some(newline_pos) = raw_buf.iter().position(|&byte| byte == b'\n') {
                let line_bytes: Vec<u8> = raw_buf.drain(..=newline_pos).collect();
                let line = String::from_utf8_lossy(&line_bytes);
                let line = line.trim_end_matches(['\r', '\n']);
                process_sse_line(line, &mut state)?;
                if state.done {
                    break;
                }
            }
            maybe_emit_stream_text(&mut state, on_update, false);
            if state.done {
                break;
            }
        }
    }

    match mode {
        StreamMode::Detecting => Err(StreamReadError::Transport(ReadError {
            message: "接口返回了空响应体，服务可能正忙或连接被提前中断，请稍后重试。".to_string(),
            retryable: true,
        })),
        StreamMode::Json => finalize_json_completion(&raw_buf),
        StreamMode::Sse => {
            if !state.done && !raw_buf.is_empty() {
                let line = String::from_utf8_lossy(&raw_buf);
                let line = line.trim_end_matches(['\r', '\n']);
                process_sse_line(line, &mut state)?;
            }
            if !state.data_buf.is_empty() {
                let payload = std::mem::take(&mut state.data_buf);
                process_sse_payload(&payload, &mut state)?;
            }
            if !state.saw_any_event && state.accumulated.is_empty() {
                return Err(StreamReadError::Transport(ReadError {
                    message: "接口返回了空响应体，服务可能正忙或连接被提前中断，请稍后重试。".to_string(),
                    retryable: !state.emitted_any,
                }));
            }
            validate_finish_reason(state.finish_reason.as_deref())
                .map_err(StreamReadError::Validation)?;
            if !state.refusal_buf.trim().is_empty() {
                return Err(StreamReadError::Validation("模型拒绝了本次翻译请求。".to_string()));
            }
            let text = state.accumulated.trim().to_string();
            if text.is_empty() {
                return Err(StreamReadError::Validation("没有返回翻译结果。".to_string()));
            }
            let reasoning_content = (!state.reasoning_buf.is_empty()).then_some(state.reasoning_buf);
            Ok(StreamedCompletion { text, reasoning_content })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_line_parser_accumulates_deltas_ignores_reasoning_and_comments() {
        let mut state = SseStreamState::default();
        let lines = [
            ": keep-alive",
            "event: message",
            r#"data: {"choices":[{"delta":{"reasoning_content":"think step 1","content":""}}]}"#,
            "",
            r#"data: {"choices":[{"delta":{"content":"  Hello"}}]}"#,
            "",
            r#"data: {"choices":[{"delta":{"content":" world"}}]}"#,
            "",
            r#"data: {"choices":[{"delta":{"content":[{"type":"thinking","text":"hidden"},{"type":"text","text":"!"}]}}]}"#,
            "",
            r#"data: {"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
            "",
            "data: [DONE]",
        ];
        let mut emitted = Vec::new();
        for line in lines {
            process_sse_line(line, &mut state).unwrap();
            maybe_emit_stream_text(&mut state, &mut |update| emitted.push(update), true);
            if state.done {
                break;
            }
        }
        assert!(state.done);
        assert_eq!(state.reasoning_buf, "think step 1");
        assert_eq!(state.finish_reason.as_deref(), Some("stop"));
        assert_eq!(state.accumulated.trim(), "Hello world!");
        assert_eq!(
            emitted,
            vec![
                StreamUpdate::Text("Hello".to_string()),
                StreamUpdate::Text("Hello world".to_string()),
                StreamUpdate::Text("Hello world!".to_string()),
            ]
        );
    }

    #[test]
    fn sse_line_parser_handles_compact_multiline_and_inline_errors() {
        let mut state = SseStreamState::default();
        // Compact `data:{...}` without space and without trailing blank line.
        process_sse_line(r#"data:{"choices":[{"delta":{"content":"你好"}}]}"#, &mut state).unwrap();
        // Multi-line JSON split across consecutive `data:` lines.
        process_sse_line(r#"data: {"choices":[{"delta":"#, &mut state).unwrap();
        process_sse_line(r#"data: {"content":"世界"}}]}"#, &mut state).unwrap();
        process_sse_line("", &mut state).unwrap();
        assert_eq!(state.accumulated, "你好世界");

        // Inline error payload inside HTTP 200 SSE stream.
        let mut err_state = SseStreamState::default();
        let err = process_sse_line(
            r#"data: {"error":{"message":"rate limit exceeded"}}"#,
            &mut err_state,
        )
        .unwrap_err();
        match err {
            StreamReadError::Validation(msg) => assert!(msg.contains("rate limit exceeded")),
            StreamReadError::Transport(other) => panic!("expected validation error, got {:?}", other),
        }
    }
}
