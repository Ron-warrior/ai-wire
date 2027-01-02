# ai-wire

One shared piece of the AI apps: the wire layer for OpenAI-compatible chat.

Used by: glint at 141c38852b93b889bc59ee9be17525d0718ef08a, rusk at ea478eebe43ff91a473d2a9781041c0081b43ecc. Both apps talk the same `/v1/chat/completions` shape.
This crate holds that one implementation so a fix lands in both apps at once.

## Kits

This is the ai-wire kit. The other kits in the set are
[os-kit](https://github.com/Ron-warrior/os-kit),
[web-kit](https://github.com/Ron-warrior/web-kit) and
[android-kit](https://github.com/Ron-warrior/android-kit). See
[docs/KITS-INDEX.md](docs/KITS-INDEX.md) for the full index, and
[docs/ADOPT.md](docs/ADOPT.md) for adoption and the CI check.

## One-command upgrade

From a checkout of this kit, upgrade an app to the newest tag in one command:

```sh
tools/kit-upgrade.sh /path/to/app            # newest tag
tools/kit-upgrade.sh --check /path/to/app    # reports behind, changes nothing
tools/kit-upgrade.sh /path/to/app v0.3.0     # named existing tag
```

It updates the ai-wire dependency tag in `Cargo.toml` (root or
`crates/*/Cargo.toml`), the matching tag and commit in `Cargo.lock`, any pin
default in `scripts/kit-pin.sh`, ai-wire workflow caller refs when present, and
the README Kits line. It prints a unified diff and does not commit or push. An
unknown target tag fails and lists the tags that exist.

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

### Request options, reply state and streamed replies

- `RequestOptions` - request stop sequences and token limits (`from_json`,
  `from_config`, `is_empty`, `limit`, `max_new`, `with_overrides`), using
  `parse_stops` and `parse_max_tokens`.
- `chat_request_body` - builds the OpenAI `/chat/completions` JSON body
  (`model`, `stream`, `messages`, optional `tools`, `tool_choice: "auto"`,
  `max_tokens`, `stop`).
- `ReplyState` - per-reply stop filter, usage and finish-reason state built on
  `StopFilter`, `Usage` and `finish_reason` (`new`, `push_text`, `finish_text`,
  `hit_stop`, `note_finish_reason`, `note_usage`, `usage`, `finish_reason`).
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

For one failed request, `retry_with_backoff` runs a closure with a
`RetryBackoff` budget: a total attempt count, exponential backoff with a delay
cap, and equal jitter. It retries only HTTP 429 and 5xx and never retries any
other 4xx. The caller passes the sleep and jitter closures, so apps use a real
clock and tests use a fake clock to fix the delay sequence. When the attempts
run out it returns the last `WireError`.

- `RetryBackoff`, `retry_with_backoff` - strict retry loop with `max_attempts`,
  `base_delay_ms`, `max_delay_ms`, `delay_ms(retry, jitter_sample)` and
  `should_retry_status` (HTTP 429 and 5xx only). No real sleeping happens in
  the crate; the caller supplies the sleep and jitter functions. Existing
  `RetryPolicy` and `is_retryable_status` keep their wider 408/425 rule.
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

## Use this in 3 steps

```sh
# 1. Pin ai-wire in your Cargo.toml (updates Cargo.lock too)
cargo add ai-wire --git https://github.com/Ron-warrior/ai-wire --rev ea478eebe43ff91a473d2a9781041c0081b43ecc
```

```rust
// 2. Import the shared helpers in your app
use ai_wire::{
    chat_request_body, finish_reason, is_done, parse_max_tokens, parse_messages, parse_stops,
    parse_stream_chunk, ReplyState, RequestOptions, SseDecoder, StopFilter, StreamChunk, Usage,
    Capability, FallbackChain, ProviderCapabilities, ProviderSpec, RetryBackoff,
    RetryPolicy, ToolCallAccumulator, WireError, retry_with_backoff,
};
```

```sh
# 3. Run the checks on the app that uses ai-wire
cargo test --locked
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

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
    chat_request_body, finish_reason, parse_max_tokens, parse_messages, parse_stops,
    parse_stream_chunk, FallbackChain, ReplyState, RequestOptions, RetryBackoff, RetryPolicy,
    StopFilter, StreamChunk, ToolCallAccumulator, Usage, WireError, retry_with_backoff,
};
```

## Status

- glint: adopted in `crates/glint/src/server.rs` (messages, stops, max tokens,
  stop filter, finish reason, usage, and provider capabilities advertised on
  `/v1/models` and `/v1/status`).
- rusk: adopted across the app's request, stream, fallback and engine code
  (request options and request bodies, reply state with stop filtering, usage
  and finish reason, SSE decoding, tool-call accumulation, model list parsing,
  fallback helpers, and the provider capability model for chat-only provider
  labels and skipping). Rusk keeps its provider, network and UI code.
- Both apps pin a git `rev` of this repository.

## Test

```
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo run --example retry -- --help
```
