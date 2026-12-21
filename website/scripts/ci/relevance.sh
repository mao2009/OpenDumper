#!/usr/bin/env bash
# Classifies changed files for the Website workflow (Issue #49, CR-01).
#
# "Website" is an aggregate, required status check, so the workflow must start
# for every pull request. This script decides whether the full verification
# chain has to run. Detection errors are never treated as "skip": they are
# reported as relevant so the safe, expensive path runs instead of silently
# hiding a change.
#
# Usage:
#   relevance.sh classify [--from-file FILE]   # file list from FILE or stdin
#   relevance.sh detect EVENT BASE_SHA HEAD_SHA
#
# `classify` prints exactly one word: true or false.
# `detect` prints GITHUB_OUTPUT lines: relevant=<true|false> and reason=<text>.

set -uo pipefail

# Paths whose change can affect the website build or its references.
RELEVANT_PATHS=(
  'website/*'
  'crates/*'
  'docs/*'
  'Cargo.toml'
  'Cargo.lock'
  'rust-toolchain.toml'
  'CHANGELOG.md'
  'README.md'
  'LICENSE'
  '.github/workflows/website.yml'
  '.github/workflows/pages.yml'
)

is_relevant_path() {
  local file=$1 pattern
  for pattern in "${RELEVANT_PATHS[@]}"; do
    # Unquoted $pattern is an intentional glob match inside [[ ]].
    if [[ $file == $pattern ]]; then
      return 0
    fi
  done
  return 1
}

classify() {
  local source=/dev/stdin file
  if [ "${1:-}" = "--from-file" ]; then
    source=${2:-}
    if [ -z "$source" ] || [ ! -r "$source" ]; then
      echo "relevance.sh: cannot read file list '${source}'" >&2
      return 2
    fi
  fi

  local relevant=false
  while IFS= read -r file || [ -n "$file" ]; do
    [ -z "$file" ] && continue
    if is_relevant_path "$file"; then
      relevant=true
    fi
  done < "$source"
  printf '%s\n' "$relevant"
}

all_zero() {
  [[ ${1:-} =~ ^0+$ ]]
}

# Prints a one-line reason and returns non-zero when the refs cannot be used.
validate_refs() {
  local event=$1 base=$2 head=$3
  if [ -z "$base" ] || all_zero "$base"; then
    echo "base SHA is missing or all-zero (${event:-unknown event})"
    return 1
  fi
  if [ -z "$head" ] || all_zero "$head"; then
    echo "head SHA is missing or all-zero (${event:-unknown event})"
    return 1
  fi
  if ! git cat-file -e "${base}^{commit}" 2>/dev/null; then
    echo "base SHA ${base} is not available in this checkout"
    return 1
  fi
  if ! git cat-file -e "${head}^{commit}" 2>/dev/null; then
    echo "head SHA ${head} is not available in this checkout"
    return 1
  fi
  return 0
}

detect() {
  local event=${1:-} base=${2:-} head=${3:-}
  local reason files relevant

  if [ "$event" = workflow_dispatch ]; then
    printf 'relevant=true\nreason=workflow_dispatch always runs full verification\n'
    return 0
  fi

  if ! reason=$(validate_refs "$event" "$base" "$head"); then
    printf 'relevant=true\nreason=%s\n' "$reason"
    return 0
  fi

  if ! files=$(git diff --name-only --no-renames "$base" "$head" 2>/dev/null); then
    printf 'relevant=true\nreason=git diff %s..%s failed\n' "$base" "$head"
    return 0
  fi

  if ! relevant=$(printf '%s\n' "$files" | classify); then
    printf 'relevant=true\nreason=file classification failed\n'
    return 0
  fi

  printf 'relevant=%s\n' "$relevant"
  if [ "$relevant" = true ]; then
    printf 'reason=changed files include website inputs\n'
  else
    printf 'reason=no changed file is a website input\n'
  fi
}

case "${1:-}" in
  classify)
    shift
    classify "$@"
    ;;
  detect)
    shift
    detect "$@"
    ;;
  *)
    echo "usage: relevance.sh classify [--from-file FILE] | detect EVENT BASE_SHA HEAD_SHA" >&2
    exit 2
    ;;
esac
