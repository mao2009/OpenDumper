#!/usr/bin/env bash
# Tests for the Website workflow decision scripts (Issue #49, CR-01).
#
# Usage: bash website/scripts/ci/test.sh
# Exits non-zero when any case fails.

set -uo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
passed=0
failed=0
failures=()

record_pass() {
  passed=$((passed + 1))
  printf 'ok   - %s\n' "$1"
}

record_fail() {
  failed=$((failed + 1))
  failures+=("$1")
  printf 'FAIL - %s\n' "$1"
  printf '       expected: %s\n' "$2"
  printf '       actual:   %s\n' "$3"
}

assert_eq() {
  local description=$1 expected=$2 actual=$3
  if [ "$expected" = "$actual" ]; then
    record_pass "$description"
  else
    record_fail "$description" "$expected" "$actual"
  fi
}

assert_contains() {
  local description=$1 expected=$2 actual=$3
  case "$actual" in
    *"$expected"*) record_pass "$description" ;;
    *) record_fail "$description" "contains '$expected'" "$actual" ;;
  esac
}

classify() {
  printf '%s\n' "$@" | bash "$here/relevance.sh" classify
}

classify_empty() {
  : | bash "$here/relevance.sh" classify
}

aggregate_status() {
  bash "$here/aggregate.sh" "$@" >/dev/null 2>&1
  printf '%s\n' "$?"
}

# --- relevance: relevant inputs ---------------------------------------------
assert_eq "website page is relevant" true "$(classify website/src/content/docs/index.md)"
assert_eq "Rust CLI source is relevant" true "$(classify crates/opendumper-cli/src/main.rs)"
assert_eq "docs/mcp.md is relevant" true "$(classify docs/mcp.md)"
assert_eq "CHANGELOG is relevant" true "$(classify CHANGELOG.md)"
assert_eq "Cargo.toml is relevant" true "$(classify Cargo.toml)"
assert_eq "Cargo.lock is relevant" true "$(classify Cargo.lock)"
assert_eq "rust-toolchain.toml is relevant" true "$(classify rust-toolchain.toml)"
assert_eq "README is relevant" true "$(classify README.md)"
assert_eq "LICENSE is relevant" true "$(classify LICENSE)"
assert_eq "website workflow is relevant" true "$(classify .github/workflows/website.yml)"
assert_eq "pages workflow is relevant" true "$(classify .github/workflows/pages.yml)"

# --- relevance: unrelated inputs --------------------------------------------
assert_eq "tools/ is not relevant" false "$(classify tools/analyzers/run.sh)"
assert_eq "knowledge/ is not relevant" false "$(classify knowledge/decisions/x.md)"
assert_eq "quality-scope.toml is not relevant" false "$(classify quality-scope.toml)"
assert_eq "ci workflow is not relevant" false "$(classify .github/workflows/ci.yml)"
assert_eq "analyzers workflow is not relevant" false "$(classify .github/workflows/analyzers.yml)"

# --- relevance: list shapes -------------------------------------------------
assert_eq "empty list is not relevant" false "$(classify_empty)"
assert_eq "blank lines are ignored" false "$(printf '\n\n' | bash "$here/relevance.sh" classify)"
assert_eq "mixed list is relevant" true "$(classify tools/analyzers/run.sh website/package.json)"
assert_eq "mixed list is relevant regardless of order" true \
  "$(classify knowledge/x.md Cargo.toml quality-scope.toml)"
assert_eq "NUL-delimited list is relevant" true \
  "$(printf 'website/package.json\0tools/run.sh\0' | bash "$here/relevance.sh" classify --null)"

# --- relevance: detect ------------------------------------------------------
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
git -C "$tmp" init -q
git -C "$tmp" config user.name test
git -C "$tmp" config user.email test@example.com
git -C "$tmp" commit -q --allow-empty -m one
base=$(git -C "$tmp" rev-parse HEAD)
mkdir -p "$tmp/tools"
printf 'x\n' > "$tmp/tools/only-tool.txt"
git -C "$tmp" add -A
git -C "$tmp" commit -q -m two
unrelated_head=$(git -C "$tmp" rev-parse HEAD)
mkdir -p "$tmp/website"
printf 'x\n' > "$tmp/website/page.md"
git -C "$tmp" add -A
git -C "$tmp" commit -q -m three
related_head=$(git -C "$tmp" rev-parse HEAD)
mkdir -p "$tmp/website/public"
printf 'x\n' > "$tmp/website/public/日本語.png"
git -C "$tmp" add -A
git -C "$tmp" commit -q -m four
non_ascii_head=$(git -C "$tmp" rev-parse HEAD)

detect() {
  (cd "$tmp" && bash "$here/relevance.sh" detect "$@")
}

assert_contains "workflow_dispatch is always relevant" "relevant=true" \
  "$(detect workflow_dispatch '' '')"
assert_contains "all-zero base is relevant" "relevant=true" \
  "$(detect push 0000000000000000000000000000000000000000 "$related_head")"
assert_contains "missing head is relevant" "relevant=true" \
  "$(detect push "$base" '')"
assert_contains "unknown base SHA is relevant" "relevant=true" \
  "$(detect push deadbeefdeadbeefdeadbeefdeadbeefdeadbeef "$related_head")"
assert_contains "unknown head SHA is relevant" "relevant=true" \
  "$(detect push "$base" deadbeefdeadbeefdeadbeefdeadbeefdeadbeef)"
assert_contains "unrelated diff is not relevant" "relevant=false" \
  "$(detect pull_request "$base" "$unrelated_head")"
assert_contains "relevant diff is relevant" "relevant=true" \
  "$(detect pull_request "$base" "$related_head")"
assert_contains "non-ASCII filename diff is relevant" "relevant=true" \
  "$(detect pull_request "$related_head" "$non_ascii_head")"
assert_contains "failure reason is recorded" "reason=" \
  "$(detect push 0000000000000000000000000000000000000000 "$related_head")"

# --- aggregate: pass cases --------------------------------------------------
assert_eq "relevant + verify success passes" 0 "$(aggregate_status success true success)"
assert_eq "not relevant + verify skipped passes" 0 "$(aggregate_status success false skipped)"
assert_eq "not relevant + verify success passes" 0 "$(aggregate_status success false success)"

# --- aggregate: fail-closed cases -------------------------------------------
assert_eq "relevant + verify failure fails" 1 "$(aggregate_status success true failure)"
assert_eq "relevant + verify cancelled fails" 1 "$(aggregate_status success true cancelled)"
assert_eq "relevant + verify skipped fails" 1 "$(aggregate_status success true skipped)"
assert_eq "changes failure fails" 1 "$(aggregate_status failure true success)"
assert_eq "changes cancelled fails" 1 "$(aggregate_status cancelled true success)"
assert_eq "changes skipped fails" 1 "$(aggregate_status skipped true success)"
assert_eq "missing relevant output fails" 1 "$(aggregate_status success '' skipped)"
assert_eq "invalid relevant output fails" 1 "$(aggregate_status success maybe skipped)"
assert_eq "not relevant + verify failure fails" 1 "$(aggregate_status success false failure)"
assert_eq "not relevant + verify cancelled fails" 1 "$(aggregate_status success false cancelled)"

printf '\n%s passed, %s failed\n' "$passed" "$failed"
if [ "$failed" -ne 0 ]; then
  printf 'failed cases:\n'
  printf '  %s\n' "${failures[@]}"
  exit 1
fi
