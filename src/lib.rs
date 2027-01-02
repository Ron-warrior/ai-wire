//! Shared OpenAI-compatible chat wire layer for glint and rusk.
//!
//! Both apps speak the OpenAI `/v1/chat/completions` shape: request messages,
//! `stop` sequences, streamed text, finish reasons and usage counts. This crate
//! holds that one implementation so a fix or new rule lands in both apps at once.
//!
//! No network code and no app code lives here. Keep it small and testable.
//! For a failed request, [`RetryBackoff`] and [`retry_with_backoff`] retry
//! with exponential backoff, a delay cap and equal jitter. They retry only
//! HTTP 429 and 5xx; every other status returns at once.

use serde_json::{json, Value};

pub mod capabilities;
pub mod fallback;
pub mod models;
pub mod request;
pub mod retry;
pub mod stream;
pub mod tools;

pub use capabilities::{Capability, ProviderAccess, ProviderCapabilities};
pub use fallback::{
    clean_base_url, dedupe_providers, fallback_notice, fallback_reason, model_allowed, models_url,
    next_matching_index, next_supporting_provider, next_supporting_provider_all, same_base_url,
    should_try_next, FallbackChain, ProviderSpec,
};
pub use models::{
    model_listed, normalize_model_id, parse_model_ids, parse_models, pick_available_model,
    ModelInfo,
};
pub use request::{chat_request_body, ReplyState, RequestOptions};
pub use retry::{
    error_code, error_message, is_retryable_status, parse_retry_after, retry_after_from_body,
    retry_with_backoff, RetryBackoff, RetryPolicy, WireError,
};
pub use stream::{parse_stream_chunk, text_of, StreamChoice, StreamChunk};
pub use tools::{
    assistant_tool_calls_message, tool_result_message, tool_result_message_for, FunctionDef,
    PartialToolCall, ToolCall, ToolCallAccumulator, ToolCallDelta, ToolDef,
};

/// Default answer limit when a request gives neither `max_completion_tokens`
/// nor `max_tokens`.
pub const DEFAULT_MAX_TOKENS: usize = 8192;

/// Most stop sequences a request may carry.
pub const MAX_STOPS: usize = 16;

/// One chat message in the OpenAI shape.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    pub reasoning: String,
}

