#!/usr/bin/env bash
# Check that a remote release tag points at the approved commit.
#
# Usage:
#   tools/release/check-remote-tag.sh <version> <approved full SHA> [remote]
#
# Exit codes:
#   0  tag exists and its commit (peeled for annotated tags) is the approved SHA
#   2  tag does not exist on the remote (the caller decides whether that is ok)
#   1  error: bad input, network/auth failure, or a different target
set -euo pipefail
export LC_ALL=C

die() { printf 'check-remote-tag: %s\n' "$*" >&2; exit 1; }

version=${1:-}
approved=${2:-}
remote=${3:-origin}
[ -n "$version" ] && [ -n "$approved" ] ||
    die "usage: check-remote-tag.sh <version> <approved SHA> [remote]"
[[ "$approved" =~ ^[0-9a-f]{40}$ ]] ||
    die "approved SHA must be a full 40-character lowercase commit SHA"

# 0 = match, 2 = no matching ref, anything else = communication/auth error.
status=0
output=$(git ls-remote --exit-code --tags "$remote" \
    "refs/tags/v$version" "refs/tags/v$version^{}" 2>&1) || status=$?
case $status in
    0) ;;
    2)
        printf 'tag v%s does not exist on %s\n' "$version" "$remote"
        exit 2
        ;;
    *)
        printf '%s\n' "$output" >&2
        die "cannot query tags on $remote (exit $status); this is not 'no tag'"
        ;;
esac

direct=$(printf '%s\n' "$output" |
    awk -v ref="refs/tags/v$version" '$2 == ref { print $1 }')
peeled=$(printf '%s\n' "$output" |
    awk -v ref="refs/tags/v$version^{}" '$2 == ref { print $1 }')
[ -n "$direct" ] || die "unexpected ls-remote output for v$version"
# Annotated tags need the peeled commit; lightweight tags point at it directly.
target=${peeled:-$direct}
[ "$target" = "$approved" ] ||
    die "tag v$version points to $target, not the approved $approved"
printf 'tag v%s points to the approved commit (%s)\n' "$version" "$target"
