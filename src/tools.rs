//! Tool and function-call wire types for the OpenAI chat shape.
//!
//! Includes request definitions (`ToolDef`), assembled calls (`ToolCall`),
//! message helpers for assistant tool calls and tool results, and a streaming
//! accumulator for `tool_calls` deltas split across SSE chunks.

use serde_json::{json, Value};

/// A function definition inside an OpenAI `tools` entry.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDef {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

impl FunctionDef {
    pub fn new(name: impl Into<String>, description: impl Into<String>, parameters: Value) -> Self {
        FunctionDef {
            name: name.into(),
            description: description.into(),
            parameters,
        }
    }

    /// `{"name", "description", "parameters"}` as sent inside a tool.
    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "description": self.description,
            "parameters": self.parameters,
        })
    }
}

/// One entry of the `tools` array: a function tool definition.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDef {
    pub function: FunctionDef,
}

impl ToolDef {
    /// Tool definition with `type: "function"`.
    pub fn function(
        name: impl Into<String>,
        description: impl Into<String>,
        parameters: Value,
    ) -> Self {
        ToolDef {
            function: FunctionDef::new(name, description, parameters),
        }
    }

    /// `{"type":"function","function":{"name","description","parameters"}}`.
    pub fn to_json(&self) -> Value {
        json!({ "type": "function", "function": self.function.to_json() })
    }
}

/// One function call the model asked for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

impl ToolCall {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        arguments: impl Into<String>,
    ) -> Self {
        ToolCall {
            id: id.into(),
            name: name.into(),
            arguments: arguments.into(),
        }
    }

    /// Parse an OpenAI `tool_calls` entry, a legacy `function_call` entry, or
    /// a full `message` object carrying `tool_calls`. Arguments sent as a JSON
    /// object are stored as their JSON text. Returns `None` when there is no
    /// function name.
    pub fn from_json(v: &Value) -> Option<Self> {
        let func = v.get("function").unwrap_or(v);
        let name = func.get("name").and_then(Value::as_str)?.trim().to_string();
        if name.is_empty() {
            return None;
        }
        let arguments = match func.get("arguments") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Null) | None => String::new(),
            Some(other) => other.to_string(),
        };
        let id = v
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        Some(ToolCall {
            id,
            name,
            arguments,
        })
    }

    /// `{"id","type":"function","function":{"name","arguments"}}`.
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "type": "function",
            "function": { "name": self.name, "arguments": self.arguments },
        })
    }

    /// Parsed arguments object. Empty arguments become `{}`; invalid JSON is
    /// returned as the serde error.
    pub fn arguments_json(&self) -> Result<Value, serde_json::Error> {
        if self.arguments.trim().is_empty() {
            return Ok(json!({}));
        }
        serde_json::from_str(&self.arguments)
    }
}

/// Assistant message that carries the model's tool calls.
pub fn assistant_tool_calls_message(calls: &[ToolCall]) -> Value {
    let list: Vec<Value> = calls.iter().map(ToolCall::to_json).collect();
    json!({ "role": "assistant", "content": null, "tool_calls": list })
}

/// Tool-result message answering one tool call (by call id).
pub fn tool_result_message_for(call_id: &str, content: &str) -> Value {
    json!({ "role": "tool", "tool_call_id": call_id, "content": content })
}

/// Tool-result message answering `call`.
pub fn tool_result_message(call: &ToolCall, content: &str) -> Value {
    tool_result_message_for(&call.id, content)
}

/// One `tool_calls` delta from a streamed chunk.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToolCallDelta {
    pub index: usize,
    pub id: Option<String>,
    pub name: Option<String>,
    pub arguments: Option<String>,
}

impl ToolCallDelta {
    /// Parse one entry of a `tool_calls` array. `fallback_index` is used when
    /// the entry has no `index` (OpenAI sends the array position).
    pub fn from_json(v: &Value, fallback_index: usize) -> Option<Self> {
        let index = v
            .get("index")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(fallback_index);
        let id = v
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let func = v.get("function").unwrap_or(v);
        let name = func
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let arguments = func.get("arguments").and_then(|a| match a {
            Value::String(s) if !s.is_empty() => Some(s.clone()),
            Value::String(_) | Value::Null => None,
            other => Some(other.to_string()),
        });
        if id.is_none() && name.is_none() && arguments.is_none() {
            return None;
        }
        Some(ToolCallDelta {
            index,
            id,
            name,
            arguments,
        })
    }
}