/// Reads `messages` from a chat request body.
///
/// `content` may be a string or an array of parts; the text of all parts is
/// joined. Reasoning is read from `reasoning_content` or `reasoning`.
pub fn parse_messages(req: &Value) -> Vec<ChatMessage> {
    req["messages"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|m| ChatMessage {
                    role: m["role"].as_str().unwrap_or("user").into(),
                    content: crate::stream::text_of(&m["content"]),
                    reasoning: m
                        .get("reasoning_content")
                        .filter(|v| !v.is_null())
                        .or_else(|| m.get("reasoning").filter(|v| !v.is_null()))
                        .map(crate::stream::text_of)
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `stop` may be one string or an array of strings. Empty ones are ignored and
/// the list is capped at [`MAX_STOPS`].
pub fn parse_stops(v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    match v {
        Value::String(s) => {
            if !s.is_empty() {
                out.push(s.clone());
            }
        }
        Value::Array(items) => {
            for item in items {
                if let Some(s) = item.as_str() {
                    if !s.is_empty() {
                        out.push(s.to_string());
                    }
                }
            }
        }
        _ => {}
    }
    out.truncate(MAX_STOPS);
    out
}

/// Byte limit from a request: `max_completion_tokens` first, then `max_tokens`,
/// then [`DEFAULT_MAX_TOKENS`]. Always at least 1.
pub fn parse_max_tokens(req: &Value) -> usize {
    req["max_completion_tokens"]
        .as_u64()
        .or_else(|| req["max_tokens"].as_u64())
        .unwrap_or(DEFAULT_MAX_TOKENS as u64)
        .max(1) as usize
}

/// Finds the first place any stop string begins in `text`.
pub fn earliest_stop(text: &str, stops: &[String]) -> Option<usize> {
    stops
        .iter()
        .filter_map(|stop| text.find(stop.as_str()))
        .min()
}

/// Trims streamed answer text at the first stop sequence. Text that might be the
/// start of a stop sequence is held back until the next piece arrives.
#[derive(Debug, Clone)]
pub struct StopFilter {
    stops: Vec<String>,
    pending: String,
    out: String,
    hit: bool,
}

impl StopFilter {
    pub fn new(stops: &[String]) -> Self {
        StopFilter {
            stops: stops.iter().filter(|s| !s.is_empty()).cloned().collect(),
            pending: String::new(),
            out: String::new(),
            hit: false,
        }
    }

    fn max_len(&self) -> usize {
        self.stops.iter().map(|s| s.len()).max().unwrap_or(0)
    }

    /// True once a stop sequence has been seen.
    pub fn hit(&self) -> bool {
        self.hit
    }

    /// Everything emitted so far (the answer without the stop sequence).
    pub fn text(&self) -> &str {
        &self.out
    }

    /// Adds a piece of generated text and returns the part that is safe to send now.
    pub fn push(&mut self, text: &str) -> String {
        if self.hit {
            return String::new();
        }
        self.pending.push_str(text);
        if self.stops.is_empty() {
            let emit = std::mem::take(&mut self.pending);
            self.out.push_str(&emit);
            return emit;
        }
        if let Some(pos) = earliest_stop(&self.pending, &self.stops) {
            let emit = self.pending[..pos].to_string();
            self.pending.clear();
            self.hit = true;
            self.out.push_str(&emit);
            return emit;
        }
        let hold = self.max_len().saturating_sub(1);
        if self.pending.len() <= hold {
            return String::new();
        }
        let mut cut = self.pending.len() - hold;
        while cut > 0 && !self.pending.is_char_boundary(cut) {
            cut -= 1;
        }
        let emit: String = self.pending.drain(..cut).collect();
        self.out.push_str(&emit);
        emit
    }

    /// Flushes the held-back tail at the end of the reply.
    pub fn finish(&mut self) -> String {
        let tail = std::mem::take(&mut self.pending);
        if !self.hit {
            self.out.push_str(&tail);
        }
        tail
    }
}

/// `stop` when the model stopped on its own or hit a stop string, `length` only
/// when it used up the whole limit.
pub fn finish_reason(hit_stop: bool, gen_tokens: usize, max_new: usize) -> &'static str {
    if hit_stop || gen_tokens < max_new {
        "stop"
    } else {
        "length"
    }
}

/// Token counts for a reply. `total` is always prompt plus completion.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
}

impl Usage {
    pub fn new(prompt_tokens: usize, completion_tokens: usize) -> Self {
        Usage {
            prompt_tokens,
            completion_tokens,
        }
    }

    pub fn total(&self) -> usize {
        self.prompt_tokens + self.completion_tokens
    }

    /// The OpenAI `usage` object. Extra app fields can be added under their own key.
    pub fn to_json(&self) -> Value {
        json!({
            "prompt_tokens": self.prompt_tokens,
            "completion_tokens": self.completion_tokens,
            "total_tokens": self.total(),
        })
    }

    /// Parse a `usage` object: `prompt_tokens` / `completion_tokens`, with
    /// `input_tokens` / `output_tokens` accepted as aliases. Missing counts
    /// are 0. Returns `None` when `v` is not an object.
    pub fn from_json(v: &Value) -> Option<Self> {
        let o = v.as_object()?;
        let count = |key: &str, alias: &str| {
            o.get(key)
                .or_else(|| o.get(alias))
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize
        };
        Some(Usage::new(
            count("prompt_tokens", "input_tokens"),
            count("completion_tokens", "output_tokens"),
        ))
    }

    /// Read the `usage` key of a response or streamed chunk object. Returns
    /// `None` when the key is missing, null or not an object.
    pub fn from_chunk(chunk: &Value) -> Option<Self> {
        let usage = chunk.get("usage")?;
        if !usage.is_object() {
            return None;
        }
        Usage::from_json(usage)
    }
}

/// Splits a byte stream into Server-Sent Events `data:` payloads.
///
/// Handles `\n` and `\r\n` line ends, ignores comments and other fields, and
/// keeps a partial line until the next chunk. Use [`is_done`] to spot the
/// `[DONE]` marker.
#[derive(Debug, Default)]
pub struct SseDecoder {
    buf: Vec<u8>,
}

impl SseDecoder {
    pub fn new() -> Self {
        SseDecoder { buf: Vec::new() }
    }

    /// Adds received bytes and returns every complete `data:` payload now ready.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let mut line: Vec<u8> = self.buf.drain(..=pos).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            if let Some(payload) = data_payload(&line) {
                out.push(payload);
            }
        }
        out
    }

    /// End of stream: returns the last payload if the stream did not end with a newline.
    pub fn finish(&mut self) -> Vec<String> {
        let line = std::mem::take(&mut self.buf);
        let mut line = line;
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        data_payload(&line).into_iter().collect()
    }
}

