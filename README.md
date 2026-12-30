# ai-wire

One shared piece of the AI apps: the wire layer for OpenAI-compatible chat.

Used by glint and rusk. Both apps talk the same `/v1/chat/completions` shape.
This crate holds that one implementation so a fix lands in both apps at once.

## What is in it

- `ChatMessage`, `parse_messages` - reads `messages` (string content or text parts, reasoning fields).
- `parse_stops`, `MAX_STOPS` - reads `stop` as one string or a list, drops empty ones, caps the list.
- `parse_max_tokens`, `DEFAULT_MAX_TOKENS` - `max_completion_tokens`, then `max_tokens`, then the default.
- `StopFilter`, `earliest_stop` - cuts streamed answer text at the first stop sequence.
- `finish_reason` - `stop` or `length`.
- `Usage`, `to_json` - prompt, completion and total tokens in the OpenAI shape.
- `SseDecoder`, `is_done` - turns a byte stream into `data:` payloads and spots `[DONE]`.

## What does not belong here

- Network code, sockets, HTTP clients.
- App code: prompts, tools, UI, provider lists, model loading.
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

Then `use ai_wire::{parse_messages, parse_stops, parse_max_tokens, StopFilter, finish_reason, Usage, SseDecoder};`.

## Status

- glint: adopted in `crates/glint/src/server.rs`.
- rusk: not yet. Planned to replace the duplicate request, stream and usage helpers in `src/engine.rs`.

## Test

```
cargo test
```
