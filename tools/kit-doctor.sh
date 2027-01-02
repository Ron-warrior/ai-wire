#!/bin/sh
# Report the ai-wire pin status of every app checkout in a folder.
#
#   tools/kit-doctor.sh <apps-folder>
#   tools/kit-doctor.sh --check <apps-folder>
#   tools/kit-doctor.sh --help
#
# The table lists each app, its pinned ai-wire version from scripts/kit-pin.sh,
# the newest ai-wire tag, behind/current status, and whether the pin script and
# callers agree. --check exits non-zero when an app is behind or out of sync.
set -eu

KIT=ai-wire
REMOTE=${KIT_DOCTOR_REMOTE:-${KIT_UPGRADE_REMOTE:-https://github.com/Ron-warrior/ai-wire.git}}

usage() {
    cat <<'EOF'
usage: tools/kit-doctor.sh [--check] <apps-folder>

Print a table for every app checkout in <apps-folder> that pins ai-wire:
  APP  PINNED  NEWEST  STATUS  AGREE

PINNED is the version reported by scripts/kit-pin.sh, NEWEST is the newest
ai-wire version tag, STATUS is current or behind, and AGREE is yes only when
the pin script, Cargo.toml, Cargo.lock and any ai-wire workflow caller agree.

Options:
  --check   exit non-zero when any app is behind or out of sync
  -h, --help
            show this help and exit
EOF
}

die() {
    printf 'kit-doctor: %s\n' "$*" >&2
    exit 1
}

is_pin() {
    printf '%s\n' "$1" | grep -Eq '^(v[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z]+)*|[0-9a-f]{40})$'
}

check=0
folder=""
while [ $# -gt 0 ]; do
    case "$1" in
        --check) check=1 ;;
        -h|--help) usage; exit 0 ;;
        --)
            shift
            while [ $# -gt 0 ]; do
                if [ -z "$folder" ]; then
                    folder=$1
                else
                    usage >&2
                    exit 2
                fi
                shift
            done
            break
            ;;
        -*) die "unknown option: $1 (try --help)" ;;
        *)
            if [ -z "$folder" ]; then
                folder=$1
            else
                usage >&2
                exit 2
            fi
            ;;
    esac
    shift
done

[ -n "$folder" ] || { usage >&2; exit 2; }
[ -d "$folder" ] || die "apps folder not found: $folder"
case "$folder" in
    */) folder=${folder%/} ;;
esac

raw=$(git ls-remote --tags --refs "$REMOTE" 'refs/tags/v*' 2>/dev/null) ||
    die "cannot list tags from $REMOTE"
tags=$(printf '%s\n' "$raw" |
    sed -n 's#.*refs/tags/##p' |
    grep -E '^v[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z]+)*$' |
    LC_ALL=C sort -V || true)
[ -n "$tags" ] || die "$KIT has no version tags at $REMOTE"
newest=$(printf '%s\n' "$tags" | tail -n 1)

tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/kit-doctor.XXXXXX")
trap 'rm -rf "$tmpdir"' EXIT HUP INT TERM
rows="$tmpdir/rows"
: > "$rows"
apps="$tmpdir/apps"
: > "$apps"