fn data_payload(line: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(line).ok()?;
    let rest = s.strip_prefix("data:")?;
    let payload = rest.strip_prefix(' ').unwrap_or(rest).trim_end();
    if payload.is_empty() {
        None
    } else {
        Some(payload.to_string())
    }
}

/// True for the OpenAI end-of-stream marker.
pub fn is_done(payload: &str) -> bool {
    payload.trim() == "[DONE]"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_accepts_a_string_or_a_list() {
        assert_eq!(parse_stops(&json!("END")), vec!["END".to_string()]);
        assert_eq!(
            parse_stops(&json!(["a", "", "b"])),
            vec!["a".to_string(), "b".to_string()]
        );
        assert!(parse_stops(&json!(null)).is_empty());
        assert!(parse_stops(&json!(5)).is_empty());
    }

    #[test]
    fn stop_list_is_capped() {
        let many: Vec<String> = (0..30).map(|i| i.to_string()).collect();
        assert_eq!(parse_stops(&json!(many)).len(), MAX_STOPS);
    }

    #[test]
    fn max_completion_tokens_is_used_when_given() {
        assert_eq!(
            parse_max_tokens(&json!({"max_completion_tokens": 64, "max_tokens": 10})),
            64
        );
        assert_eq!(parse_max_tokens(&json!({"max_tokens": 10})), 10);
        assert_eq!(parse_max_tokens(&json!({})), DEFAULT_MAX_TOKENS);
        assert_eq!(parse_max_tokens(&json!({"max_tokens": 0})), 1);
    }

    #[test]
    fn messages_are_parsed() {
        let req = json!({"messages": [
            {"role": "system", "content": "be brief"},
            {"role": "user", "content": [{"type": "text", "text": "hel"}, {"type": "text", "text": "lo"}]},
            {"role": "assistant", "content": "hi", "reasoning_content": "think"},
            {"role": "assistant", "content": "hi", "reasoning": "r"}
        ]});
        let m = parse_messages(&req);
        assert_eq!(m.len(), 4);
        assert_eq!(m[0].role, "system");
        assert_eq!(m[1].content, "hello");
        assert_eq!(m[2].reasoning, "think");
        assert_eq!(m[3].reasoning, "r");
        assert!(parse_messages(&json!({})).is_empty());
        // Parts may also use string entries or {"content": ...}; reasoning may be a list.
        let req = json!({"messages": [
            {"role": "user", "content": ["a", {"content": "b"}]},
            {"role": "assistant", "content": null, "reasoning": [{"text": "x"}]}
        ]});
        let m = parse_messages(&req);
        assert_eq!(m[0].content, "ab");
        assert_eq!(m[1].content, "");
        assert_eq!(m[1].reasoning, "x");
    }

    #[test]
    fn stop_filter_holds_back_partial_sequence() {
        let mut f = StopFilter::new(&["END".to_string()]);
        assert_eq!(f.push("hello EN"), "hello ");
        assert!(!f.hit());
        assert_eq!(f.push("D and more"), "");
        assert!(f.hit());
        assert_eq!(f.text(), "hello ");
        assert_eq!(f.push("later"), "");
        assert_eq!(f.text(), "hello ");
    }

    #[test]
    fn stop_filter_flushes_tail_when_no_stop_hits() {
        let mut f = StopFilter::new(&["END".to_string()]);
        assert_eq!(f.push("abc"), "a");
        assert!(!f.hit());
        assert_eq!(f.finish(), "bc");
        assert_eq!(f.text(), "abc");
    }

    #[test]
    fn stop_filter_passes_text_when_no_stop_configured() {
        let mut f = StopFilter::new(&[]);
        assert_eq!(f.push("abc"), "abc");
        assert_eq!(f.push("def"), "def");
        assert_eq!(f.text(), "abcdef");
    }

    #[test]
    fn stop_filter_uses_the_earliest_sequence() {
        let stops = vec!["ZZ".to_string(), "bc".to_string()];
        let mut f = StopFilter::new(&stops);
        assert_eq!(f.push("abcZZ"), "a");
        assert!(f.hit());
        assert_eq!(f.text(), "a");
    }

    #[test]
    fn stop_filter_handles_multi_byte_text() {
        let stops = vec!["é!".to_string()];
        let mut f = StopFilter::new(&stops);
        let first = f.push("café");
        assert!(!f.hit());
        assert_eq!(first, "caf");
        assert_eq!(f.push("!"), "");
        assert!(f.hit());
        assert_eq!(f.text(), "caf");
    }

    #[test]
    fn finish_reason_is_length_only_at_the_limit() {
        assert_eq!(finish_reason(false, 100, 100), "length");
        assert_eq!(finish_reason(false, 99, 100), "stop");
        assert_eq!(finish_reason(true, 100, 100), "stop");
    }

    #[test]
    fn usage_includes_total_tokens() {
        let u = Usage::new(12, 30).to_json();
        assert_eq!(u["prompt_tokens"], 12);
        assert_eq!(u["completion_tokens"], 30);
        assert_eq!(u["total_tokens"], 42);
        assert_eq!(Usage::new(1, 2).total(), 3);
        assert_eq!(
            Usage::from_json(&json!({"prompt_tokens": 5, "completion_tokens": 6})),
            Some(Usage::new(5, 6))
        );
        assert_eq!(
            Usage::from_json(&json!({"input_tokens": 2})),
            Some(Usage::new(2, 0))
        );
        assert_eq!(Usage::from_json(&json!(null)), None);
        assert_eq!(
            Usage::from_chunk(&json!({"usage": {"prompt_tokens": 1, "completion_tokens": 2}})),
            Some(Usage::new(1, 2))
        );
        assert_eq!(Usage::from_chunk(&json!({"usage": null})), None);
        assert_eq!(Usage::from_chunk(&json!({})), None);
    }

    #[test]
    fn sse_decoder_handles_split_chunks_and_crlf() {
        let mut d = SseDecoder::new();
        assert!(d.push(b"data: {\"a\":1}").is_empty());
        assert_eq!(
            d.push(b"\r\n\r\ndata: [DONE]\n"),
            vec!["{\"a\":1}".to_string(), "[DONE]".to_string()]
        );
        assert!(d.push(b": comment\n\nevent: ping\n").is_empty());
        assert_eq!(d.push(b"data: tail"), Vec::<String>::new());
        assert_eq!(d.finish(), vec!["tail".to_string()]);
    }

    #[test]
    fn done_marker_is_detected() {
        assert!(is_done("[DONE]"));
        assert!(is_done(" [DONE]\r"));
        assert!(!is_done("{\"done\":true}"));
    }
}
