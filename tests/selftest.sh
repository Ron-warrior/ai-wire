#!/usr/bin/env bash
# Self-test for ai-wire. Needs only bash, git, coreutils and awk: no network,
# no Rust toolchain and no gh.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

fail() { echo "FAIL: $*" >&2; exit 1; }

tool="$ROOT/tools/kit-upgrade.sh"
[ -x "$tool" ] || fail "tools/kit-upgrade.sh is not executable"
sh -n "$tool" || fail "tools/kit-upgrade.sh is not valid POSIX shell"
sh "$tool" --help | grep -q -- '--check' || fail "--help does not mention --check"

# A local bare remote with two annotated tags: no network is used.
seed="$tmp/seed"
remote="$tmp/remote.git"
git init --quiet "$seed"
git -C "$seed" config user.name "Test"
git -C "$seed" config user.email "test@example.com"
printf 'one\n' > "$seed/file.txt"
git -C "$seed" add file.txt
git -C "$seed" commit --quiet -m "one"
git -C "$seed" tag -a -m "v0.1.0" v0.1.0
printf 'two\n' >> "$seed/file.txt"
git -C "$seed" commit --quiet -am "two"
git -C "$seed" tag -a -m "v0.2.0" v0.2.0
git init --quiet --bare "$remote"
git -C "$seed" push --quiet "$remote" --tags
new_sha=$(git --git-dir="$remote" rev-parse 'v0.2.0^{commit}')

make_app() {
    local app=$1
    mkdir -p "$app/scripts" "$app/.github/workflows"
    cat > "$app/Cargo.toml" <<'EOF'
[package]
name = "demo"
version = "0.1.0"

[dependencies]
ai-wire = { git = "https://github.com/Ron-warrior/ai-wire", tag = "v0.1.0" }
EOF
    cat > "$app/Cargo.lock" <<'EOF'
[[package]]
name = "ai-wire"
version = "0.1.0"
source = "git+https://github.com/Ron-warrior/ai-wire?tag=v0.1.0#1111111111111111111111111111111111111111"
EOF
    cat > "$app/scripts/kit-pin.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
expected="v0.1.0"
rev=""
if [ -f "$root/Cargo.lock" ]; then
    rev=$(grep -oE 'ai-wire\?(tag|rev)=[^#"]+' "$root/Cargo.lock" | head -n 1 | cut -d= -f2 || true)
fi
if [ -z "$rev" ] && [ -f "$root/Cargo.toml" ]; then
    rev=$(grep -A3 '^ai-wire[[:space:]]*=' "$root/Cargo.toml" \
        | grep -oE '(tag|rev)[[:space:]]*=[[:space:]]*"[^"]+"' | head -n 1 \
        | sed -E 's/^[^=]*=[[:space:]]*"([^"]+)"$/\1/' || true)
fi
[ -n "$rev" ] || rev=$expected
if [ "${1:-}" = "ai-wire" ]; then
    printf '%s\n' "$rev"
else
    printf 'ai-wire %s\n' "$rev"
fi
EOF
    chmod +x "$app/scripts/kit-pin.sh"
    cat > "$app/.github/workflows/kit-check.yml" <<'EOF'
name: Kit check
on: [push]
jobs:
  kit-check:
    uses: Ron-warrior/ai-wire/.github/workflows/kit-check.yml@v0.1.0
    with:
      kit_ref: v0.1.0
      adopter_repo: Ron-warrior/demo
EOF
    cat > "$app/.github/workflows/release-sync.yml" <<'EOF'
name: Release sync guard
on: [push]
jobs:
  guard:
    uses: Ron-warrior/ai-wire/.github/workflows/release-sync.yml@v0.1.0
    with:
      kit_ref: v0.1.0
      repo: Ron-warrior/demo
EOF
    cat > "$app/README.md" <<'EOF'
# Demo

## Kits

This app adopts ai-wire, pinned at the `v0.1.0` tag.
EOF
}

snap() {
    (cd "$1" && find . -type f -exec cksum {} + | LC_ALL=C sort)
}

app="$tmp/app"
make_app "$app"
before=$(snap "$app")

# --check must report behind and change nothing.
if KIT_UPGRADE_REMOTE="$remote" sh "$tool" --check "$app" > "$tmp/check.out" 2>&1; then
    fail "--check did not fail on a behind app"
