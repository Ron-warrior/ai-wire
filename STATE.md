# ai-wire - state

Updated: 2027-01-02 (round 16)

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
- **round 3 provider capability model** (`capabilities.rs`):
  `ProviderCapabilities { tool_calls, streaming, vision, max_context, access }`,
  `ProviderAccess::{Free, Keyed}` and `Capability::{ToolCalls, Streaming, Vision}`.
  Helpers: `new`, `free`, `keyed`, `supports`, `supports_all`, `supports_tools`,
  `is_chat_only`, `is_free`, `requires_key`, `fits_context`, `label` (appends
  `(chat only)` when tools are absent) and `to_json` (tool_calls, streaming,
  vision, max_context, access, free, keyed).
- **round 3 capability routing**: `ProviderSpec` carries a capability set via
  `with_capabilities`; `FallbackChain::first_supporting`, `next_supporting`,
  `next_supporting_all` and the free functions `next_supporting_provider` /
  `next_supporting_provider_all` pick the next provider in the fallback chain
  that supports a required capability or every listed capability.
- `tools/kit-upgrade.sh`: one-command pin upgrade for an app repo; rewrites
  `Cargo.toml`, `Cargo.lock`, callers and README, prints a diff, lists tags,
  refuses unknown targets, and supports `--check` and `--help`.
- `tools/kit-doctor.sh`: scans a folder of app checkouts and prints a table of
  app, pinned version, newest version, behind or current, and pin/caller
  agreement; `--check` exits non-zero when any app is behind or out of sync.

## Current release

Release: `v0.4.0`, annotated tag object
`30aac389521f5fa38228b1ad3788757d073d08b9` on tag target/head commit
`1c5e1bb42a2d91a4b35ca72d3393dc404443d175`; tag-head CI run `53264884197`
green; GitHub release id `507349280`.
Adopters: glint and rusk pin `v0.4.0` (`docs/ADOPT.md`). `RELEASES.md` lists
the version history.

## Tests and CI

- `cargo test --locked`: **50 passed, 0 failed** (re-run locally on 2027-01-01,
  final round-3 QA run).
- `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo fmt --check`: clean.
- CI (`.github/workflows/ci.yml`) runs all three on push and pull request.
- Round 3 code commit: `141c38852b93b889bc59ee9be17525d0718ef08a`
  (local equivalent `d17001a`). The patch-workflow push did not trigger push
  CI. No run ID for that historical Round 3 head is recorded in this file;
  later heads and their observed runs are recorded below.

## Commits on main

- `141c388` Add provider capability model and capability-aware fallback helpers
  (round 3; local `d17001a`)
- `65c6939` Expand shared wire layer: tools, streams, retry, fallback and model lists
- `2960791` ci: check formatting and clippy with tests
- `edb6a10` docs: add STATE with tests and adopters
- `5a49827` Update STATE.md with glint, rusk and CI evidence
- Additional applied patch commits (`1c359b2`, `2ebe6f6`, `6053dd1`) landed the
  same expanded crate before the cleaned history.

## Adopted by

Current pins (Round 16): glint and rusk pin ai-wire at tag `v0.4.0`; see
`docs/ADOPT.md` and Round 16 below. Earlier history: Glint pinned ai-wire at rev `141c38852b93b889bc59ee9be17525d0718ef08a`.
Rusk moved to rev `ea478eebe43ff91a473d2a9781041c0081b43ecc` in Round 4
(see below).

- **glint** (Apache-2.0): local `e35d093039b75b02560066150348f1f208e4e25d`;
  remote applied patch commit
  `d6672e90b70fb34ccf484665d741967eb1a2503d` (workflow commit `f3a3dce`).
  `crates/glint/Cargo.toml` and `Cargo.lock` pin `141c388...`.
  `crates/glint/src/server.rs` imports `ProviderAccess` and
  `ProviderCapabilities`, builds `provider_capabilities(st)` and advertises
  `capabilities` on `/status` and `/models`; tests assert `tool_calls: false`,
  `max_context`, `access: keyed` and `free: false`. Local
  `cargo test --locked --workspace` and `scripts/selftest.sh` pass. Fresh
  `build.yml` CI was dispatched on the final `main`; its historical run ID
  was not recorded in this file.
