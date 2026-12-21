#!/usr/bin/env bash
# Fail-closed decision for the aggregate "Website" check (Issue #49, CR-01).
#
# Usage:
#   aggregate.sh CHANGES_RESULT RELEVANT VERIFY_RESULT
#
# Arguments are the GitHub job results/outputs:
#   CHANGES_RESULT  needs.changes.result   (success, failure, cancelled, skipped)
#   RELEVANT        needs.changes.outputs.relevant (true, false or empty)
#   VERIFY_RESULT   needs.verify.result    (success, failure, cancelled, skipped)
#
# Exits 0 only when the run is trustworthy, 1 otherwise. A cancelled run, a
# failed detection job and a missing/invalid relevance output are never
# treated as success.

set -uo pipefail

changes_result=${1:-}
relevant=${2:-}
verify_result=${3:-}

fail() {
  printf 'FAIL: %s\n' "$*"
  exit 1
}

case "$changes_result" in
  success) ;;
  *)
    fail "the changes job result is '${changes_result:-<empty>}', not success"
    ;;
esac

case "$relevant" in
  true | false) ;;
  *)
    fail "the relevant output is '${relevant:-<empty>}', expected exactly true or false"
    ;;
esac

if [ "$relevant" = true ]; then
  case "$verify_result" in
    success) ;;
    *)
      fail "changes are relevant but the verify job result is '${verify_result:-<empty>}', not success"
      ;;
  esac
  echo "PASS: relevant changes were verified successfully"
else
  case "$verify_result" in
    skipped | success) ;;
    *)
      fail "changes are not relevant but the verify job result is '${verify_result:-<empty>}'"
      ;;
  esac
  echo "PASS: no website-relevant changes; full verification was skipped"
fi
