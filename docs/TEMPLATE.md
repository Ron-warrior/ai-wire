# New app template

Copy these four files into a new app repository. Replace `<APP_REPO>` with the
repository in `OWNER/NAME` form (for example `Ron-warrior/MyApp`) and
`<APP_CRATE>` with the app crate name (for example `my_app`). Keep the kit pin
at `v0.2.0` everywhere. Update `Cargo.lock` after changing the dependency pin.
Push to `main` and confirm `Kit check` and `Release sync guard` are green.

`Release sync guard` uses android-kit's app-mode guard, so the app must publish
an `.apk` release asset with commit, size and SHA-256 provenance.

## 1. Pin file: `Cargo.toml`

Merge the `[dependencies]` block into an existing manifest, or start with this
minimal file. Commit the updated `Cargo.lock` alongside it.

```toml
[package]
name = "<APP_CRATE>"
version = "0.1.0"
edition = "2021"

[dependencies]
ai-wire = { git = "https://github.com/Ron-warrior/ai-wire", tag = "v0.2.0" }
```

## 2. Pin script: `scripts/kit-pin.sh`

```bash
#!/usr/bin/env bash
# Print the ai-wire pin from Cargo.lock or Cargo.toml.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
pin=""
if [ -f "$root/Cargo.lock" ]; then
    pin=$(grep -oE 'ai-wire\?(tag|rev)=[^#"]+' "$root/Cargo.lock" | head -n 1 | sed 's/.*=//' || true)
fi
if [ -z "$pin" ] && [ -f "$root/Cargo.toml" ]; then
    pin=$(grep -A3 '^ai-wire[[:space:]]*=' "$root/Cargo.toml" \
        | grep -oE '(tag|rev)[[:space:]]*=[[:space:]]*"[^"]+"' | head -n 1 \
        | sed -E 's/.*=[[:space:]]*"([^"]+)"/\1/' || true)
fi
if [ -z "$pin" ]; then
    echo "kit-pin: could not find the ai-wire pin in Cargo.lock or Cargo.toml" >&2
    exit 1
fi
if [[ ! "$pin" =~ ^v[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z]+)*$ && ! "$pin" =~ ^[0-9a-f]{40}$ ]]; then
    echo "kit-pin: bad ai-wire pin: $pin" >&2
    exit 1
fi
printf 'ai-wire %s\n' "$pin"
```

## 3. Kit-check caller: `.github/workflows/kit-check.yml`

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
    uses: Ron-warrior/ai-wire/.github/workflows/kit-check.yml@v0.2.0
    with:
      kit_ref: v0.2.0
      adopter_repo: <APP_REPO>
```

## 4. Release-sync caller: `.github/workflows/release-sync.yml`

```yaml
name: Release sync guard

on:
  schedule:
    - cron: "17 */6 * * *"
  workflow_dispatch:
    inputs:
      release_tag:
        description: Optional release tag to check instead of the newest release
        required: false
        default: ""

permissions:
  contents: read
  checks: read
  statuses: read

jobs:
  guard:
    uses: Ron-warrior/android-kit/.github/workflows/release-sync.yml@v0.2.0
    with:
      mode: app
      repo: <APP_REPO>
      release_tag: ${{ inputs.release_tag }}
      kit_ref: v0.2.0
```
