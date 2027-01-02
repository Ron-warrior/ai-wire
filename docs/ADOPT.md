# Adopt ai-wire

ai-wire is a Rust crate for the OpenAI-compatible chat wire layer. An adopter
pins the `v0.4.0` tag or one commit in `Cargo.toml` and calls the shared
`kit-check` workflow.

## Pin the kit

Tag `v0.4.0` targets commit `1c5e1bb42a2d91a4b35ca72d3393dc404443d175`.
Add the crate with a tag or a fixed commit:

```toml
[dependencies]
ai-wire = { git = "https://github.com/Ron-warrior/ai-wire", tag = "v0.4.0" }
```

Or use `rev = "<40-character commit>"`. Update `Cargo.lock` after changing
the pin. Use the same tag or commit as `kit_ref` or `kit_commit` in the
workflow below.

Pin files: `Cargo.toml` and `Cargo.lock` (plus `.github/workflows/kit-check.yml`).
Pin script: `scripts/kit-pin.sh`.

## New app template

Copy the four files from [TEMPLATE.md](TEMPLATE.md) and replace the named
placeholders.

## Add the one-line check

Call the reusable workflow at `v0.4.0` with a tag pin:

```yaml
uses: Ron-warrior/ai-wire/.github/workflows/kit-check.yml@v0.4.0
with:
  kit_ref: v0.4.0
```

`adopter_repo` is optional; the workflow uses the caller repository when it is
omitted. Commit pins still work with `kit_commit: <40-character ai-wire commit>`.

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
    uses: Ron-warrior/ai-wire/.github/workflows/kit-check.yml@v0.4.0
    with:
      kit_ref: v0.4.0
      adopter_repo: Ron-warrior/<your-repo>
```

Inputs:

- `kit_ref`: version tag to check out, for example `v0.4.0`.
- `kit_commit`: full 40-character lowercase hex commit (alternative to `kit_ref`).
- `adopter_repo`: adopter repository path (optional; defaults to the caller repo).

Set exactly one of `kit_ref` or `kit_commit`.

## What the check runs

The reusable workflow:

1. Checks that exactly one pin is set, that `kit_ref` is a version tag or
   `kit_commit` is a 40-character lowercase hex commit, and uses the caller
   repository if `adopter_repo` is empty.
2. Checks out `Ron-warrior/ai-wire` at the tag or pinned commit.
3. Compares `git rev-parse HEAD` with the tag target or `kit_commit` and fails
   loudly with `::error::` if they do not match.
4. Sets up stable Rust with `dtolnay/rust-toolchain@stable`.
5. Runs `cargo test --locked`.

## Upgrade the pin

1. Choose the new tag or commit and set `tag` or `rev` in `Cargo.toml`; update `Cargo.lock` to the same pin.
2. Set `kit_ref` (or `kit_commit`) in `.github/workflows/kit-check.yml` to the same pin.
3. Push and confirm the `Kit check` workflow is green.

Or run the kit tool from a kit checkout: `tools/kit-upgrade.sh <app-repo> v0.4.0`
(`--check` reports whether the app is behind without changing files).

| Kit | Version | Tag | Head commit |
| --- | --- | --- | --- |
| ai-wire | 0.4.0 | `v0.4.0` | `1c5e1bb42a2d91a4b35ca72d3393dc404443d175` |

| Adopter | Current pin | Kind |
| --- | --- | --- |
| glint | `v0.4.0` | tag |
| rusk | `v0.4.0` | tag |

Both adopters pin ai-wire at `v0.4.0` in `Cargo.toml` and `Cargo.lock`.

Check all adopters in one folder with `tools/kit-doctor.sh <apps-folder>`. It
prints app, pinned version, newest version, behind or current, and whether the
pin file and callers agree. `--check` exits non-zero when any app is behind or
out of sync.

## Release sync guard

`.github/workflows/release-sync.yml` runs every six hours and on manual
`workflow_dispatch`. It calls the shared android-kit release guard in kit mode.
It fails when release tag `v0.4.0` no longer targets
`1c5e1bb42a2d91a4b35ca72d3393dc404443d175`, when the tag target is not in
`main` history, or when `main` CI has a red check.

Read the failure from the `::error::release-sync:` lines in the job log or the
job summary. To fix a moved tag, restore `v0.4.0` to
`1c5e1bb42a2d91a4b35ca72d3393dc404443d175`. To move the pin, update the pin
commit and the tag together, then update the adopter pins and docs.