fi
grep -q 'behind' "$tmp/check.out" || fail "--check did not say behind"
[ "$before" = "$(snap "$app")" ] || fail "--check changed files"

# Unknown target must fail, list every existing tag and change nothing.
if KIT_UPGRADE_REMOTE="$remote" sh "$tool" "$app" v9.9.9 > "$tmp/unknown.out" 2> "$tmp/unknown.err"; then
    fail "unknown target tag did not fail"
fi
grep -q 'v9.9.9' "$tmp/unknown.err" || fail "unknown tag error does not name the target"
grep -q 'v0.1.0' "$tmp/unknown.err" || fail "unknown tag error does not list v0.1.0"
grep -q 'v0.2.0' "$tmp/unknown.err" || fail "unknown tag error does not list v0.2.0"
[ "$before" = "$(snap "$app")" ] || fail "unknown target changed files"

# Default run upgrades to the newest tag and prints a unified diff.
out=$(KIT_UPGRADE_REMOTE="$remote" sh "$tool" "$app")
grep -q '^diff --git a/Cargo.toml b/Cargo.toml$' <<< "$out" || fail "diff omits Cargo.toml"
grep -q '^diff --git a/Cargo.lock b/Cargo.lock$' <<< "$out" || fail "diff omits Cargo.lock"
grep -q '^diff --git a/scripts/kit-pin.sh b/scripts/kit-pin.sh$' <<< "$out" || fail "diff omits kit-pin.sh"
grep -q '^diff --git a/.github/workflows/kit-check.yml b/.github/workflows/kit-check.yml$' <<< "$out" || fail "diff omits kit-check.yml"
grep -q '^diff --git a/.github/workflows/release-sync.yml b/.github/workflows/release-sync.yml$' <<< "$out" || fail "diff omits release-sync.yml"
grep -q '^diff --git a/README.md b/README.md$' <<< "$out" || fail "diff omits README.md"
grep -q '^+ai-wire = .*tag = "v0.2.0"' <<< "$out" || fail "diff does not show the new Cargo.toml tag"

grep -q 'tag = "v0.2.0"' "$app/Cargo.toml" || fail "Cargo.toml tag was not rewritten"
grep -q "source = \"git+https://github.com/Ron-warrior/ai-wire?tag=v0.2.0#$new_sha\"" "$app/Cargo.lock" \
    || fail "Cargo.lock tag or commit was not rewritten"
grep -q 'expected="v0.2.0"' "$app/scripts/kit-pin.sh" || fail "pin script default was not rewritten"
grep -q 'kit-check.yml@v0.2.0' "$app/.github/workflows/kit-check.yml" || fail "kit-check uses ref was not rewritten"
grep -q 'kit_ref: v0.2.0' "$app/.github/workflows/kit-check.yml" || fail "kit-check kit_ref was not rewritten"
grep -q 'release-sync.yml@v0.2.0' "$app/.github/workflows/release-sync.yml" || fail "release-sync uses ref was not rewritten"
grep -q 'kit_ref: v0.2.0' "$app/.github/workflows/release-sync.yml" || fail "release-sync kit_ref was not rewritten"
grep -q '`v0.2.0`' "$app/README.md" || fail "README Kits line was not rewritten"
[ "$(bash "$app/scripts/kit-pin.sh" ai-wire)" = "v0.2.0" ] || fail "pin script does not print the new pin"

# --check is green after the upgrade and changes nothing.
after=$(snap "$app")
KIT_UPGRADE_REMOTE="$remote" sh "$tool" --check "$app" | grep -q '^ok:' || fail "--check is not green after upgrade"
[ "$after" = "$(snap "$app")" ] || fail "green --check changed files"

# An explicit target also works.
app2="$tmp/app2"
make_app "$app2"
KIT_UPGRADE_REMOTE="$remote" sh "$tool" "$app2" v0.2.0 > "$tmp/explicit.out"
grep -q 'tag = "v0.2.0"' "$app2/Cargo.toml" || fail "explicit target did not update Cargo.toml"
[ "$(bash "$app2/scripts/kit-pin.sh" ai-wire)" = "v0.2.0" ] || fail "explicit target did not update pin script pin"

echo "ai-wire selftest passed"
