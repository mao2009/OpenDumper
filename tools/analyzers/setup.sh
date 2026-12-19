#!/usr/bin/env bash
# Fetch and build the pinned development analyzers.
#
# Usage:
#   tools/analyzers/setup.sh [--only NAME] [--force]
#
# Source checkouts and binaries live in target/analyzer-tools/ (gitignored).
# The pinned revision comes from tools/analyzers/analyzers.lock.
#
# Exit codes:
#   0 success        2 invalid lock/config
#   4 pin mismatch   5 fetch failure
#   6 build failure  7 binary not produced
#   8 install/verify failure  9 dirty or foreign checkout
#  10 could not invalidate the previous stamp (setup not started)
set -euo pipefail

# shellcheck source=tools/analyzers/lib.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib.sh"

only=""
force=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --only)
            only="${2:-}"
            if [[ -z "$only" ]]; then
                echo "usage: setup.sh [--only NAME] [--force]" >&2
                exit 2
            fi
            shift 2
            ;;
        --force)
            force=1
            shift
            ;;
        -h | --help)
            sed -n '2,15p' "$0"
            exit 0
            ;;
        *)
            echo "CONFIG_ERROR: unknown argument '$1'" >&2
            exit 2
            ;;
    esac
done

entries="$(lock_entries)" || exit $?

if [[ -n "$only" ]]; then
    if ! awk -F'\t' -v n="$only" '$1 == n { found = 1 } END { exit found ? 0 : 1 }' <<<"$entries"; then
        echo "CONFIG_ERROR: unknown tool '$only' (see analyzers.lock)" >&2
        exit 2
    fi
fi

mkdir -p "$ANALYZERS_SRC" "$ANALYZERS_BIN"

# Serialize setups in one workspace. This is not a security boundary; it only
# prevents two setups from interleaving binary/stamp updates.
if command -v flock >/dev/null 2>&1; then
    exec 9>"$ANALYZERS_WORK/setup.lock"
    flock 9
fi

failure_code=0

normalize_url() {
    local url="$1"
    url="${url%/}"
    url="${url%.git}"
    printf '%s\n' "$url"
}

checkout_is_clean() {
    local dir="$1" out
    out="$(git -C "$dir" status --porcelain=v1 --untracked-files=normal -- . ':(exclude)target' 2>&1)" || return 1
    if [[ -n "$out" ]]; then
        printf '%s\n' "$out" >&2
        return 1
    fi
    return 0
}

write_failed_marker() {
    local name="$1" binary="$2" sha="$3" code="$4" attempt="$5"
    local marker tmp previous_sha="-" previous_hash="-"
    marker="$(failed_path "$name")"
    previous_sha="$(installed_sha "$name" 2>/dev/null || true)"
    previous_hash="$(installed_binary_sha256 "$name" 2>/dev/null || true)"
    if [[ -z "$previous_sha" ]]; then
        previous_sha="$(stamp_field "$(stamp_path "$name").invalid" source_sha 2>/dev/null || true)"
    fi
    if [[ -z "$previous_hash" ]]; then
        previous_hash="$(stamp_field "$(stamp_path "$name").invalid" binary_sha256 2>/dev/null || true)"
    fi
    [[ -n "$previous_sha" ]] || previous_sha="-"
    [[ -n "$previous_hash" ]] || previous_hash="-"
    tmp="$(mktemp "$ANALYZERS_BIN/.$name.failed.XXXXXX")" || return 1
    {
        printf 'schema_version=1\n'
        printf 'tool=%s\n' "$name"
        printf 'binary=%s\n' "$binary"
        printf 'source_sha=%s\n' "$sha"
        printf 'phase=setup\n'
        printf 'exit_code=%s\n' "$code"
        printf 'attempt=%s\n' "$attempt"
        printf 'previous_source_sha=%s\n' "$previous_sha"
        printf 'previous_binary_sha256=%s\n' "$previous_hash"
    } >"$tmp" || { rm -f "$tmp"; return 1; }
    if ! mv -f "$tmp" "$marker"; then
        rm -f "$tmp"
        return 1
    fi
}