- **rusk** (GPL-3.0-only): local
  `19e4e86c3a511717b3379764b5348ed6859c3e21`; remote applied patch commit
  `301a06aa26b88178c1ba7664530b7071572298ba` (workflow commit `d755dff`).
  `Cargo.toml` and `Cargo.lock` moved to `ea478eebe43ff91a473d2a9781041c0081b43ecc`
  in Round 4 (originally `141c388...` in Round 3).
  `src/engine.rs` exposes `ProviderKind::capabilities(model)` and
  `EngineConfig::capabilities()`; provider picker names mark non-tool providers
  `(chat only)`, the agent loop skips chat-only providers when a tool-capable
  candidate exists and falls back through the chain with the shared model.
  When every candidate is chat-only it returns a plain reply and a notice
  saying the provider is chat only and cannot run tools. Local
  `cargo test --release --locked --workspace` passes (145 passed, 2 ignored)
  and `scripts/selftest.sh` passes. Fresh `Android APK` CI was dispatched on
  the final `main`; its historical run ID was not recorded in this file.

## Notes

- Safe default capability for a plain OpenAI-compatible endpoint: streaming on,
  tool calls and vision off, no context limit, keyed access. Unknown
  `max_context` (`None`) never rejects a `fits_context` check.
- Round 2 history: glint-core `diag::tests::tune_roundtrip_keeps_npu_share` was
  fixed to clamp to usable cores; rusk release signing was proven with
  certificate SHA-256 `78a2af37778ff7de5194bc419e2db52f33e217add23016829ac253d8dc728003`.

## Round 4 (2027-01-01)

- Code commit: `ea478eebe43ff91a473d2a9781041c0081b43ecc` (local equivalent
  `1a7b496`); README docs commit: `a0b02fc5ea11d62a072bf8fca213b4eecf0a996c`
  (local equivalent `dd12725`). Adds `src/request.rs` with shared
  `RequestOptions`, `chat_request_body` and `ReplyState`, exported from
  `src/lib.rs` with unit tests.
- Rusk completes its ai-wire adoption: duplicate request, stop, usage and SSE
  helpers are removed from rusk (`src/wire.rs` deleted); rusk imports the
  shared request/reply/wire helpers and keeps its own provider, network and UI
  code. Rusk tests: `cargo test --release --workspace` passed 139, failed 0,
  ignored 2; provider-chain and capability tests pass.
- Local checks: `cargo test --locked` passed 55, failed 0;
  `cargo clippy --all-targets -- -D warnings` clean; `cargo fmt --check` clean.
- README has the short "Use this in 3 steps" section with exact commands and
  imports; `CHANGELOG.md` covers Rounds 1-4.
- Final Round 4 kit revision before this STATE commit:
  `a0b02fc5ea11d62a072bf8fca213b4eecf0a996c` (includes code commit
  `ea478eebe43ff91a473d2a9781041c0081b43ecc` and the README pin update).
  This STATE update was pushed through the GitHub integration on top of that
  revision. The STATE commit changes the head and CI runs on that pushed head;
  no separate run ID for that historical Round 4 STATE head is recorded here.

## Adoption (Round 4)

- Rusk pins ai-wire at code commit
  `ea478eebe43ff91a473d2a9781041c0081b43ecc` in `Cargo.toml` and
  `Cargo.lock`, and in `README.md`.
- Glint remains an adopter on the shared wire layer; no glint code change was
  needed for Round 4.

## Round 5 (2027-01-01)

- `README.md` Used by line (real repositories):
  ``Used by: glint, rusk. Both apps talk the same `/v1/chat/completions` shape.``
- No ai-wire runtime, API or pin change in Round 5. Glint remains on ai-wire
  and its ai-wire integration was not reworked; rusk remains an ai-wire
  adopter. Round 4 history above is kept intact.
- Round 5 actions and evidence:
  - README `Used by` update landed at commit: `4cb8db9c32a543f2d9ebf041442b1b60888d8ddc`.
  - Kit revision before this STATE commit: `4cb8db9c32a543f2d9ebf041442b1b60888d8ddc`.
  - Final kit revision recorded here (head before this STATE commit): `4cb8db9c32a543f2d9ebf041442b1b60888d8ddc`.
  - Real CI run ID observed on the final head: `53188898856`
    (conclusion: `completed/success`).
  - Round 5 STATE commit: `1980e01d28255feeba3762c11fd4131c92f737df`; push CI
    run `53195670288` (conclusion: `completed/success`).
  - Local checks observed: `cargo test --locked` 55 passed, 0 failed; `cargo clippy --all-targets -- -D warnings` clean; `cargo fmt --check` clean; all exit 0.