for dir in "$folder"/*; do
    [ -d "$dir" ] || continue
    app=${dir##*/}
    [ -f "$dir/scripts/kit-pin.sh" ] || continue
    is_app=0
    for candidate in "$dir/Cargo.toml" "$dir"/crates/*/Cargo.toml; do
        [ -f "$candidate" ] || continue
        if grep -Eq '^[[:space:]]*ai-wire[[:space:]]*=' "$candidate"; then
            is_app=1
            break
        fi
    done
    if [ "$is_app" -eq 0 ] && [ -f "$dir/Cargo.lock" ]; then
        if grep -q 'source = "git+https://github.com/Ron-warrior/ai-wire?' "$dir/Cargo.lock"; then
            is_app=1
        fi
    fi
    [ "$is_app" -eq 1 ] || continue
    printf '%s\n' "$app" >> "$apps"
done

LC_ALL=C sort -o "$apps" "$apps"
[ -s "$apps" ] || die "no $KIT app checkouts found in $folder"

bad=0
while IFS= read -r app; do
    dir="$folder/$app"
    agree=1
    pin="?"

    # Pin script: scripts/kit-pin.sh, either 'ai-wire <pin>' or a bare <pin>.
    if [ -f "$dir/scripts/kit-pin.sh" ]; then
        pin_out=$(bash "$dir/scripts/kit-pin.sh" "$KIT" 2>/dev/null) ||
            pin_out=$(bash "$dir/scripts/kit-pin.sh" 2>/dev/null) || pin_out=
        pin=$(printf '%s\n' "$pin_out" |
            awk -v k="$KIT" '$1 == k && NF >= 2 { print $2; exit }')
        if [ -z "$pin" ]; then
            pin=$(printf '%s\n' "$pin_out" |
                awk 'NF { n++; val=$NF } END { if (n == 1) print val }')
        fi
        if [ -z "$pin" ]; then
            pin="?"
            agree=0
        elif ! is_pin "$pin"; then
            agree=0
        fi
    else
        agree=0
    fi

    # Cargo.toml / crates/*/Cargo.toml pin.
    manifest=""
    for candidate in "$dir/Cargo.toml" "$dir"/crates/*/Cargo.toml; do
        [ -f "$candidate" ] || continue
        if grep -Eq '^[[:space:]]*ai-wire[[:space:]]*=' "$candidate"; then
            manifest=$candidate
            break
        fi
    done
    if [ -n "$manifest" ]; then
        dep_line=$(awk '/^[[:space:]]*ai-wire[[:space:]]*=/ { print; exit }' "$manifest")
        manifest_pin=$(printf '%s\n' "$dep_line" |
            grep -oE '(tag|rev)[[:space:]]*=[[:space:]]*"[^"]+"' |
            head -n 1 |
            sed -E 's/^[^=]*=[[:space:]]*"([^"]+)"$/\1/' || true)
        if [ -z "$manifest_pin" ] || [ "$manifest_pin" != "$pin" ]; then
            agree=0
        fi
    else
        agree=0
    fi

    # Cargo.lock ai-wire git source pin.
    if [ -f "$dir/Cargo.lock" ]; then
        lock_pin=$(awk '
            index($0, "source = \"git+https://github.com/Ron-warrior/ai-wire?") == 1 {
                line = $0
                sub(/^.*[?&](tag|rev)=/, "", line)
                sub(/["#].*$/, "", line)
                print line
                exit
            }
        ' "$dir/Cargo.lock")
        if [ -z "$lock_pin" ] || [ "$lock_pin" != "$pin" ]; then
            agree=0
        fi
    else
        agree=0
    fi

    # Any workflow that calls Ron-warrior/ai-wire must agree in its uses ref
    # and in any kit_ref / kit-ref input.
    if [ -d "$dir/.github/workflows" ]; then
        for wf in "$dir/.github/workflows"/*.yml "$dir/.github/workflows"/*.yaml; do
            [ -f "$wf" ] || continue
            grep -Eq '^[[:space:]]*uses:[[:space:]]*Ron-warrior/ai-wire/' "$wf" || continue
            calls=$(awk '
                /^[[:space:]]*uses:[[:space:]]*Ron-warrior\/ai-wire\// {
                    line = $0
                    sub(/^[^@]*@/, "", line)
                    sub(/[[:space:]#].*$/, "", line)
                    gsub(/["\047]/, "", line)
                    print "USES\t" line
                }
                /^[[:space:]]*kit[_-]ref:[[:space:]]*/ {
                    line = $0
                    sub(/^[[:space:]]*kit[_-]ref:[[:space:]]*/, "", line)
                    sub(/[[:space:]]*#.*$/, "", line)
                    gsub(/["\047]/, "", line)
                    gsub(/[[:space:]]/, "", line)
                    print "REF\t" line
                }
            ' "$wf")
            while IFS="$(printf '\t')" read -r kind val; do
                [ -n "$kind" ] || continue
                if [ "$kind" = "USES" ] || [ "$kind" = "REF" ]; then
                    if [ -z "$val" ] || [ "$val" != "$pin" ]; then
                        agree=0
                    fi
                fi
            done <<EOF
$calls
EOF
        done
    fi

    if [ "$pin" = "$newest" ]; then
        status=current
    else
        status=behind
    fi
    if [ "$agree" -eq 1 ]; then
        agree_text=yes
    else
        agree_text=no
    fi

    if [ "$status" != "current" ] || [ "$agree" -ne 1 ]; then
        bad=$((bad + 1))
    fi
    printf '%s\t%s\t%s\t%s\t%s\n' "$app" "$pin" "$newest" "$status" "$agree_text" >> "$rows"
done < "$apps"

awk -F '\t' '
    BEGIN {
        w[1] = length("APP")
        w[2] = length("PINNED")
        w[3] = length("NEWEST")
        w[4] = length("STATUS")
        w[5] = length("AGREE")
    }
    {
        row[NR] = $0
        for (i = 1; i <= 5; i++) {
            if (length($i) > w[i]) w[i] = length($i)
        }
    }
    END {
        printf "%-*s  %-*s  %-*s  %-*s  %s\n", w[1], "APP", w[2], "PINNED", w[3], "NEWEST", w[4], "STATUS", "AGREE"
        for (r = 1; r <= NR; r++) {
            split(row[r], a, "\t")
            printf "%-*s  %-*s  %-*s  %-*s  %s\n", w[1], a[1], w[2], a[2], w[3], a[3], w[4], a[4], a[5]
        }
    }
' "$rows"

if [ "$check" -eq 1 ] && [ "$bad" -gt 0 ]; then
    printf 'kit-doctor: %s app(s) behind or out of sync\n' "$bad" >&2
    exit 1
fi
exit 0