/// A tool call being assembled from streamed deltas.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PartialToolCall {
    pub index: usize,
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// Accumulates `tool_calls` deltas split across streamed chunks.
///
/// Calls are keyed by their `index`. Function names may arrive repeated in
/// full or in pieces; both shapes are merged. The first time a name is seen
/// for a call it is announced by [`apply_deltas`](Self::apply_deltas), so a
/// caller can show "calling `name`..." once. [`finish`](Self::finish) returns
/// the assembled calls in index order, with a generated id (`call_001`, ...)
/// and `"{}"` arguments when the provider sent none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToolCallAccumulator {
    calls: Vec<PartialToolCall>,
    announced: Vec<String>,
}

impl ToolCallAccumulator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.calls.is_empty()
    }

    pub fn len(&self) -> usize {
        self.calls.len()
    }

    /// Calls seen so far, in arrival order.
    pub fn partials(&self) -> &[PartialToolCall] {
        &self.calls
    }

    fn slot(&mut self, index: usize) -> &mut PartialToolCall {
        if let Some(pos) = self.calls.iter().position(|c| c.index == index) {
            return &mut self.calls[pos];
        }
        self.calls.push(PartialToolCall {
            index,
            id: String::new(),
            name: String::new(),
            arguments: String::new(),
        });
        let pos = self.calls.len() - 1;
        &mut self.calls[pos]
    }

    /// Apply parsed deltas. Returns the tool names announced for the first
    /// time, in the order needed.
    pub fn apply_deltas(&mut self, deltas: &[ToolCallDelta]) -> Vec<String> {
        let mut announced_now = Vec::new();
        for delta in deltas {
            let index = delta.index;
            if let Some(id) = delta.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let slot = self.slot(index);
                if slot.id.is_empty() {
                    slot.id = id.to_string();
                }
            }
            if let Some(name) = delta.name.as_deref().filter(|s| !s.is_empty()) {
                let mut newly = None;
                {
                    let slot = self.slot(index);
                    let is_new = slot.name.is_empty();
                    if slot.name.is_empty() {
                        slot.name = name.to_string();
                    } else if slot.name == name || slot.name.ends_with(name) {
                        // Repeated full name: keep the current one.
                    } else if name.starts_with(&slot.name) {
                        slot.name = name.to_string();
                    } else {
                        slot.name.push_str(name);
                    }
                    if is_new {
                        newly = Some(slot.name.clone());
                    }
                }
                if let Some(name) = newly {
                    if !self.announced.contains(&name) {
                        self.announced.push(name.clone());
                        announced_now.push(name);
                    }
                }
            }
            if let Some(args) = delta.arguments.as_deref().filter(|s| !s.is_empty()) {
                self.slot(index).arguments.push_str(args);
            }
        }
        announced_now
    }

    /// Apply a raw `tool_calls` array (OpenAI stream delta or full message).
    pub fn apply_tool_calls(&mut self, arr: &[Value]) -> Vec<String> {
        let deltas: Vec<ToolCallDelta> = arr
            .iter()
            .enumerate()
            .filter_map(|(pos, tc)| ToolCallDelta::from_json(tc, pos))
            .collect();
        self.apply_deltas(&deltas)
    }

    /// Apply one raw `delta` or `message` object. Handles `tool_calls` and the
    /// legacy single `function_call` shape.
    pub fn apply_delta(&mut self, delta: &Value) -> Vec<String> {
        if let Some(tcs) = delta.get("tool_calls").and_then(Value::as_array) {
            return self.apply_tool_calls(tcs);
        }
        if let Some(fc) = delta.get("function_call").filter(|f| f.is_object()) {
            let id = delta
                .get("tool_call_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            let mut call = serde_json::Map::new();
            call.insert("index".to_string(), json!(0));
            call.insert("id".to_string(), json!(id));
            call.insert("function".to_string(), fc.clone());
            return self.apply_tool_calls(&[Value::Object(call)]);
        }
        Vec::new()
    }

    /// The assembled calls, sorted by stream index. Calls without a name are
    /// dropped; a missing id becomes `call_001`, `call_002`, ...; empty
    /// arguments become `{}`.
    pub fn finish(&self) -> Vec<ToolCall> {
        let mut calls = self.calls.clone();
        calls.sort_by_key(|c| c.index);
        let mut out = Vec::new();
        for (i, c) in calls.into_iter().enumerate() {
            let name = c.name.trim();
            if name.is_empty() {
                continue;
            }
            let id = match c.id.trim() {
                "" => format!("call_{:03}", i + 1),
                id => id.to_string(),
            };
            let arguments = if c.arguments.trim().is_empty() {
                "{}".to_string()
            } else {
                c.arguments
            };
            out.push(ToolCall {
                id,
                name: name.to_string(),
                arguments,
            });
        }
        out
    }

    /// Consumes the accumulator and returns [`finish`](Self::finish).
    pub fn into_tool_calls(self) -> Vec<ToolCall> {
        self.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_def_json_shape() {
        let def = ToolDef::function(
            "list_files",
            "List files",
            json!({"type": "object", "properties": {}}),
        );
        let v = def.to_json();
        assert_eq!(v["type"], "function");
        assert_eq!(v["function"]["name"], "list_files");
        assert_eq!(v["function"]["description"], "List files");
        assert_eq!(v["function"]["parameters"]["type"], "object");
    }

    #[test]
    fn tool_call_json_and_arguments() {
        let call = ToolCall::new("call_1", "read_file", "{\"path\":\"README.md\"}");
        let v = call.to_json();
        assert_eq!(v["id"], "call_1");
        assert_eq!(v["type"], "function");
        assert_eq!(v["function"]["name"], "read_file");
        assert_eq!(v["function"]["arguments"], "{\"path\":\"README.md\"}");
        assert_eq!(call.arguments_json().unwrap()["path"], "README.md");
        let empty = ToolCall::new("call_2", "list_files", "");
        assert_eq!(empty.arguments_json().unwrap(), json!({}));
        let bad = ToolCall::new("call_3", "x", "{nope");
        assert!(bad.arguments_json().is_err());
    }

    #[test]
    fn tool_call_from_json_handles_shapes() {
        let c = ToolCall::from_json(&json!({
            "id": "c1", "type": "function",
            "function": {"name": "read_file", "arguments": "{\"path\":\"a\"}"}
        }))
        .unwrap();
        assert_eq!(c.id, "c1");
        assert_eq!(c.name, "read_file");
        assert_eq!(c.arguments, "{\"path\":\"a\"}");
        // Legacy function_call shape.
        let c = ToolCall::from_json(&json!({
            "name": "list_files", "arguments": "{\"path\":\".\"}"
        }))
        .unwrap();
        assert_eq!(c.name, "list_files");
        assert_eq!(c.id, "");
        // Object arguments become JSON text.
        let c = ToolCall::from_json(&json!({
            "function": {"name": "t", "arguments": {"x": 1}}
        }))
        .unwrap();
        assert_eq!(c.arguments, "{\"x\":1}");
        assert!(ToolCall::from_json(&json!({"function": {"name": "  "}})).is_none());
        assert!(ToolCall::from_json(&json!({})).is_none());
    }

    #[test]
    fn assistant_and_tool_messages_have_openai_shape() {
        let call = ToolCall::new("call_7", "read_file", "{}");
        let msg = assistant_tool_calls_message(std::slice::from_ref(&call));
        assert_eq!(msg["role"], "assistant");
        assert!(msg["content"].is_null());
        assert_eq!(msg["tool_calls"][0]["function"]["name"], "read_file");
        let res = tool_result_message(&call, "hello");
        assert_eq!(res["role"], "tool");
        assert_eq!(res["tool_call_id"], "call_7");
        assert_eq!(res["content"], "hello");
        let res = tool_result_message_for("call_8", "bye");
        assert_eq!(res["tool_call_id"], "call_8");
    }

    #[test]
    fn accumulator_merges_split_arguments_and_multiple_calls() {
        let mut acc = ToolCallAccumulator::new();
        let names = acc.apply_deltas(&[
            ToolCallDelta {
                index: 0,
                id: Some("call_a".into()),
                name: Some("read_file".into()),
                arguments: Some("{\"path\":\"src/".into()),
            },
            ToolCallDelta {
                index: 1,
                id: Some("call_b".into()),
                name: Some("list_files".into()),
                arguments: Some("{\"path\":\".\"}".into()),
            },
        ]);
        assert_eq!(
            names,
            vec!["read_file".to_string(), "list_files".to_string()]
        );
        let names = acc.apply_deltas(&[ToolCallDelta {
            index: 0,
            id: None,
            name: None,
            arguments: Some("lib.rs\"}".into()),
        }]);
        assert!(names.is_empty());
        assert_eq!(acc.len(), 2);
        let calls = acc.finish();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].id, "call_a");
        assert_eq!(calls[0].name, "read_file");
        assert_eq!(calls[0].arguments, "{\"path\":\"src/lib.rs\"}");
        assert_eq!(calls[1].name, "list_files");
    }

    #[test]
    fn accumulator_handles_repeated_and_pieced_names() {
        let mut acc = ToolCallAccumulator::new();
        let msgs = acc.apply_tool_calls(&[json!({
            "index": 0, "id": "c1", "function": {"name": "read_file", "arguments": ""}
        })]);
        assert_eq!(msgs, vec!["read_file".to_string()]);
        // Repeated full name and pieces are folded without a second announce.
        let msgs = acc.apply_tool_calls(&[json!({
            "index": 0, "function": {"name": "read_file", "arguments": "{}"}
        })]);
        assert!(msgs.is_empty());
        let mut acc = ToolCallAccumulator::new();
        acc.apply_tool_calls(&[
            json!({"index": 0, "function": {"name": "read_", "arguments": ""}}),
        ]);
        let msgs = acc.apply_tool_calls(&[
            json!({"index": 0, "function": {"name": "file", "arguments": ""}}),
        ]);
        assert!(msgs.is_empty());
        let calls = acc.finish();
        assert_eq!(calls[0].name, "read_file");
    }

    #[test]
    fn accumulator_handles_legacy_function_call_and_missing_fields() {
        let mut acc = ToolCallAccumulator::new();
        let names = acc.apply_delta(&json!({
            "function_call": {"name": "list_files", "arguments": "{\"path\":\".\"}"}
        }));
        assert_eq!(names, vec!["list_files".to_string()]);
        let calls = acc.finish();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id, "call_001");
        assert_eq!(calls[0].arguments, "{\"path\":\".\"}");
        // A nameless call is dropped; a call with no arguments gets "{}".
        let mut acc = ToolCallAccumulator::new();
        acc.apply_deltas(&[
            ToolCallDelta {
                index: 0,
                id: None,
                name: None,
                arguments: Some("x".into()),
            },
            ToolCallDelta {
                index: 2,
                id: None,
                name: Some("ping".into()),
                arguments: None,
            },
        ]);
        let calls = acc.finish();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "ping");
        assert_eq!(calls[0].id, "call_002");
        assert_eq!(calls[0].arguments, "{}");
        assert_eq!(acc.into_tool_calls()[0].name, "ping");
    }

    #[test]
    fn tool_call_delta_from_json_skips_empty_values() {
        assert!(ToolCallDelta::from_json(&json!({"index": 1}), 1).is_none());
        let d = ToolCallDelta::from_json(
            &json!({"function": {"name": "t", "arguments": {"a": 1}}}),
            3,
        )
        .unwrap();
        assert_eq!(d.index, 3);
        assert_eq!(d.name.as_deref(), Some("t"));
        assert_eq!(d.arguments.as_deref(), Some("{\"a\":1}"));
        let d = ToolCallDelta::from_json(
            &json!({"index": 2, "id": "c", "function": {"arguments": ""}}),
            0,
        )
        .unwrap();
        assert_eq!(d.index, 2);
        assert_eq!(d.id.as_deref(), Some("c"));
        assert!(d.arguments.is_none());
    }
}