## Round 6 (2027-01-01)

- `README.md` Used by line now names the pinned adopter commits:
  ``Used by: glint at 141c38852b93b889bc59ee9be17525d0718ef08a, rusk at ea478eebe43ff91a473d2a9781041c0081b43ecc. Both apps talk the same `/v1/chat/completions` shape.``
- README `Used by` update commit: `5aa8031954851129c052abfb8f59ca5365358433`;
  CI run `53207155320` (`completed/success`).
- README import-example restoration commit:
  `84a481aa27dd31409e3f5ef21f27b04ef6ef3a74`; CI run `53207323112`
  (`completed/success`).
- Final head `9053846965e9daabf057ee5ec3234b2530377701` adds the CI `head`
  job in `.github/workflows/ci.yml` reporting
  `kit head commit: $(git rev-parse HEAD)`. CI run `53207738581`
  (`completed/success`); jobs `test` and `head` both success.

## Round 13 (2027-01-02)

- `.github/workflows/kit-check.yml` now resolves the caller pin and the newest
  kit tag (`sort -V`), fails on an unknown pinned tag, and fails when the
  pinned ref's major.minor line differs from the newest kit tag line; the
  error names the pinned ref and the newest kit tag, with no silent pass.
- `docs/UPGRADE.md` added with the exact three upgrade steps and the build
  check command for adopters.
- Round 13 code commit: `e2b74220ea12e1304a93c1364a71d17fbfa728f8`.
- Green runs on that commit: CI `53249679086` success; `kit-check.yml` on
  `main` `53249819092` success.
- Failure proof runs on deleted test branch `test/kit-version-guard` at that
  commit: old pin `v0.1.0` run `53249834847` failure; unknown pin `v9.9.9` run
  `53249834629` failure.
- Round 13 closed with adopters still on `v0.2.0`; Round 14 cut `v0.3.0` and
  moved both adopters onto it.

## Round 14 (2027-01-02)

- Cut annotated tag `v0.3.0` (tag object
  `6f6b890074d9a5a031fe03b12752896c24a99978`) on commit
  `22838581ba4e19463f3bd1fa4571ad9451287f7c`, which holds the kit-check
  version guard, `docs/UPGRADE.md` and `TEMPLATE.md`. GitHub release `v0.3.0`
  (id `507263052`) has no assets. Tag-head CI run `53251253737` is green.
- Release notes list changes since `v0.2.0`, the exact three-line caller
  snippet, the head commit, the green CI run, and the note that the guard now
  fails an app stuck on an old tag line.
- Adopters moved to `v0.3.0` in `Cargo.toml`, `Cargo.lock`, the wrapper pin
  file/script, the kit-check workflow and README: glint
  `5f5f141255f0cdb65a9e4e8b6940ae3b39d99e46`, rusk
  `6ed696fc8245459d68221bb986dd521985d21df1`.
  - glint: main build `53254609279` green (release `v0.3.6.72` built from
    `5f5f141`); release-sync guard `53255153917` green.
  - rusk: Build and publish release APK `53254608985` green (release
    `v0.2.0.17` built from `6ed696f`); release-sync guard `53255323847` green.
  - Both apps passed Kit check (`53254609213` glint, `53254609142` rusk) with
    `pinned android-kit tag: v0.3.0` and checked-out android-kit commit
    `20c00c867ec26fcbdc9c8e47d6706c08bb8f9668`.
- Guard bite proof: temporary branch `r14-guard-bite` in glint (commit
  `6cc9a76218a721301d46ff2894c63a7a4b3f7348`) set the pin back to `v0.2.0`;
  Kit check run `53254996644` failed with the version error (`android-kit
  pinned ref v0.2.0 is far behind newest kit tag v0.3.0 (pinned line v0.2,
  newest line v0.3); upgrade with docs/UPGRADE.md`). Branch deleted.
- Updated `docs/ADOPT.md`, `RELEASES.md` and this `STATE.md` for `v0.3.0`.

## Round 15 (2027-01-02)

- Added `tools/kit-upgrade.sh` (POSIX shell, no new dependencies): takes an
  app repo folder and target kit ref (newest tag by default), finds the pin
  in the pin file and pin script, rewrites the pin file, pin script default,
  kit-check caller ref, release-sync caller ref and README Kits line, prints
  a short diff, lists existing tags and refuses unknown targets, and supports
  `--check` (changes nothing, exits non-zero when behind) and `--help`.
  Covered in `tests/selftest.sh`.
