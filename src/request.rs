//! Request options, OpenAI request bodies and per-reply stream state.
//!
//! These helpers sit on top of the core wire rules (`parse_stops`,
//! `parse_max_tokens`, `StopFilter`, `Usage`, `finish_reason`) so apps do not
//! need to carry their own copies of the request/reply glue.

use serde_json::{json, Value};

use crate::{finish_reason, parse_max_tokens, parse_stops, StopFilter, Usage, DEFAULT_MAX_TOKENS};

/// Options for one chat request: stop sequences and the max-token alias.
///
/// The values are parsed with [`parse_stops`] and [`parse_max_tokens`]; this
/// type carries the parsed values through the request builder and reply state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestOptions {
    pub max_completion_tokens: Option<u64>,
    pub max_tokens: Option<u64>,
    pub stops: Vec<String>,
}

impl RequestOptions {
    /// Read request options from a JSON request body or config object.
    pub fn from_json(req: &Value) -> Self {
        Self {
            max_completion_tokens: req.get("max_completion_tokens").and_then(Value::as_u64),
            max_tokens: req.get("max_tokens").and_then(Value::as_u64),
            stops: parse_stops(&req["stop"]),
        }
    }

    /// Read request options from a config object using the same keys.
    pub fn from_config(config: &Value) -> Self {
        Self::from_json(config)
    }

    /// True when no stop sequences and no token limits are set.
    pub fn is_empty(&self) -> bool {
        self.max_completion_tokens.is_none() && self.max_tokens.is_none() && self.stops.is_empty()
    }

    /// The effective token limit, or `None` when neither key is set.
    ///
    /// `max_completion_tokens` takes precedence over `max_tokens`, as in
    /// [`parse_max_tokens`].
    pub fn limit(&self) -> Option<u64> {
        if self.max_completion_tokens.is_none() && self.max_tokens.is_none() {
            return None;
        }
        let mut spec = serde_json::Map::new();
        if let Some(n) = self.max_completion_tokens {
            spec.insert("max_completion_tokens".to_string(), json!(n));
        }
        if let Some(n) = self.max_tokens {
            spec.insert("max_tokens".to_string(), json!(n));
        }
        Some(parse_max_tokens(&Value::Object(spec)) as u64)
    }

    /// The effective generated-token limit, or [`DEFAULT_MAX_TOKENS`].
    pub fn max_new(&self) -> usize {
        self.limit()
            .map(|n| n as usize)
            .unwrap_or(DEFAULT_MAX_TOKENS)
    }

    /// Replace any of the stops, `max_tokens`, or `max_completion_tokens`.
    pub fn with_overrides(
        mut self,
        stops: Option<Vec<String>>,
        max_tokens: Option<u64>,
        max_completion_tokens: Option<u64>,
    ) -> Self {
        if let Some(list) = stops {
            self.stops = parse_stops(&json!(list));
        }
        if let Some(n) = max_tokens {
            self.max_tokens = Some(n);
        }
        if let Some(n) = max_completion_tokens {
            self.max_completion_tokens = Some(n);
        }
        self
    }
}

/// Build the OpenAI `/chat/completions` JSON body for one step.
///
/// `tools` adds both `tools` and `tool_choice: "auto"` when present. The
/// effective limit is emitted as `max_tokens`, and non-empty stops as `stop`.
pub fn chat_request_body(
    model: &str,
    messages: &[Value],
    tools: Option<&[Value]>,
    options: &RequestOptions,
    stream: bool,
) -> Value {
    let mut body = serde_json::Map::new();
    body.insert("model".to_string(), json!(model));
    body.insert("stream".to_string(), json!(stream));
    body.insert("messages".to_string(), json!(messages));
    if let Some(tools) = tools {
        body.insert("tools".to_string(), json!(tools));
        body.insert("tool_choice".to_string(), json!("auto"));
    }
    if let Some(limit) = options.limit() {
        body.insert("max_tokens".to_string(), json!(limit));
    }
    if !options.stops.is_empty() {
        body.insert("stop".to_string(), json!(options.stops));
    }
    Value::Object(body)
}

/// Per-reply streaming state built on [`StopFilter`], [`Usage`] and
/// [`finish_reason`].
///
/// It holds stop state, provider usage and the server finish reason for one
/// attempt. A later non-zero usage object replaces the totals; an empty
/// `0/0` usage update is ignored once a non-zero total was seen.
#[derive(Debug, Clone)]
pub struct ReplyState {
    stop: StopFilter,
    max_new: usize,
    server_finish: Option<String>,
    usage: Usage,
    hit_stop: bool,
}

impl ReplyState {
    /// Start a reply for `options`. `max_new` of 0 uses `options.max_new()`.
    pub fn new(options: &RequestOptions, max_new: usize) -> Self {
        let max_new = if max_new == 0 {
            options.max_new()
        } else {
            max_new
        };
        Self {
            stop: StopFilter::new(&options.stops),
            max_new,
            server_finish: None,
            usage: Usage::default(),
            hit_stop: false,
        }
    }

    /// Add generated text and return the part safe to emit now.
    pub fn push_text(&mut self, text: &str) -> String {
        let out = self.stop.push(text);
        if self.stop.hit() {
            self.hit_stop = true;
        }
        out
    }

    /// Flush the text held back by [`StopFilter`] at the end of a reply.
    pub fn finish_text(&mut self) -> String {
        self.stop.finish()
    }

    /// True once a stop sequence was seen.
    pub fn hit_stop(&self) -> bool {
        self.hit_stop || self.stop.hit()
    }

