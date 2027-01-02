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

doctor="$ROOT/tools/kit-doctor.sh"
[ -x "$doctor" ] || fail "tools/kit-doctor.sh is not executable"
sh -n "$doctor" || fail "tools/kit-doctor.sh is not valid POSIX shell"
sh "$doctor" --help | grep -q -- '--check' || fail "kit-doctor --help does not mention --check"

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

# --- kit-doctor over a folder of app checkouts -----------------------------
apps="$tmp/apps"
mkdir -p "$apps/notes"
printf 'not an app\n' > "$apps/notes/README.md"
cp -a "$app" "$apps/alpha"
cp -a "$app2" "$apps/beta"
before=$(snap "$apps")
KIT_DOCTOR_REMOTE="$remote" sh "$doctor" "$apps" > "$tmp/doctor-current.out" ||
    fail "kit-doctor failed on a current folder"
grep -qE '^APP[[:space:]]+PINNED[[:space:]]+NEWEST[[:space:]]+STATUS[[:space:]]+AGREE$' "$tmp/doctor-current.out" ||
    fail "kit-doctor table header is missing"
grep -qE '^alpha[[:space:]]+v0\.2\.0[[:space:]]+v0\.2\.0[[:space:]]+current[[:space:]]+yes$' "$tmp/doctor-current.out" ||
    fail "kit-doctor did not mark alpha current and in agreement"
grep -qE '^beta[[:space:]]+v0\.2\.0[[:space:]]+v0\.2\.0[[:space:]]+current[[:space:]]+yes$' "$tmp/doctor-current.out" ||
    fail "kit-doctor did not mark beta current and in agreement"
if grep -q 'notes' "$tmp/doctor-current.out"; then
    fail "kit-doctor listed a folder that is not an ai-wire app"
fi
KIT_DOCTOR_REMOTE="$remote" sh "$doctor" --check "$apps" >/dev/null ||
    fail "kit-doctor --check failed when every app is current"
KIT_UPGRADE_REMOTE="$remote" sh "$doctor" --check "$apps" >/dev/null ||
    fail "kit-doctor did not honor KIT_UPGRADE_REMOTE fallback"
[ "$before" = "$(snap "$apps")" ] || fail "kit-doctor changed app files"

# A mismatched caller must show agree=no and fail --check.
cp -a "$app2" "$apps/gamma"
sed -i 's/kit_ref: v0.2.0/kit_ref: v0.1.0/' "$apps/gamma/.github/workflows/kit-check.yml"
if KIT_DOCTOR_REMOTE="$remote" sh "$doctor" --check "$apps" > "$tmp/doctor-disagree.out" 2>&1; then
    fail "kit-doctor --check did not fail on a caller mismatch"
fi
grep -qE '^gamma[[:space:]]+v0\.2\.0[[:space:]]+v0\.2\.0[[:space:]]+current[[:space:]]+no$' "$tmp/doctor-disagree.out" ||
    fail "kit-doctor did not flag the mismatched caller"
sed -i 's/kit_ref: v0.1.0/kit_ref: v0.2.0/' "$apps/gamma/.github/workflows/kit-check.yml"
KIT_DOCTOR_REMOTE="$remote" sh "$doctor" --check "$apps" >/dev/null ||
    fail "kit-doctor --check stayed red after fixing the caller"

# One app back on v0.1.0 must be flagged and fail --check, then revert.
rm -rf "$apps/beta"
make_app "$apps/beta"
KIT_DOCTOR_REMOTE="$remote" sh "$doctor" "$apps" > "$tmp/doctor-behind-table.out" ||
    fail "kit-doctor table command failed on a behind app"
grep -qE '^beta[[:space:]]+v0\.1\.0[[:space:]]+v0\.2\.0[[:space:]]+behind[[:space:]]+yes$' "$tmp/doctor-behind-table.out" ||
    fail "kit-doctor did not flag beta as behind"
if KIT_DOCTOR_REMOTE="$remote" sh "$doctor" --check "$apps" > "$tmp/doctor-behind.out" 2>&1; then
    fail "kit-doctor --check did not fail when an app is behind"
fi
grep -qE '^alpha[[:space:]]+v0\.2\.0[[:space:]]+v0\.2\.0[[:space:]]+current[[:space:]]+yes$' "$tmp/doctor-behind.out" ||
    fail "kit-doctor stopped showing alpha as current"
grep -qE '^beta[[:space:]]+v0\.1\.0[[:space:]]+v0\.2\.0[[:space:]]+behind[[:space:]]+yes$' "$tmp/doctor-behind.out" ||
    fail "kit-doctor --check table did not flag beta as behind"
rm -rf "$apps/beta"
cp -a "$app2" "$apps/beta"
KIT_DOCTOR_REMOTE="$remote" sh "$doctor" --check "$apps" >/dev/null ||
    fail "kit-doctor --check stayed red after reverting beta"

echo "kit-doctor ok"

# ---- strict retry helper (429/5xx only, backoff with jitter) --------------
if command -v cargo >/dev/null 2>&1; then
    cargo test --quiet retry_backoff >/dev/null || fail "retry backoff unit tests failed"
    cargo run --quiet --example retry -- --help | grep -q '^usage:' ||
        fail "retry example --help is missing usage"
else
    grep -q 'pub struct RetryBackoff' "$ROOT/src/retry.rs" || fail "RetryBackoff is missing"
    grep -q 'pub fn retry_with_backoff' "$ROOT/src/retry.rs" || fail "retry_with_backoff is missing"
    grep -q 'retry_with_backoff' "$ROOT/src/lib.rs" || fail "retry_with_backoff is not re-exported"
    grep -q 'retry_backoff_gives_up_after_max_attempts' "$ROOT/src/retry.rs" ||
        fail "retry give-up test is missing"
fi
echo "retry helper ok"
echo "ai-wire selftest passed"
