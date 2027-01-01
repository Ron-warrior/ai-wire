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
- Local test run on 2027-01-01: exit 0, 46 passed, 0 failed (local HEAD
  `0176e55`; remote main head `edb6a10`). Latest checked main CI on `edb6a10`
  is green; this `STATE.md` update is a follow-up commit on remote main and
  triggers a fresh CI run.

## Commits on main

- `2960791` ci: check formatting and clippy with tests
- `65c6939` Expand shared wire layer: tools, streams, retry, fallback and model lists
- Main head at proof time: `edb6a10` (local clone HEAD `0176e55`; `STATE.md`
  was untracked in the local clone and is updated on remote main by this
  follow-up commit).

## Adopted by

- **glint** (Apache-2.0): `crates/glint/Cargo.toml` pins ai-wire at rev
  `2960791b7f8da130da799635759b468865945fee`. `crates/glint/src/server.rs` uses
  `parse_messages`, `parse_stops`, `parse_max_tokens`, `StopFilter`,
  `finish_reason` and `Usage`. Full glint tests pass on 2027-01-01: 22
  glint-core + 18 glint tests (local commit `6a25b61`, pushed as `f9d30e1`),
  including the fixed `diag::tests::tune_roundtrip_keeps_npu_share`.
- **rusk** (GPL-3.0-only): `Cargo.toml` pins ai-wire at rev
  `2960791b7f8da130da799635759b468865945fee`. The vendored `crates/ai-wire`
  copy and workspace member are deleted; `src/engine.rs`, `src/wire.rs` and
  `src/cloud.rs` use the shared tool-call accumulator, stream chunks, model
  list, retry and fallback helpers. `cargo test --lib`: 144 passed, 0 failed,
  2 ignored (re-run on 2027-01-01, local head `04fd707`; remote head `ff3852f`).

## Notes

- glint-core `diag::tests::tune_roundtrip_keeps_npu_share` was a test bug:
  `Tune::load` intentionally clamps threads to the host's usable cores; the
  test hard-coded 3 threads on a 2-core host. The test now picks threads within
  usable cores and `tune_load_clamps_threads_to_usable_cores` covers clamping.
  Full glint test suite is green; no ai-wire changes were needed.
- glint's Android APK CI run `53109597784` on `f9d30e1` succeeded (engine tests,
  build selftest, APK build/signing, signature check, artifact upload).