    /// Record the server's `finish_reason` (`stop`, `length`, ...).
    pub fn note_finish_reason(&mut self, reason: &str) {
        if !reason.is_empty() {
            self.server_finish = Some(reason.to_string());
        }
    }

    /// Record provider usage. An empty `0/0` update does not overwrite a
    /// non-zero total.
    pub fn note_usage(&mut self, usage: Usage) {
        if usage.prompt_tokens > 0 || usage.completion_tokens > 0 || self.usage.total() == 0 {
            self.usage = usage;
        }
    }

    /// The latest token totals.
    pub fn usage(&self) -> Usage {
        self.usage
    }

    /// Final `stop` or `length`, combining stop hits and the server reason.
    pub fn finish_reason(&self) -> &'static str {
        let server = self.server_finish.as_deref();
        let length_seen = server == Some("length");
        let stopped_naturally = self.hit_stop() || server == Some("stop") || server.is_none();
        let gen_tokens = if length_seen {
            self.usage.completion_tokens.max(self.max_new)
        } else {
            self.usage.completion_tokens
        };
        finish_reason(stopped_naturally, gen_tokens, self.max_new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_options_parse_and_override() {
        let opts = RequestOptions::from_json(&json!({
            "max_completion_tokens": 64,
            "max_tokens": 10,
            "stop": ["END", ""]
        }));
        assert_eq!(opts.max_completion_tokens, Some(64));
        assert_eq!(opts.max_tokens, Some(10));
        assert_eq!(opts.stops, vec!["END".to_string()]);
        assert!(!opts.is_empty());
        assert_eq!(opts.limit(), Some(64));
        assert_eq!(opts.max_new(), 64);

        let opts = RequestOptions::from_json(&json!({"max_tokens": 12}));
        assert_eq!(opts.limit(), Some(12));
        let opts = opts.with_overrides(Some(vec!["STOP".into()]), Some(20), Some(30));
        assert_eq!(opts.limit(), Some(30));
        assert_eq!(opts.stops, vec!["STOP".to_string()]);

        let empty = RequestOptions::default();
        assert!(empty.is_empty());
        assert_eq!(empty.limit(), None);
        assert_eq!(empty.max_new(), DEFAULT_MAX_TOKENS);
    }

    #[test]
    fn request_options_from_config_and_empty_stops() {
        let opts = RequestOptions::from_config(&json!({"stop": "END", "max_tokens": 0}));
        assert_eq!(opts.stops, vec!["END".to_string()]);
        assert_eq!(opts.limit(), Some(1));
        assert!(!opts.is_empty());
        assert!(RequestOptions::from_json(&json!({})).is_empty());
    }

    #[test]
    fn request_body_includes_stream_tools_limit_and_stops() {
        let messages = vec![json!({"role": "user", "content": "hi"})];
        let tools = vec![json!({"type": "function", "function": {"name": "t"}})];
        let opts = RequestOptions::from_json(&json!({"max_tokens": 42, "stop": "END"}));
        let body = chat_request_body("m", &messages, Some(&tools), &opts, true);
        assert_eq!(body["model"], "m");
        assert_eq!(body["stream"], true);
        assert_eq!(body["messages"], json!(messages));
        assert_eq!(body["tools"], json!(tools));
        assert_eq!(body["tool_choice"], "auto");
        assert_eq!(body["max_tokens"], 42);
        assert_eq!(body["stop"], json!(["END"]));

        let plain = chat_request_body("m", &messages, None, &RequestOptions::default(), false);
        assert_eq!(plain["stream"], false);
        assert!(plain.get("tools").is_none());
        assert!(plain.get("tool_choice").is_none());
        assert!(plain.get("max_tokens").is_none());
        assert!(plain.get("stop").is_none());
    }

    #[test]
    fn reply_state_streams_stop_filtered_text_and_finish_reason() {
        let opts = RequestOptions::from_json(&json!({"stop": "END"}));
        let mut reply = ReplyState::new(&opts, 0);
        assert_eq!(reply.push_text("hello EN"), "hello ");
        assert!(!reply.hit_stop());
        assert_eq!(reply.push_text("D more"), "");
        assert!(reply.hit_stop());
        assert_eq!(reply.finish_text(), "");
        reply.note_finish_reason("length");
        reply.note_usage(Usage::new(3, 4));
        assert_eq!(reply.usage(), Usage::new(3, 4));
        assert_eq!(reply.finish_reason(), "stop");

        let mut reply = ReplyState::new(&RequestOptions::default(), 5);
        assert_eq!(reply.push_text("abc"), "abc");
        assert_eq!(reply.finish_text(), "");
        reply.note_finish_reason("length");
        reply.note_usage(Usage::new(1, 5));
        assert_eq!(reply.finish_reason(), "length");
    }

    #[test]
    fn reply_state_keeps_nonzero_usage_and_handles_length_limit() {
        let mut reply = ReplyState::new(&RequestOptions::default(), 8);
        reply.note_usage(Usage::new(2, 3));
        reply.note_usage(Usage::default());
        assert_eq!(reply.usage(), Usage::new(2, 3));
        reply.note_finish_reason("length");
        assert_eq!(reply.finish_reason(), "length");
        reply.note_finish_reason("stop");
        assert_eq!(reply.finish_reason(), "stop");

        let opts = RequestOptions::from_json(&json!({"max_completion_tokens": 8}));
        let mut reply = ReplyState::new(&opts, 0);
        reply.note_usage(Usage::new(1, 8));
        assert_eq!(reply.usage(), Usage::new(1, 8));
        // Without a server reason the reply is treated as a natural stop.
        assert_eq!(reply.finish_reason(), "stop");
        reply.note_finish_reason("length");
        assert_eq!(reply.finish_reason(), "length");
    }
}
