# ai-wire - state

Date: 2027-01-01

## What it does

Shared OpenAI-compatible chat wire layer for glint and rusk. One small Rust
crate (`serde_json` only, no network or app code):

- request messages, `stop` handling, `max_completion_tokens` / `max_tokens`
- `StopFilter`, finish reason, `Usage` and SSE decoding (`SseDecoder`, `is_done`)
- `StreamChunk` parsing for content, reasoning, tool-call deltas, usage and errors
- tool / function-call wire types and `ToolCallAccumulator` for streamed calls
- retry helpers (`WireError`, `RetryPolicy`, Retry-After and error body parsing)
- provider fallback helpers (`ProviderSpec`, `FallbackChain`, dedupe, allowlist, notices)
- model list parsing (`parse_models`, `parse_model_ids`, `model_listed`, `pick_available_model`)

## Tests and CI

- `cargo test --locked`: 46 passed, 0 failed.
- `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo fmt --check`: clean.
- CI (`.github/workflows/ci.yml`) runs all three on push and pull request.

## Commits on main

- `2960791` ci: check formatting and clippy with tests
- `65c6939` Expand shared wire layer: tools, streams, retry, fallback and model lists

## Adopted by

- **glint** (Apache-2.0): `crates/glint/Cargo.toml` pins ai-wire at rev
  `2960791b7f8da130da799635759b468865945fee`. `crates/glint/src/server.rs` uses
  `parse_messages`, `parse_stops`, `parse_max_tokens`, `StopFilter`,
  `finish_reason` and `Usage`. `cargo test -p glint`: 18 passed. Commit `0d465c6`.
- **rusk** (GPL-3.0-only): `Cargo.toml` pins ai-wire at rev
  `2960791b7f8da130da799635759b468865945fee`. The vendored `crates/ai-wire`
  copy and workspace member are deleted; `src/engine.rs`, `src/wire.rs` and
  `src/cloud.rs` use the shared tool-call accumulator, stream chunks, model
  list, retry and fallback helpers. `cargo test --lib`: 144 passed, 0 failed,
  2 ignored. Commit `a9c25b1`.

## Notes

- glint-core has a pre-existing unrelated test failure
  (`diag::tests::tune_roundtrip_keeps_npu_share`: `Tune::VERSION` saves 2 while
  the test expects 3); `cargo test -p glint` is clean.
