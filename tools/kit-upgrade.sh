#!/bin/sh
# Upgrade an app repository to a new ai-wire tag.
#
#   tools/kit-upgrade.sh <app-repo> [target-tag]
#   tools/kit-upgrade.sh --check <app-repo> [target-tag]
#   tools/kit-upgrade.sh --help
#
# The newest remote v* tag is the default target. The tool rewrites the
# Cargo.toml dependency tag, the Cargo.lock git source tag and commit, any pin
# default in scripts/kit-pin.sh, ai-wire workflow caller refs when present, and
# the README Kits line. It prints a unified diff and does not commit or push.
set -eu

KIT=ai-wire
REMOTE=${KIT_UPGRADE_REMOTE:-https://github.com/Ron-warrior/ai-wire.git}

usage() {
    cat <<'EOF'
usage: tools/kit-upgrade.sh [--check] <app-repo> [target-tag]

Upgrade an app repository that pins ai-wire to target-tag (default: the newest
v* tag in https://github.com/Ron-warrior/ai-wire.git).

  --check    change nothing; exit 0 only when the app is already on target-tag
             with every tracked file in sync, exit 1 when behind or out of sync
  -h, --help show this help

Files updated: the ai-wire dependency tag in Cargo.toml (root or
crates/*/Cargo.toml), the matching tag and commit in Cargo.lock, any pin
default in scripts/kit-pin.sh, ai-wire workflow caller refs in
.github/workflows/*.yml when present, and the README Kits line. A unified diff
is printed. The tool does not commit or push. An unknown target tag fails and
lists the tags that exist.
EOF
}

die() {
    printf 'kit-upgrade: %s\n' "$*" >&2
    exit 1
}

repl_awk='
function repl(line, old, new,   out, i) {
    out = ""
    while ((i = index(line, old)) > 0) {
        out = out substr(line, 1, i - 1) new
        line = substr(line, i + length(old))
    }
    return out line
}
'

check=0
app_arg=""
target_arg=""
while [ $# -gt 0 ]; do
    case "$1" in
        -h|--help)
            usage
            exit 0
            ;;
        --check)
            check=1
            ;;
        --)
            shift
            while [ $# -gt 0 ]; do
                if [ -z "$app_arg" ]; then
                    app_arg=$1
                elif [ -z "$target_arg" ]; then
                    target_arg=$1
                else
                    usage >&2
                    exit 2
                fi
                shift
            done
            break
            ;;
        -*)
            printf 'kit-upgrade: unknown option: %s (try --help)\n' "$1" >&2
            exit 2
            ;;
        *)
            if [ -z "$app_arg" ]; then
                app_arg=$1
            elif [ -z "$target_arg" ]; then
                target_arg=$1
            else
                usage >&2
                exit 2
            fi
            ;;
    esac
    if [ $# -gt 0 ]; then
        shift
    fi
done

[ -n "$app_arg" ] || { usage >&2; exit 2; }
[ -d "$app_arg" ] || die "app folder not found: $app_arg"
app=$(cd "$app_arg" && pwd)

raw_tags=$(git ls-remote --tags --refs "$REMOTE" 'refs/tags/v*' 2>/dev/null) ||
    die "cannot read tags from $REMOTE"
tags=$(printf '%s\n' "$raw_tags" |
    sed -n 's#.*refs/tags/##p' |
    grep -E '^v[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z]+)*$' |
    LC_ALL=C sort -V || true)
[ -n "$tags" ] || die "no version tags found at $REMOTE"
newest=$(printf '%s\n' "$tags" | tail -n 1)
all_tags=$(printf '%s\n' "$tags" | tr '\n' ' ' | sed 's/ $//')

if [ -n "$target_arg" ]; then
    new=$target_arg
else
    new=$newest
fi
if ! printf '%s\n' "$tags" | grep -F -x "$new" >/dev/null; then
    die "target tag $new does not exist; existing tags: $all_tags"
fi

tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/kit-upgrade.XXXXXX")
trap 'rm -rf "$tmpdir"' 0 1 2 15
stage="$tmpdir/stage"
mkdir -p "$stage"
list="$tmpdir/list"
changed_list="$tmpdir/changed"
: > "$list"
: > "$changed_list"

stage_put() {
    rel=$1
    mkdir -p "$stage/$(dirname "$rel")"
    cat > "$stage/$rel"
    printf '%s\n' "$rel" >> "$list"
}

replace_literal() {
    awk -v old="$2" -v new="$3" "$repl_awk"'
        {
            print repl($0, old, new)
        }
    ' "$1" > "$4"
}

# ---- locate the pin in Cargo.toml and scripts/kit-pin.sh -------------------
manifest=""
for candidate in "$app/Cargo.toml" "$app"/crates/*/Cargo.toml; do
    [ -f "$candidate" ] || continue
    if grep -Eq '^ai-wire[[:space:]]*=' "$candidate"; then
        manifest=$candidate
        break
    fi
done
[ -n "$manifest" ] || die "could not find an ai-wire dependency in Cargo.toml or crates/*/Cargo.toml"
manifest_rel=${manifest#"$app"/}

dep_line=$(awk '/^ai-wire[[:space:]]*=/ { print; exit }' "$manifest")
old=$(printf '%s\n' "$dep_line" |
    sed -n 's/.*tag[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p')
[ -n "$old" ] || die "could not find a tag pin for ai-wire on the ai-wire line in $manifest_rel"

script="$app/scripts/kit-pin.sh"
[ -f "$script" ] || die "missing pin script: scripts/kit-pin.sh"
script_out=$(bash "$script" "$KIT" 2>/dev/null) ||
    script_out=$(bash "$script" 2>/dev/null) ||
    die "scripts/kit-pin.sh failed"
script_pin=$(printf '%s\n' "$script_out" | awk -v k="$KIT" '$1 == k { print $2; exit }')
if [ -z "$script_pin" ] && [ "$(printf '%s\n' "$script_out" | wc -l)" -eq 1 ]; then
    bare_pin=$(printf '%s' "$script_out" | tr -d '[:space:]')
    if printf '%s\n' "$bare_pin" |
        grep -Eq '^(v[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z]+)*|[0-9a-f]{40})$'; then
        script_pin=$bare_pin
    fi
fi
if [ -z "$script_pin" ]; then
    script_out=$(bash "$script" 2>/dev/null) ||
        die "scripts/kit-pin.sh failed"
    script_pin=$(printf '%s\n' "$script_out" | awk -v k="$KIT" '$1 == k { print $2; exit }')
fi
[ -n "$script_pin" ] || die "scripts/kit-pin.sh did not report a $KIT pin"
if [ "$script_pin" != "$old" ]; then
    die "scripts/kit-pin.sh reports $KIT $script_pin but $manifest_rel pins $old"
fi

# ---- resolve the target tag commit (needed for Cargo.lock) ----------------
refs=$(git ls-remote "$REMOTE" "refs/tags/$new" "refs/tags/$new^{}" 2>/dev/null) ||
    die "cannot resolve tag $new in $REMOTE"
new_sha=$(printf '%s\n' "$refs" | awk '
    {
        ref = $2
        if (length(ref) >= 3 && substr(ref, length(ref) - 2) == "^{}") {
            print $1
            exit
        }
    }')
if [ -z "$new_sha" ]; then
    new_sha=$(printf '%s\n' "$refs" | awk -v r="refs/tags/$new" '$2 == r { print $1; exit }')
fi
[ -n "$new_sha" ] || die "cannot resolve tag $new to a commit"

# ---- stage rewritten files -------------------------------------------------
awk -v old="$old" -v new="$new" "$repl_awk"'
    /^ai-wire[[:space:]]*=/ { $0 = repl($0, old, new) }
    { print }
' "$manifest" > "$tmpdir/manifest"
stage_put "$manifest_rel" < "$tmpdir/manifest"
if [ "$old" != "$new" ] && cmp -s "$manifest" "$stage/$manifest_rel"; then
    die "could not rewrite the ai-wire tag in $manifest_rel"
fi

if [ -f "$app/Cargo.lock" ]; then
    if ! grep -q '^source = "git+https://github.com/Ron-warrior/ai-wire?' "$app/Cargo.lock"; then
        die "could not find the ai-wire source entry in Cargo.lock"
    fi
    awk -v new="$new" -v sha="$new_sha" '
        index($0, "source = \"git+https://github.com/Ron-warrior/ai-wire?") == 1 {
            print "source = \"git+https://github.com/Ron-warrior/ai-wire?tag=" new "#" sha "\""
            next
        }
        { print }
    ' "$app/Cargo.lock" > "$tmpdir/lock"
    stage_put "Cargo.lock" < "$tmpdir/lock"
fi

if grep -qF "$old" "$script" 2>/dev/null; then
    replace_literal "$script" "$old" "$new" "$tmpdir/pin-script"
else
    cp "$script" "$tmpdir/pin-script"
fi
stage_put "scripts/kit-pin.sh" < "$tmpdir/pin-script"

if [ -d "$app/.github/workflows" ]; then
    for wf in "$app/.github/workflows"/*.yml "$app/.github/workflows"/*.yaml; do
        [ -f "$wf" ] || continue
        wf_rel=${wf#"$app"/}
        if grep -qF "Ron-warrior/$KIT/" "$wf"; then
            awk -v old="$old" -v new="$new" "$repl_awk"'
                {
                    line = $0
                    if ($0 ~ /^[[:space:]]*uses:/ &&
                        index($0, "Ron-warrior/'"$KIT"'/") > 0 &&
                        index($0, old) > 0) {
                        line = repl(line, old, new)
                    }
                    if ($0 ~ /^[[:space:]]*kit[_-]ref:/ && index($0, old) > 0) {
                        line = repl(line, old, new)
                    }
                    print line
                }
            ' "$wf" > "$tmpdir/wf"
        else
            cp "$wf" "$tmpdir/wf"
        fi
        stage_put "$wf_rel" < "$tmpdir/wf"
    done
fi

[ -f "$app/README.md" ] || die "missing README.md"
readme_status=0
awk -v old="$old" -v new="$new" "$repl_awk"'
    /^#{1,6}[[:space:]]/ {
        heading = tolower($0)
        in_kit = (index(heading, "kit") > 0) ? 1 : 0
        print
        next
    }
    {
        line = $0
        if (in_kit && index(line, old) > 0) {
            line = repl(line, old, new)
            changed = 1
        }
        if (in_kit && index(line, new) > 0) {
            seen = 1
        }
        print line
    }
    END {
        if (changed || seen) {
            exit 0
        }
        exit 3
    }
' "$app/README.md" > "$tmpdir/readme" || readme_status=$?
if [ "$readme_status" -ne 0 ]; then
    die "could not find a README kit section naming the $KIT pin $old or $new"
fi
stage_put "README.md" < "$tmpdir/readme"

# ---- compare staged files, then print diff or check result ----------------
changed=0
while IFS= read -r rel; do
    if ! cmp -s "$app/$rel" "$stage/$rel"; then
        changed=$((changed + 1))
        printf '%s\n' "$rel" >> "$changed_list"
        if [ "$check" -eq 0 ]; then
            printf 'diff --git a/%s b/%s\n' "$rel" "$rel"
            diff -u --label "a/$rel" --label "b/$rel" "$app/$rel" "$stage/$rel" || true
        fi
    fi
done < "$list"

if [ "$check" -eq 1 ]; then
    if [ "$old" = "$new" ] && [ "$changed" -eq 0 ]; then
        printf 'ok: %s pins %s %s (up to date)\n' "$app" "$KIT" "$new"
        exit 0
    fi
    if [ "$old" != "$new" ]; then
        printf 'behind: %s pins %s %s; target is %s\n' "$app" "$KIT" "$old" "$new"
    else
        printf 'out of sync: %s pins %s %s; files differ from target\n' "$app" "$KIT" "$new"
    fi
    while IFS= read -r rel; do
        printf '  %s\n' "$rel"
    done < "$changed_list"
    exit 1
fi

if [ "$changed" -eq 0 ]; then
    printf 'up to date: %s already pins %s %s; nothing to change\n' "$app" "$KIT" "$new"
    exit 0
fi

while IFS= read -r rel; do
    cat "$stage/$rel" > "$app/$rel"
done < "$changed_list"

if [ "$old" = "$new" ]; then
    printf 'updated: %s %s %s (%s file(s) changed)\n' "$app" "$KIT" "$new" "$changed"
else
    printf 'upgraded: %s %s %s -> %s (%s file(s) changed)\n' "$app" "$KIT" "$old" "$new" "$changed"
fi
