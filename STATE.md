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

- `cargo test --locked`: 46 passed, 0 failed (re-run locally on 2027-01-01).
- `cargo clippy --all-targets -- -D warnings`: clean (CI gate).
- `cargo fmt --check`: clean (CI gate).
- CI (`.github/workflows/ci.yml`) runs all three on push and pull request.
- Round 2 (2027-01-01): no ai-wire source change. Current remote main head is
  `5a498272f00f2cd74779d9669b0dc47ebde34057` (STATE update commit); local clone
  HEAD is `580fa61`. Both carry the same crate code as the adopters' pinned rev
  `2960791b7f8da130da799635759b468865945fee`. This STATE refresh is pushed
  through the GitHub integration and triggers a fresh CI run on the final head;
  its run ID and conclusion are recorded in the final report.

## Commits on main

- `65c6939` Expand shared wire layer: tools, streams, retry, fallback and model lists
- `2960791` ci: check formatting and clippy with tests
- `edb6a10` docs: add STATE with tests and adopters
- `5a49827` Update STATE.md with glint, rusk and CI evidence
- Additional applied patch commits (`1c359b2`, `2ebe6f6`, `6053dd1`) landed the
  same expanded crate before the cleaned history; adopters pin `2960791`.

## Adopted by

- **glint** (Apache-2.0): `crates/glint/Cargo.toml` pins ai-wire at rev
  `2960791b7f8da130da799635759b468865945fee`. `crates/glint/src/server.rs` uses
  `parse_messages`, `parse_stops`, `parse_max_tokens`, `StopFilter`,
  `finish_reason` and `Usage`. Full glint tests pass on 2027-01-01: 22
  glint-core + 18 glint tests (local HEAD `115121e`, remote `56fc0d4`),
  including the fixed `diag::tests::tune_roundtrip_keeps_npu_share`. Round 2
  glint `build.yml` CI run `53123053828` completed `success`.
- **rusk** (GPL-3.0-only): `Cargo.toml` pins ai-wire at rev
  `2960791b7f8da130da799635759b468865945fee`. The vendored `crates/ai-wire`
  copy and workspace member are deleted; `src/engine.rs`, `src/wire.rs` and
  `src/cloud.rs` use the shared tool-call accumulator, stream chunks, model
  list, retry and fallback helpers. In round 2 `src/cloud.rs` also uses
  `ai_wire::is_retryable_status`. `cargo test --lib`: 144 passed, 0 failed,
  2 ignored (re-run on 2027-01-01, local HEAD `3a37f48`; remote `e59a666`).
  Round 2 rusk `Android APK` CI run `53123053894` and `Check` run
  `53123053806` both completed `success`.

## Notes

- glint-core `diag::tests::tune_roundtrip_keeps_npu_share` was a test bug:
  `Tune::load` intentionally clamps threads to the host's usable cores; the
  test hard-coded 3 threads on a 2-core host. The test now picks threads within
  usable cores and `tune_load_clamps_threads_to_usable_cores` covers clamping.
  Full glint test suite is green; no ai-wire changes were needed.
- glint's Android APK CI run `53109597784` on `f9d30e1` succeeded (engine tests,
  build selftest, APK build/signing, signature check, artifact upload).
- rusk release signing is now proven with the release keystore: run
  `53123053894` shows V2 signer `CN=Rusk`, RSA 4096, certificate SHA-256
  `78a2af37778ff7de5194bc419e2db52f33e217add23016829ac253d8dc728003` for
  `dist/rusk-0.2.0.apk` (12,389,518 bytes, SHA-256
  `5eac98479eb1ec78b8f2c510bc47ffc232d5aae03044a5f24eed11ce583ea951`).
