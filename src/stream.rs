//! Parsing for streamed and full `chat.completion` responses.
//!
//! [`StreamChunk::from_json`] reads one SSE payload (a chunk or a full
//! completion object) into the parts both apps need: text, reasoning text,
//! tool-call deltas, finish reason, token usage and API errors.

use serde_json::Value;

use crate::tools::ToolCallDelta;
use crate::Usage;

/// Plain text of a content or reasoning value. Handles a string, an array of
/// strings or parts (`{"text": ...}` or `{"content": ...}`), and a single
/// object with `text` or `content`. Anything else is empty.
pub fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| match p {
                Value::String(s) => Some(s.clone()),
                Value::Object(o) => o
                    .get("text")
                    .or_else(|| o.get("content"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(""),
        Value::Object(o) => o
            .get("text")
            .or_else(|| o.get("content"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

/// One choice of a streamed chunk or full reply.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StreamChoice {
    pub index: usize,
    /// Answer text piece (`delta.content` or `message.content`).
    pub content: String,
    /// Reasoning text from `reasoning_content`, `reasoning` and `thinking`,
    /// concatenated in that order. Empty when the provider sent none.
    pub reasoning: String,
    /// Tool-call deltas from `tool_calls` (or the legacy `function_call`).
    pub tool_calls: Vec<ToolCallDelta>,
    /// Provider finish reason, when not null/empty.
    pub finish_reason: Option<String>,
}

/// One parsed SSE payload or full reply object.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StreamChunk {
    /// API error message when the payload carries a non-null `error`.
    pub error: Option<String>,
    /// Token usage when the payload carries a `usage` object.
    pub usage: Option<Usage>,
    pub choices: Vec<StreamChoice>,
}

impl StreamChunk {
    /// Reads one JSON value shaped like an OpenAI chunk or completion.
    ///
    /// Usage is read even when `choices` is empty (OpenAI sends usage in a
    /// final chunk with `choices: []`). A payload with no `choices` and no
    /// error still yields its usage.
    pub fn from_json(v: &Value) -> Self {
        let error = v.get("error").filter(|e| !e.is_null()).map(|err| {
            err.get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| err.as_str().map(str::to_string))
                .unwrap_or_else(|| err.to_string())
        });
        let usage = Usage::from_chunk(v);
        let mut choices = Vec::new();
        if let Some(arr) = v.get("choices").and_then(Value::as_array) {
            for (pos, choice) in arr.iter().enumerate() {
                let index = choice
                    .get("index")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize)
                    .unwrap_or(pos);
                let finish_reason = choice
                    .get("finish_reason")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let mut content = String::new();
                let mut reasoning = String::new();
                let mut tool_calls = Vec::new();
                if let Some(delta) = choice.get("delta").or_else(|| choice.get("message")) {
                    if let Some(c) = delta.get("content") {
                        content = text_of(c);
                    }
                    for key in ["reasoning_content", "reasoning", "thinking"] {
                        if let Some(r) = delta.get(key) {
                            reasoning.push_str(&text_of(r));
                        }
                    }
                    if let Some(tcs) = delta.get("tool_calls").and_then(Value::as_array) {
                        for (p, tc) in tcs.iter().enumerate() {
                            if let Some(d) = ToolCallDelta::from_json(tc, p) {
                                tool_calls.push(d);
                            }
                        }
                    } else if let Some(fc) = delta.get("function_call").filter(|f| f.is_object()) {
                        let id = delta
                            .get("tool_call_id")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let mut call = serde_json::Map::new();
                        call.insert("index".to_string(), serde_json::json!(0));
                        call.insert("id".to_string(), serde_json::json!(id));
                        call.insert("function".to_string(), fc.clone());
                        if let Some(d) = ToolCallDelta::from_json(&Value::Object(call), 0) {
                            tool_calls.push(d);
                        }
                    }
                }
                choices.push(StreamChoice {
                    index,
                    content,
                    reasoning,
                    tool_calls,
                    finish_reason,
                });
            }
        }
        StreamChunk {
            error,
            usage,
            choices,
        }
    }

    /// Parse one SSE `data:` payload string. Returns `None` for anything that
    /// is not a JSON object/array (the `[DONE]` marker, comments, junk).
    pub fn parse(data: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(data).ok()?;
        Some(Self::from_json(&v))
    }
}

/// Convenience for [`StreamChunk::from_json`].
pub fn parse_stream_chunk(v: &Value) -> StreamChunk {
    StreamChunk::from_json(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn text_of_reads_string_parts_and_objects() {
        assert_eq!(text_of(&json!("hi")), "hi");
        assert_eq!(
            text_of(&json!([{"type": "text", "text": "hel"}, {"type": "text", "text": "lo"}])),
            "hello"
        );
        assert_eq!(text_of(&json!(["a", {"content": "b"}, 5])), "ab");
        assert_eq!(text_of(&json!({"text": "x"})), "x");
        assert_eq!(text_of(&json!({"content": "y"})), "y");
        assert_eq!(text_of(&json!(null)), "");
        assert_eq!(text_of(&json!(7)), "");
    }

    #[test]
    fn parses_content_reasoning_and_finish_reason() {
        let chunk = StreamChunk::from_json(&json!({
            "choices": [{
                "index": 0,
                "delta": {
                    "content": "hello",
                    "reasoning_content": "think ",
                    "reasoning": "more"
                },
                "finish_reason": null
            }]
        }));
        assert!(chunk.error.is_none());
        assert!(chunk.usage.is_none());
        assert_eq!(chunk.choices.len(), 1);
        let c = &chunk.choices[0];
        assert_eq!(c.content, "hello");
        assert_eq!(c.reasoning, "think more");
        assert!(c.finish_reason.is_none());
        assert!(c.tool_calls.is_empty());

        let chunk = StreamChunk::from_json(&json!({
            "choices": [{"index": 0, "delta": {"thinking": "hmm"}, "finish_reason": "stop"}]
        }));
        assert_eq!(chunk.choices[0].reasoning, "hmm");
        assert_eq!(chunk.choices[0].finish_reason.as_deref(), Some("stop"));
    }

    #[test]
    fn parses_full_message_response() {
        let chunk = StreamChunk::from_json(&json!({
            "object": "chat.completion",
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": [{"type": "text", "text": "full"}]},
                "finish_reason": "length"
            }],
            "usage": {"prompt_tokens": 4, "completion_tokens": 9}
        }));
        assert_eq!(chunk.choices[0].content, "full");
        assert_eq!(chunk.choices[0].finish_reason.as_deref(), Some("length"));
        assert_eq!(chunk.usage, Some(Usage::new(4, 9)));
    }

    #[test]
    fn parses_streamed_tool_calls_and_legacy_function_call() {
        let chunk = StreamChunk::from_json(&json!({
            "choices": [{
                "index": 0,
                "delta": {
                    "content": "",
                    "tool_calls": [{
                        "index": 0, "id": "call_1", "type": "function",
                        "function": {"name": "read_file", "arguments": "{\"path\":"}
                    }]
                },
                "finish_reason": null
            }]
        }));
        let tc = &chunk.choices[0].tool_calls[0];
        assert_eq!(tc.index, 0);
        assert_eq!(tc.id.as_deref(), Some("call_1"));
        assert_eq!(tc.name.as_deref(), Some("read_file"));
        assert_eq!(tc.arguments.as_deref(), Some("{\"path\":"));

        let chunk = StreamChunk::from_json(&json!({
            "choices": [{
                "index": 0,
                "delta": {
                    "function_call": {"name": "list_files", "arguments": "{}"},
                    "tool_call_id": "call_2"
                },
                "finish_reason": "tool_calls"
            }]
        }));
        let tc = &chunk.choices[0].tool_calls[0];
        assert_eq!(tc.index, 0);
        assert_eq!(tc.id.as_deref(), Some("call_2"));
        assert_eq!(tc.name.as_deref(), Some("list_files"));
        assert_eq!(tc.arguments.as_deref(), Some("{}"));
        assert_eq!(
            chunk.choices[0].finish_reason.as_deref(),
            Some("tool_calls")
        );
    }

    #[test]
    fn reads_usage_without_choices_and_ignores_null_usage() {
        let chunk = StreamChunk::from_json(&json!({
            "choices": [],
            "usage": {"prompt_tokens": 12, "completion_tokens": 30, "total_tokens": 42}
        }));
        assert!(chunk.choices.is_empty());
        assert_eq!(chunk.usage, Some(Usage::new(12, 30)));
        assert_eq!(chunk.usage.unwrap().total(), 42);

        let chunk = StreamChunk::from_json(&json!({"usage": null, "choices": []}));
        assert!(chunk.usage.is_none());

        // input_tokens / output_tokens are accepted as aliases.
        let chunk = StreamChunk::from_json(&json!({
            "usage": {"input_tokens": 3, "output_tokens": 5}
        }));
        assert_eq!(chunk.usage, Some(Usage::new(3, 5)));
    }

    #[test]
    fn reads_error_shapes_and_rejects_non_json() {
        let chunk = StreamChunk::from_json(&json!({"error": {"message": "rate limited"}}));
        assert_eq!(chunk.error.as_deref(), Some("rate limited"));
        let chunk = StreamChunk::from_json(&json!({"error": "bad key"}));
        assert_eq!(chunk.error.as_deref(), Some("bad key"));
        let chunk = StreamChunk::from_json(&json!({"error": null, "choices": []}));
        assert!(chunk.error.is_none());
        assert!(StreamChunk::parse("[DONE]").is_none());
        assert!(StreamChunk::parse("not json").is_none());
        let parsed = StreamChunk::parse(r#"{"choices":[{"delta":{"content":"ok"}}]}"#).unwrap();
        assert_eq!(parsed.choices[0].content, "ok");
        assert_eq!(parse_stream_chunk(&json!({})).choices.len(), 0);
    }

    #[test]
    fn missing_or_null_delta_is_tolerated() {
        let chunk = StreamChunk::from_json(&json!({
            "choices": [{"index": 0, "delta": null, "finish_reason": null}, {"index": 1}]
        }));
        assert_eq!(chunk.choices.len(), 2);
        assert_eq!(chunk.choices[0].index, 0);
        assert_eq!(chunk.choices[1].index, 1);
        assert!(chunk.choices[0].content.is_empty());
        assert!(chunk.choices[1].content.is_empty());
    }
}
