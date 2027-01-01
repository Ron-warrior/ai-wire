# ai-wire

One shared piece of the AI apps: the wire layer for OpenAI-compatible chat.

Used by glint and rusk. Both apps talk the same `/v1/chat/completions` shape.
This crate holds that one implementation so a fix lands in both apps at once.

## What is in it

### Requests and messages

- `ChatMessage`, `parse_messages` - reads `messages` (string content, text parts,
  string/parts/object reasoning fields).
- `parse_stops`, `MAX_STOPS` - reads `stop` as one string or a list, drops empty
  ones, caps the list.
- `parse_max_tokens`, `DEFAULT_MAX_TOKENS` - `max_completion_tokens`, then
  `max_tokens`, then the default.
- `text_of` - plain text from a content or reasoning value (string, parts,
  object).

### Streamed replies

- `StopFilter`, `earliest_stop` - cuts streamed answer text at the first stop
  sequence, holding back a possible stop prefix across chunks.
- `finish_reason` - `stop` or `length`.
- `Usage`, `Usage::from_json`, `Usage::from_chunk`, `Usage::to_json` - prompt,
  completion and total tokens in the OpenAI shape (`input_tokens` /
  `output_tokens` aliases accepted).
- `SseDecoder`, `is_done` - turns a byte stream into `data:` payloads and spots
  `[DONE]`.
- `StreamChunk`, `StreamChoice`, `parse_stream_chunk` - parses one SSE payload
  or full completion: `content`, `reasoning` (`reasoning_content`, `reasoning`,
  `thinking`), `tool_calls` deltas, `finish_reason`, `usage` and API `error`.

### Tools and function calls

- `ToolDef`, `FunctionDef` - `{"type":"function","function":{...}}` request
  definitions.
- `ToolCall` - one assembled call (`id`, `name`, `arguments`); `to_json`,
  `from_json`, `arguments_json`.
- `assistant_tool_calls_message`, `tool_result_message`,
  `tool_result_message_for` - the OpenAI message shapes for tool turns.
- `ToolCallDelta`, `PartialToolCall`, `ToolCallAccumulator` - merges streamed
  `tool_calls` deltas (and the legacy `function_call` shape), announces each
  new tool name once, and `finish()` returns calls in index order with
  generated ids (`call_001`, ...) and `"{}"` for missing arguments.

### Provider capabilities

- `Capability` - what a caller can require: `ToolCalls`, `Streaming`, `Vision`.
- `ProviderAccess` - `Free` (no key) or `Keyed` (API key or token needed).
- `ProviderCapabilities` - `tool_calls`, `streaming`, `vision`, `max_context`
  (tokens, `None` when unknown) and `access`. Helpers: `supports`,
  `supports_all`, `supports_tools`, `is_chat_only`, `is_free`,
  `requires_key`, `fits_context`, `label` (marks a provider without tool calls
  as `"Name (chat only)"`) and `to_json` for API status / model listings.
- `ProviderSpec::with_capabilities` and `supports` attach the model to a
  fallback-chain entry.
- `FallbackChain::first_supporting`, `next_supporting`, `next_supporting_all`
  and the free functions `next_supporting_provider` /
  `next_supporting_provider_all` pick the next provider that supports a needed
  capability (or every needed capability) from a fallback chain.

### Retry and provider fallback

- `WireError` - HTTP / transport / network / config failure with status, error
  code, retry-after seconds and `should_fall_back` / `retryable`.
- `parse_retry_after`, `retry_after_from_body`, `error_message`, `error_code` -
  read provider error bodies and headers.
- `is_retryable_status` - 408, 425, 429 and 5xx.
- `RetryPolicy` - retry count and exponential backoff with a cap, plus
  `Retry-After` support (`delay_ms`, `delay_with_retry_after_ms`,
  `should_retry`, `should_retry_error`).
- `clean_base_url`, `same_base_url`, `models_url`, `model_allowed`.
- `ProviderSpec`, `FallbackChain`, `dedupe_providers`, `next_matching_index` -
  ordered provider candidates, starting at the selected provider, optional
  fallback, dedupe, skip providers that cannot take the turn (or use the
  capability helpers to skip a provider that lacks a required capability).
- `fallback_reason`, `fallback_notice`, `should_try_next` - "Pollinations limit
  reached, switching to Yqcloud" style notices and the decision to move on.

### Model lists

- `ModelInfo`, `parse_models`, `parse_model_ids` - reads `{"data":[...]}`
  (OpenAI), `{"models":[...]}` (Google `name`/`ownedBy`), or a plain array.
- `normalize_model_id`, `model_listed` - ignores a leading `models/` prefix.
- `pick_available_model` - chosen model when listed, else the default.

## What does not belong here

- Network code, sockets, HTTP clients.
- App code: prompts, tools, UI, provider tables, model loading.
- Anything one app needs and the other cannot use.

Keep it small. A change here must run the tests of both apps.

## Use it

In a `Cargo.toml`:

```toml
[dependencies]
ai-wire = { git = "https://github.com/Ron-warrior/ai-wire", rev = "<commit>" }
```

Or pin a path while working locally:

```toml
ai-wire = { path = "../ai-wire" }
```

```rust
use ai_wire::{
    finish_reason, parse_max_tokens, parse_messages, parse_stops, parse_stream_chunk,
    FallbackChain, RetryPolicy, StopFilter, StreamChunk, ToolCallAccumulator, Usage,
    WireError,
};
```

## Status

- glint: adopted in `crates/glint/src/server.rs` (messages, stops, max tokens,
  stop filter, finish reason, usage, and provider capabilities advertised on
  `/v1/models` and `/v1/status`).
- rusk: adopted in `src/wire.rs` and `src/engine.rs` (request and stream
  helpers, tool-call accumulation, model list parsing, fallback helpers, and
  the provider capability model for chat-only provider labels and skipping).
- Both apps pin a git `rev` of this repository.

## Test

```
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
