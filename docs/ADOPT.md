# Adopt ai-wire

ai-wire is a Rust crate for the OpenAI-compatible chat wire layer. An adopter
pins one commit in `Cargo.toml` and calls the shared `kit-check` workflow.

## Pin the kit

Add the crate with a fixed commit:

```toml
[dependencies]
ai-wire = { git = "https://github.com/Ron-warrior/ai-wire", rev = "<40-character commit>" }
```

Update `Cargo.lock` after changing the commit. Use the same 40-character commit
as `kit_commit` in the workflow below.

## Add the one-line check

Create `.github/workflows/kit-check.yml` in the adopter repository:

```yaml
name: Kit check

on:
  push:
  pull_request:
  workflow_dispatch:

permissions:
  contents: read

jobs:
  kit-check:
    uses: Ron-warrior/ai-wire/.github/workflows/kit-check.yml@v0.1.0
    with:
      kit_commit: <40-character ai-wire commit>
      adopter_repo: Ron-warrior/<your-repo>
```

The `uses:` line calls the reusable workflow from the versioned `v0.1.0`
release. `kit_commit` is the commit to check. `adopter_repo` is the adopter
repository path, for example `Ron-warrior/glint`.

## What the check runs

The reusable workflow:

1. Checks that `kit_commit` is a 40-character lowercase hex commit and that
   `adopter_repo` is not empty.
2. Checks out `Ron-warrior/ai-wire` at exactly `kit_commit`.
3. Compares `git rev-parse HEAD` with `kit_commit` and fails loudly with a
   GitHub error annotation if they do not match.
4. Sets up stable Rust with `dtolnay/rust-toolchain@stable`.
5. Runs `cargo test --locked`.

## Upgrade the pin

1. Choose the new ai-wire commit and set `rev` in `Cargo.toml` to it; update `Cargo.lock` to the same commit.
2. Set `kit_commit` in `.github/workflows/kit-check.yml` to the same commit.
3. Push and confirm the `Kit check` workflow is green.

| Adopter | Current pin |
| --- | --- |
| glint | `190eea5e7a5cc98ebd738ec4fe0a20cdc46a9e28` |
| rusk | `ea478eebe43ff91a473d2a9781041c0081b43ecc` |

## Release sync guard

`.github/workflows/release-sync.yml` runs every six hours and on manual
`workflow_dispatch`. It calls the shared android-kit release guard in kit mode.
It fails when release tag `v0.1.0` no longer targets the kit-check pin
`190eea5e7a5cc98ebd738ec4fe0a20cdc46a9e28`, when the pin is not in `main`
history, or when `main` CI has a red check.

Read the failure from the `::error::release-sync:` lines in the job log or the
job summary. To fix a moved tag, restore `v0.1.0` to the pinned commit. To move
the pin, update the pin commit and the tag together, then update the adopter
`kit_commit` values and docs.