- Added identical `docs/KITS-INDEX.md` (blob
  `2c064bc1f0616cdb10d166c9979c362f4ae86208`) and the README
  "One-command upgrade" section.
- Pass 1 commit `a8ff526e2b1f431ced5f582f86be18c77eafda1a`; CI run
  `53263192241` green.
- Proof on temporary branch `r15-upgrade-proof` in glint (app main
  `5f5f141255f0cdb65a9e4e8b6940ae3b39d99e46` unchanged; rollback commit
  `e85e56e41e73b974706796c00f47033e5b54b11d`, upgraded commit
  `31c7d83ec23c9856da54ae556d0db0f9ac67afcb` whose tree equals app main):
  `--check` exited 1 with `behind: .../glint pins ai-wire v0.2.0; target is
  v0.3.0`; upgrade exited 0 and diffed `crates/glint/Cargo.toml`,
  `Cargo.lock` and `README.md`; `scripts/kit-pin.sh` printed `ai-wire v0.3.0`
  and `android-kit v0.3.0`. Glint's Kit check calls android-kit's reusable
  workflow; run `53264067995` was green on the upgraded commit. Branch
  deleted. No new tag cut; newest tag remains `v0.3.0`.
- Updated `RELEASES.md` and this `STATE.md` for Round 15.

## Round 16 (2027-01-02)

- Cut annotated tag `v0.4.0` (tag object
  `30aac389521f5fa38228b1ad3788757d073d08b9`) on commit
  `1c5e1bb42a2d91a4b35ca72d3393dc404443d175`, which holds
  `tools/kit-upgrade.sh`, identical `docs/KITS-INDEX.md`, the README
  "One-command upgrade" section, `docs/UPGRADE.md` and the kit-check version
  guard. GitHub release `v0.4.0` (id `507349280`) has no assets. Tag-head CI
  run `53264884197` green. Release notes list what changed since `v0.3.0`, the
  three-line caller snippet, the tag head, the green CI run and the upgrade
  command.
- Added `tools/kit-doctor.sh`: scans a folder of app checkouts, lists apps
  that depend on ai-wire (`Cargo.toml`, `crates/*/Cargo.toml` or `Cargo.lock`
  source), and prints APP/PINNED/NEWEST/STATUS/AGREE; checks that
  `Cargo.toml`, `Cargo.lock` and callers agree. `--check` exits non-zero when
  any app is behind or pin sources disagree. Covered in `tests/selftest.sh`
  (`kit-doctor ok`; local selftest passes).
- Both adopters moved to `v0.4.0` using the kit tool itself
  (`tools/kit-upgrade.sh` from the v0.4.0 checkout, logs in
  `work/r16/logs/`; no tool bug found):
  - glint `46820e1d19e0212fabc61fc989245b4f4a40d2cd`: tool diffed
    `crates/glint/Cargo.toml` and `Cargo.lock`; Kit check `53267020240`
    green; build `53267020296` green; release-sync guard `53267901784` green.
  - rusk `d09b9a798b796b9f418bfe5c3c46fc659978be0c`: tool diffed
    `Cargo.toml` and `Cargo.lock`; Kit check `53267020000` green; Android APK
    build/publish `53267020051` green; release-sync guard `53267901946`
    green.
  - Kit-check logs show `Uses:
    Ron-warrior/android-kit/.github/workflows/kit-check.yml@refs/tags/v0.4.0
    (e64d44446037e4dfa4e4d2254b1ea7e73a0d18af)`, `pinned android-kit tag:
    v0.4.0`, and `checked out commit:
    c3a6c9bc2ed94d29e99ae6a99fa5017e255fd589`.
- Doctor proof on real multi-app copies (`work/r16/doctor-proof/apps`): table
  showed glint and rusk `v0.4.0 v0.4.0 current yes`, exit 0, `--check` exit 0.
  Rolled glint back to `v0.3.0` with the tool; table showed `glint v0.3.0
  v0.4.0 behind yes` and `rusk v0.4.0 v0.4.0 current yes`, `--check` exit 1.
  Reverted glint to `v0.4.0`; both current, `--check` exit 0.
- Updated `docs/ADOPT.md`, `RELEASES.md`, `docs/KITS-INDEX.md` and this
  `STATE.md` for `v0.4.0`.