setup_one() {
    local name="$1" url="$2" sha="$3" binary="$4" package="$5" license="$6" attempt="$7"
    local dir stamp marker invalid clone_tmp actual_remote actual_sha built version version_code bin_sha
    local tmp_bin tmp_stamp
    dir="$ANALYZERS_SRC/$name"
    stamp="$(stamp_path "$name")"
    marker="$(failed_path "$name")"

    # Verified cache/previous-install fast path. A failed marker makes this fail.
    if [[ "$force" == 0 ]] && verify_installed "$name" "$sha" "$binary" >/dev/null 2>&1; then
        echo "READY (cached): $name [${sha:0:12}]"
        return 0
    fi

    # A real re-setup starts here. Deactivate the previous stamp first so that a
    # later failure (including a failure to write the .failed marker) can never
    # verify as this run's success. The old binary is left in place.
    invalid="$stamp.invalid"
    if [[ -e "$stamp" ]]; then
        if ! mv -f "$stamp" "$invalid"; then
            echo "INVALIDATE_FAILURE: could not deactivate $stamp; refusing to start $name" >&2
            return 10
        fi
    fi

    if [[ -e "$dir" ]] && ! git -C "$dir" rev-parse --git-dir >/dev/null 2>&1; then
        echo "DIRTY_CHECKOUT: $dir exists but is not a git checkout; move it away manually" >&2
        return 9
    fi

    if [[ ! -e "$dir" ]]; then
        clone_tmp="$ANALYZERS_SRC/.$name.clone.$$"
        rm -rf "$clone_tmp"
        if ! GIT_TERMINAL_PROMPT=0 git clone --quiet "$url" "$clone_tmp"; then
            rm -rf "$clone_tmp"
            echo "FETCH_FAILURE: could not clone $url" >&2
            return 5
        fi
        if ! mv "$clone_tmp" "$dir"; then
            rm -rf "$clone_tmp"
            echo "INSTALL_FAILURE: could not move the clone into $dir" >&2
            return 8
        fi
    fi

    actual_remote="$(git -C "$dir" remote get-url origin 2>/dev/null || true)"
    if [[ "$(normalize_url "$actual_remote")" != "$(normalize_url "$url")" ]]; then
        echo "CONFIG_ERROR: $dir origin is '$actual_remote', lock says '$url'; move the checkout away manually" >&2
        return 2
    fi

    if ! checkout_is_clean "$dir"; then
        echo "DIRTY_CHECKOUT: $dir has local changes; commit, stash or remove them (not deleted automatically)" >&2
        return 9
    fi

    if ! git -C "$dir" cat-file -e "$sha^{commit}" 2>/dev/null; then
        if ! GIT_TERMINAL_PROMPT=0 git -C "$dir" fetch --quiet origin; then
            echo "FETCH_FAILURE: pinned commit $sha not present and fetch failed for $url" >&2
            return 5
        fi
    fi
    if ! git -C "$dir" checkout --quiet --detach "$sha"; then
        echo "FETCH_FAILURE: pinned commit $sha is not available from $url" >&2
        return 5
    fi
    actual_sha="$(git -C "$dir" rev-parse HEAD)" || {
        echo "PIN_MISMATCH: could not read HEAD of $dir" >&2
        return 4
    }
    if [[ "$actual_sha" != "$sha" ]]; then
        echo "PIN_MISMATCH: $name checked out $actual_sha, lock says $sha" >&2
        return 4
    fi
    if ! checkout_is_clean "$dir"; then
        echo "DIRTY_CHECKOUT: $dir has local changes; commit, stash or remove them (not deleted automatically)" >&2
        return 9
    fi

    echo "BUILD: $name @ $sha ($license)"
    if ! (cd "$dir" && CARGO_TARGET_DIR="$dir/target" cargo build --quiet --release --locked -p "$package"); then
        echo "BUILD_FAILURE: cargo build failed for $name ($package)" >&2
        return 6
    fi
    built="$dir/target/release/$binary"
    if [[ ! -x "$built" ]]; then
        echo "BUILD_FAILURE: expected binary '$binary' was not produced by $package" >&2
        return 7
    fi

    # Stage in the destination directory, validate, then rename binary first and
    # stamp last. A crash in between leaves a hash mismatch, never a false OK.
    tmp_bin="$(mktemp "$ANALYZERS_BIN/.$binary.XXXXXX")" || { echo "INSTALL_FAILURE: mktemp failed" >&2; return 8; }
    if ! tmp_stamp="$(mktemp "$ANALYZERS_BIN/.$name.stamp.XXXXXX")"; then
        rm -f "$tmp_bin"
        echo "INSTALL_FAILURE: mktemp failed" >&2
        return 8
    fi
    if ! install -m 0755 "$built" "$tmp_bin"; then
        rm -f "$tmp_bin" "$tmp_stamp"
        echo "INSTALL_FAILURE: could not stage $binary" >&2
        return 8
    fi
    if ! bin_sha="$(sha256_file "$tmp_bin")"; then
        rm -f "$tmp_bin" "$tmp_stamp"
        echo "INSTALL_FAILURE: no SHA-256 tool available" >&2
        return 8
    fi
    if command -v timeout >/dev/null 2>&1; then
        if version="$(timeout 10 "$tmp_bin" --version 2>&1)"; then :; else
            version_code=$?
            rm -f "$tmp_bin" "$tmp_stamp"
            echo "INSTALL_FAILURE: $binary --version exited $version_code" >&2
            return 8
        fi
    else
        if version="$("$tmp_bin" --version 2>&1)"; then :; else
            version_code=$?
            rm -f "$tmp_bin" "$tmp_stamp"
            echo "INSTALL_FAILURE: $binary --version exited $version_code" >&2
            return 8
        fi
    fi
    if [[ -z "$version" ]]; then
        rm -f "$tmp_bin" "$tmp_stamp"
        echo "INSTALL_FAILURE: $binary --version produced no output" >&2
        return 8
    fi
    {
        printf 'schema_version=1\n'
        printf 'tool=%s\n' "$name"
        printf 'binary=%s\n' "$binary"
        printf 'source_sha=%s\n' "$sha"
        printf 'binary_sha256=%s\n' "$bin_sha"
        printf 'attempt=%s\n' "$attempt"
    } >"$tmp_stamp" || {
        rm -f "$tmp_bin" "$tmp_stamp"
        echo "INSTALL_FAILURE: could not write the stamp for $name" >&2
        return 8
    }
    if ! mv -f "$tmp_bin" "$ANALYZERS_BIN/$binary"; then
        rm -f "$tmp_stamp"
        echo "INSTALL_FAILURE: could not install $binary" >&2
        return 8
    fi
    if ! mv -f "$tmp_stamp" "$stamp"; then
        echo "INSTALL_FAILURE: could not activate the stamp for $name" >&2
        return 8
    fi
    if ! rm -f "$marker"; then
        echo "WARNING: could not remove $marker; run.sh will report SETUP_FAILED until it is removed" >&2
    fi
    if ! rm -f "$invalid"; then
        echo "WARNING: could not remove $invalid (it is never read when the stamp is valid)" >&2
    fi
    echo "READY: $name $version [$sha]"
    return 0
}

while IFS=$'\t' read -r name url sha binary package status required license; do
    [[ -n "$name" ]] || continue
    if [[ -n "$only" && "$name" != "$only" ]]; then
        continue
    fi
    if [[ "$status" == "unsupported" ]]; then
        echo "UNSUPPORTED: $name ($url) has no usable CLI/contract at the pinned revision; nothing to set up"
        continue
    fi
    attempt="$(new_attempt_id)"
    if setup_one "$name" "$url" "$sha" "$binary" "$package" "$license" "$attempt"; then
        :
    else
        code=$?
        if [[ "$code" == 10 ]]; then
            echo "FAILED: $name could not be started (exit 10); previous artifact is unchanged and still valid" >&2
        else
            if ! write_failed_marker "$name" "$binary" "$sha" "$code" "$attempt"; then
                echo "INSTALL_FAILURE: could not record the failed state for $name; the previous stamp was already deactivated" >&2
                code=8
            fi
            echo "FAILED: $name (exit $code); previous artifact retained but invalid; continuing with the remaining tools" >&2
        fi
        if [[ "$failure_code" == 0 ]]; then
            failure_code=$code
        fi
    fi
done <<<"$entries"

exit "$failure_code"
