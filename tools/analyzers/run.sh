#!/usr/bin/env bash
# Run the pinned development analyzers against this repository.
#
# Usage:
#   tools/analyzers/run.sh --all [--format json|human] [--strict] [--base REF]
#   tools/analyzers/run.sh --base-unavailable REASON --all
#   tools/analyzers/run.sh architecture-analyzer-rs [documentation-analyzer-rs ...]
#   tools/analyzers/run.sh --versions
#   tools/analyzers/run.sh --list
#
# Reports are written to target/analyzer-reports/ (override with --report-dir).
# Statuses: PASS, PASS_WORKTREE_ONLY, VIOLATION, INCOMPLETE_SCOPE, ERROR,
# SETUP_REQUIRED, SETUP_FAILED, INTEGRITY_FAILURE, TOOL_FAILURE, UNSUPPORTED,
# UNSUPPORTED_ADAPTER, NO_TARGET, APPROVAL_REQUIRED.
# Exit codes: 0 all PASS/PASS_WORKTREE_ONLY, 1 violation, 2 configuration/analysis
# error, 3 setup/tool failure, 4 unsupported/no target. INCOMPLETE_SCOPE follows
# the raw tool exit class (1 violation, 2 error).
set -euo pipefail

# shellcheck source=tools/analyzers/lib.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib.sh"

format="human"
strict=0
base=""
base_unavailable=""
report_dir="$REPO_ROOT/target/analyzer-reports"
selected=()
do_all=0
mode="run"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --all) do_all=1; shift ;;
        --format)
            format="${2:-}"
            if [[ "$format" != json && "$format" != human ]]; then
                echo "CONFIG_ERROR: --format must be json or human" >&2
                exit 2
            fi
            shift 2
            ;;
        --strict) strict=1; shift ;;
        --base)
            base="${2:-}"
            if [[ -z "$base" ]]; then
                echo "CONFIG_ERROR: --base needs a git ref" >&2
                exit 2
            fi
            if [[ -n "$base_unavailable" ]]; then
                echo "CONFIG_ERROR: --base and --base-unavailable are mutually exclusive" >&2
                exit 2
            fi
            shift 2
            ;;
        --base-unavailable)
            base_unavailable="${2:-}"
            if [[ -z "$base_unavailable" ]]; then
                echo "CONFIG_ERROR: --base-unavailable needs a reason" >&2
                exit 2
            fi
            if [[ -n "$base" ]]; then
                echo "CONFIG_ERROR: --base and --base-unavailable are mutually exclusive" >&2
                exit 2
            fi
            shift 2
            ;;
        --report-dir)
            report_dir="${2:-}"
            if [[ -z "$report_dir" ]]; then
                echo "CONFIG_ERROR: --report-dir needs a path" >&2
                exit 2
            fi
            shift 2
            ;;
        --versions) mode="versions"; shift ;;
        --list) mode="list"; shift ;;
        -h | --help)
            sed -n '2,14p' "$0"
            exit 0
            ;;
        -*)
            echo "CONFIG_ERROR: unknown option '$1'" >&2
            exit 2
            ;;
        *)
            selected+=("$1")
            shift
            ;;
    esac
done

entries="$(lock_entries)" || exit $?

if [[ "$mode" == "list" ]]; then
    printf '%-30s %-44s %-10s %-8s %s\n' NAME PINNED_SHA STATUS REQUIRED LICENSE
    while IFS=$'\t' read -r name url sha binary package status required license; do
        [[ -n "$name" ]] || continue
        printf '%-30s %-44s %-10s %-8s %s\n' "$name" "$sha" "$status" "$required" "$license"
    done <<<"$entries"
    exit 0
fi

if [[ "$mode" == "versions" ]]; then
    missing=0
    while IFS=$'\t' read -r name url sha binary package status required license; do
        [[ -n "$name" ]] || continue
        if [[ "$status" == "unsupported" ]]; then
            printf '%-30s pinned=%s %s\n' "$name" "$sha" "UNSUPPORTED"
            continue
        fi
        set +e
        state_line="$(verify_installed "$name" "$sha" "$binary" --with-version)"
        verify_code=$?
        set -e
        state="${state_line%% *}"
        detail=""
        if [[ "$state_line" == *" "* ]]; then detail="${state_line#* }"; fi
        printf '%-30s pinned=%s %s %s\n' "$name" "$sha" "$state" "$detail"
        if [[ "$verify_code" -ne 0 ]]; then
            missing=1
        fi
    done <<<"$entries"
    exit "$missing"
fi

if [[ ${#selected[@]} -gt 0 ]]; then
    for selected_name in "${selected[@]}"; do
        if [[ -z "$selected_name" ]]; then
            echo "CONFIG_ERROR: empty tool name (see --list)" >&2
            exit 2
        fi
        if ! find_lock_entry "$selected_name" >/dev/null; then
            echo "CONFIG_ERROR: unknown tool '$selected_name' (see --list)" >&2
            exit 2
        fi
    done
fi

if [[ "$do_all" == 0 && ${#selected[@]} -eq 0 ]]; then
    echo "CONFIG_ERROR: select --all or one or more tool names (see --list)" >&2
    exit 2
fi

# Resolve the trusted base once, before any analyzer runs. A git failure is a
# configuration error, never "contract absent".
base_state="not_requested"
trusted_contract=""
base_sha=""
checked_out_sha="$(git -C "$REPO_ROOT" rev-parse HEAD)"
run_tmp=""
cleanup_run_tmp() {
    if [[ -n "$run_tmp" ]]; then
        rm -rf "$run_tmp"
    fi
}
trap cleanup_run_tmp EXIT

if [[ -n "$base" ]]; then
    if [[ "$base" == -* ]]; then
        echo "CONFIG_ERROR: --base must not start with '-'" >&2
        exit 2
    fi
    if ! base_sha="$(git -C "$REPO_ROOT" rev-parse --verify --quiet --end-of-options "$base^{commit}")"; then
        echo "CONFIG_ERROR: --base '$base' is not a resolvable commit (was it fetched?)" >&2
        exit 2
    fi
    if [[ "$base_sha" =~ ^0+$ ]]; then
        echo "CONFIG_ERROR: --base '$base' resolves to the null SHA; pass --base-unavailable instead" >&2
        exit 2
    fi
    base="$base_sha"
    if ! contract_state="$(base_contract_state "$REPO_ROOT" "$base" documentation.contract.json)"; then
        echo "CONFIG_ERROR: git failed while reading documentation.contract.json at base '$base'" >&2
        exit 2
    fi
    case "$contract_state" in
        present)
            mkdir -p "$ANALYZERS_WORK" || { echo "CONFIG_ERROR: cannot create $ANALYZERS_WORK" >&2; exit 2; }
            if ! run_tmp="$(mktemp -d "$ANALYZERS_WORK/run.XXXXXX")"; then
                echo "CONFIG_ERROR: cannot create a temporary directory under $ANALYZERS_WORK" >&2
                exit 2
            fi
            trusted_contract="$run_tmp/trusted-documentation.contract.json"
            if ! extract_base_contract "$REPO_ROOT" "$base" documentation.contract.json "$trusted_contract"; then
                echo "CONFIG_ERROR: could not extract the trusted documentation contract at '$base'" >&2
                exit 2
            fi
            base_state="present"
            ;;
        absent) base_state="absent" ;;
        *)
            echo "CONFIG_ERROR: unexpected base contract state '$contract_state'" >&2
            exit 2
            ;;
    esac
elif [[ -n "$base_unavailable" ]]; then
    base_state="unavailable"
fi

summary="$report_dir/summary.tsv"
if ! mkdir -p "$report_dir" 2>/dev/null || ! : >"$summary" 2>/dev/null; then
    echo "CONFIG_ERROR: report directory '$report_dir' is not writable" >&2
    exit 2
fi
json_summary="$report_dir/summary.json"
json_items=()

infra_failure=0
error_failure=0
violation=0
missing=0

is_selected() {
    local wanted="$1" item
    if [[ "$do_all" == 1 ]]; then
        return 0
    fi
    for item in "${selected[@]}"; do
        if [[ "$item" == "$wanted" ]]; then
            return 0
        fi
    done
    return 1
}

run_analyzer() {
    local name="$1" binary="$2" out="$3" err="$4" args
    case "$name" in
        architecture-analyzer-rs)
            args=(check --manifest-path "$REPO_ROOT/Cargo.toml" --contract "$REPO_ROOT/architecture.contract.json" --format "$format")
            if [[ "$strict" == 1 ]]; then args+=(--strict); fi
            "$binary" "${args[@]}" >"$out" 2>"$err"
            ;;
        documentation-analyzer-rs)
            # --format json uses the verification-coverage envelope; the text
            # format stays for human output. Classification never greps it.
            # The base-contract lookup resolves the contract path against the
            # git worktree, so run from the repository root with a relative
            # contract path; an absolute path makes an existing base contract
            # look absent.
            if [[ "$format" == "json" ]]; then
                args=(check --root "$REPO_ROOT" --contract documentation.contract.json --format json-report)
            else
                args=(check --root "$REPO_ROOT" --contract documentation.contract.json --format text)
            fi
            if [[ "$strict" == 1 ]]; then args+=(--strict); fi
            # Always name the resolved base when there is one, so a first
            # introduction is explicit. The trusted contract is only passed
            # when the base actually has a contract, and it is extracted from
            # that same resolved SHA (never the candidate contract).
            if [[ -n "$base_sha" ]]; then
                args+=(--base "$base_sha")
            fi
            if [[ "$base_state" == "present" ]]; then
                args+=(--trusted-contract "$trusted_contract")
            fi
            ( cd "$REPO_ROOT" && "$binary" "${args[@]}" ) >"$out" 2>"$err"
            ;;
        knowledge-base-rs)
            # The JSON report is the machine contract (outcome, error_kinds).
            # It is always requested so the wrapper never parses text.
            args=(--kb "$REPO_ROOT" validate --format json)
            if [[ "$strict" == 1 ]]; then args+=(--strict); fi
            "$binary" "${args[@]}" >"$out" 2>"$err"
            ;;
        quality-scope-analyzer-rs)
            # Scope/budget check of this branch against the resolved base.
            # The JSON report is the machine contract (summary.state/exit_code).
            args=(--contract "$REPO_ROOT/quality-scope.toml" --format "$format" check)
            if [[ "$strict" == 1 ]]; then
                echo "CONFIG_ERROR: quality-scope-analyzer-rs has no --strict option" >&2
                return 2
            fi
            args+=(--base "$base_sha" --head "$(git -C "$REPO_ROOT" rev-parse HEAD)")
            "$binary" "${args[@]}" >"$out" 2>"$err"
            ;;
        *)
            echo "CONFIG_ERROR: no command mapping for $name" >&2
            return 2
            ;;
    esac
}

# --- Result classification ---------------------------------------------------
# The analyzers publish machine-readable outcomes. Each classifier fills the
# record globals below. An unparsable, truncated or unknown result is always a
# non-PASS status; the wrapper never greps human text to decide.
reset_record() {
    outcome="-"
    scope="-"
    targets="-"
    handled="-"
    unhandled="-"
    diagnostics="-"
    unresolved="-"
    reason="-"
}

classify_error() {
    status="ERROR"
    kind="error"
    reason="$1"
}

classify_tool_failure() {
    status="TOOL_FAILURE"
    kind="infra"
    reason="$1"
}

# Escape a value for a JSON string literal without any external tool. The
# analyzer-published fields are enum-like, but a malformed upstream value must
# never be able to corrupt summary.json.
json_escape() {
    local s="$1" out="" ch i
    for ((i = 0; i < ${#s}; i++)); do
        ch="${s:i:1}"
        case "$ch" in
            '\\') out+='\\' ;;
            '"') out+='\"' ;;
            $'\n') out+='\n' ;;
            $'\r') out+='\r' ;;
            $'\t') out+='\t' ;;
            $'\b') out+='\b' ;;
            $'\f') out+='\f' ;;
            *)
                if [[ "$ch" < $'\x20' ]]; then
                    printf -v ch '\\u%04x' "'$ch"
                fi
                out+="$ch"
                ;;
        esac
    done
    printf '%s' "$out"
}

json_string_or_null() {
    local encoded
    if [[ "$1" == "-" ]]; then
        printf 'null'
        return
    fi
    if command -v python3 >/dev/null 2>&1 \
        && encoded="$(python3 -c 'import json,sys; print(json.dumps(sys.argv[1]))' "$1" 2>/dev/null)"; then
        printf '%s' "$encoded"
    else
        printf '"%s"' "$(json_escape "$1")"
    fi
}

# Keep TSV one row per record even if an upstream value contains a tab or a
# newline: control characters are written as visible backslash escapes.
tsv_escape() {
    local s="$1"
    s="${s//\\/\\\\}"
    s="${s//$'\t'/\\t}"
    s="${s//$'\n'/\\n}"
    s="${s//$'\r'/\\r}"
    printf '%s' "$s"
}

json_number_or_null() {
    if [[ "$1" =~ ^[0-9]+$ ]]; then
        printf '%s' "$1"
    else
        printf 'null'
    fi
}

# Append one row to summary.tsv and one object to summary.json. The first four
# TSV fields keep their historical order (tool, sha, status, exit); the new
# columns are additive. Unavailable values are '-' in TSV and null in JSON.
append_record() {
    local record_exit="$1"
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
        "$(tsv_escape "$name")" "$(tsv_escape "$sha")" "$(tsv_escape "$status")" \
        "$(tsv_escape "$record_exit")" "$(tsv_escape "$outcome")" \
        "$(tsv_escape "$scope")" "$(tsv_escape "$targets")" \
        "$(tsv_escape "$handled")" "$(tsv_escape "$unhandled")" \
        "$(tsv_escape "$diagnostics")" "$(tsv_escape "$unresolved")" \
        "$(tsv_escape "$reason")" >>"$summary"
    json_items+=("{\"tool\":$(json_string_or_null "$name"),\"sha\":$(json_string_or_null "$sha"),\"status\":$(json_string_or_null "$status"),\"exit\":$(json_number_or_null "$record_exit"),\"outcome\":$(json_string_or_null "$outcome"),\"scope\":$(json_string_or_null "$scope"),\"targets\":$(json_number_or_null "$targets"),\"handled\":$(json_number_or_null "$handled"),\"unhandled\":$(json_number_or_null "$unhandled"),\"diagnostics\":$(json_number_or_null "$diagnostics"),\"unresolved\":$(json_number_or_null "$unresolved"),\"reason\":$(json_string_or_null "$reason")}")
}

# documentation-analyzer-rs --format json-report: verification envelope.
# A full PASS needs a complete, consistent envelope: supported schemaVersion,
# known string outcome, a checks array with executed/passing worktree,
# base-diff and trusted-contract entries, no required check unexecuted or
# failed, a resolved base matching the wrapper's base, contractAtBase present,
# and a caller-supplied trusted contract path.
classify_documentation_json() {
    local code="$1" out="$2" value check_reason="" expected_exit=""
    local rows="" cid cstate cresult creq creason
    local wt_state="" wt_result="" wt_required="" bd_state="" bd_result="" bd_required=""
    local tc_state="" tc_result="" tc_required="" resolved="" contract_at_base=""
    local trusted_source="" trusted_path=""
    if ! command -v python3 >/dev/null 2>&1; then
        classify_error python3-unavailable
        return
    fi
    if ! value="$(json_extract "$out" typed-value schemaVersion)"; then
        classify_error invalid-json
        return
    fi
    if [[ "$value" != "integer:1" ]]; then
        classify_error unsupported-schema
        return
    fi
    if ! value="$(json_extract "$out" typed-value verification.outcome)"; then
        classify_error invalid-json
        return
    fi
    if [[ "$value" != string:* ]]; then
        classify_error invalid-outcome-type
        return
    fi
    outcome="${value#string:}"
    case "$outcome" in
        pass | worktree-only) expected_exit=0 ;;
        fail) expected_exit=1 ;;
        error) expected_exit=2 ;;
        *) classify_error unknown-outcome; return ;;
    esac
    if [[ "$code" -ne "$expected_exit" ]]; then
        classify_error inconsistent-exit
        return
    fi
    if ! rows="$(json_extract "$out" rows verification.checks id,state,result,required,reason)"; then
        classify_error invalid-checks
        return
    fi
    while IFS=$'\t' read -r cid cstate cresult creq creason; do
        [[ -n "$cid" ]] || continue
        case "$cstate" in executed | skipped | not-applicable | error) ;; *) classify_error invalid-check-state; return ;; esac
        case "$cresult" in pass | fail | not-evaluated) ;; *) classify_error invalid-check-result; return ;; esac
        case "$creq" in true | false) ;; *) classify_error invalid-check-required; return ;; esac
        case "$cid" in
            worktree) wt_state="$cstate"; wt_result="$cresult"; wt_required="$creq" ;;
            base-diff) bd_state="$cstate"; bd_result="$cresult"; bd_required="$creq" ;;
            trusted-contract) tc_state="$cstate"; tc_result="$cresult"; tc_required="$creq" ;;
        esac
        if [[ -z "$check_reason" && "$cstate" != "executed" && -n "$creason" && "$creason" != "null" ]]; then
            check_reason="$creason"
        fi
    done <<<"$rows"
    if value="$(json_extract "$out" typed-value verification.base.resolvedSha)"; then
        case "$value" in string:*) resolved="${value#string:}" ;; esac
    fi
    if value="$(json_extract "$out" typed-value verification.base.contractAtBase)"; then
        case "$value" in string:*) contract_at_base="${value#string:}" ;; esac
    fi
    if value="$(json_extract "$out" typed-value verification.trustedContract.source)"; then
        case "$value" in string:*) trusted_source="${value#string:}" ;; esac
    fi
    if value="$(json_extract "$out" typed-value verification.trustedContract.path)"; then
        case "$value" in
            null) trusted_path="" ;;
            string:*) trusted_path="${value#string:}" ;;
            *) trusted_path="__invalid__" ;;
        esac
    fi
    scope="base-contract:${contract_at_base:-unknown}"

    case "$outcome" in
        pass)
            # A complete PASS is never inferred from outcome+exit alone.
            if [[ "$base_state" != "present" ]]; then
                classify_error base-state-mismatch
            elif [[ -z "$base_sha" || "$resolved" != "$base_sha" ]]; then
                classify_error base-sha-mismatch
            elif [[ "$contract_at_base" != "present" ]]; then
                classify_error base-contract-missing
            elif [[ "$trusted_source" != "caller-supplied" || -z "$trusted_path" || "$trusted_path" == "__invalid__" ]]; then
                classify_error trusted-contract-unverified
            elif [[ -z "$wt_state" || -z "$bd_state" || -z "$tc_state" ]]; then
                classify_error missing-check
            elif [[ "$wt_state" != "executed" || "$wt_result" != "pass" \
                || "$bd_state" != "executed" || "$bd_result" != "pass" \
                || "$tc_state" != "executed" || "$tc_result" != "pass" ]]; then
                classify_error required-check-not-passed
            elif [[ "$wt_required" == "true" && ("$wt_state" != "executed" || "$wt_result" != "pass") ]] \
                || [[ "$bd_required" == "true" && ("$bd_state" != "executed" || "$bd_result" != "pass") ]] \
                || [[ "$tc_required" == "true" && ("$tc_state" != "executed" || "$tc_result" != "pass") ]]; then
                classify_error required-check-not-passed
            else
                status="PASS"; kind="pass"
            fi
            ;;
        worktree-only)
            # The trusted comparison is incomplete by definition. With a
            # contract at base the wrapper always supplies it, so a
            # worktree-only result then contradicts the wrapper's state.
            # The worktree check itself must have run and passed: an empty or
            # incomplete checks array is not a successful worktree-only run.
            if [[ "$base_state" == "present" ]]; then
                classify_error base-state-mismatch
            elif [[ "$wt_state" != "executed" || "$wt_result" != "pass" ]]; then
                classify_error incomplete-worktree
            else
                status="PASS_WORKTREE_ONLY"; kind="pass"
            fi
            ;;
        fail) status="VIOLATION"; kind="violation" ;;
        error) status="ERROR"; kind="error" ;;
    esac

    if [[ "$status" != "ERROR" && -n "$check_reason" ]]; then
        reason="$check_reason"
    fi
    if [[ "$base_state" == "unavailable" ]]; then
        reason="base-unavailable"
    fi
}

# knowledge-base-rs validate --format json: report or exit-2 error envelope.
# PASS is only accepted for exit 0 + string outcome `passed` + boolean true
# `passed` + empty/absent error_kinds + a valid diagnostics array.
classify_knowledge_json() {
    local code="$1" out="$2" value error_kinds_len=0
    if ! command -v python3 >/dev/null 2>&1; then
        classify_error python3-unavailable
        return
    fi
    if ! value="$(json_extract "$out" typed-value outcome)"; then
        classify_error invalid-json
        return
    fi
    if [[ "$value" != string:* ]]; then
        classify_error invalid-outcome-type
        return
    fi
    outcome="${value#string:}"
    case "$outcome" in
        passed | knowledge_violation | error) ;;
        *) classify_error unknown-outcome; return ;;
    esac
    if ! diagnostics="$(json_extract "$out" length diagnostics)"; then
        # The exit-2 error envelope carries error.kind, not a diagnostics array.
        if [[ "$code" -eq 2 ]]; then
            diagnostics="-"
        else
            classify_error invalid-diagnostics
            return
        fi
    fi
    if ! error_kinds_len="$(json_extract "$out" optional-length error_kinds)"; then
        classify_error invalid-error-kinds
        return
    fi
    if [[ "$error_kinds_len" -gt 0 ]]; then
        reason="$(json_extract "$out" join-values error_kinds 2>/dev/null || printf 'error-kinds')"
    fi
    case "$code:$outcome" in
        0:passed)
            if ! value="$(json_extract "$out" typed-value passed)" || [[ "$value" != "boolean:true" ]]; then
                classify_error inconsistent-outcome
            elif [[ "$error_kinds_len" -ne 0 ]]; then
                # An unverifiable report is never a plain success.
                classify_error inconsistent-outcome
            else
                status="PASS"; kind="pass"
            fi
            ;;
        1:knowledge_violation)
            if [[ "$error_kinds_len" -ne 0 ]]; then
                # Mixed I/O + violation must be reported as unverifiable by
                # the analyzer; a plain violation outcome contradicts it.
                classify_error inconsistent-outcome
            else
                status="VIOLATION"; kind="violation"
            fi
            ;;
        # Unverifiable (I/O and friends), not a knowledge violation. The raw
        # exit class (1) still decides the aggregate exit.
        1:error) status="INCOMPLETE_SCOPE"; kind="violation" ;;
        2:error)
            status="ERROR"; kind="error"
            if ! value="$(json_extract "$out" typed-value error.kind)"; then
                value="$(json_extract "$out" typed-value error_kind)" || value="null"
            fi
            case "$value" in
                string:*) reason="${value#string:}" ;;
                null) reason="-" ;;
                *) reason="invalid-error-kind" ;;
            esac
            ;;
        *) classify_error unexpected-exit-outcome ;;
    esac
}

# quality-scope-analyzer-rs check --format json: summary.state/exit_code.
# A PASS requires exit 0 and a consistent reported state. Approval-required
# outcomes are never rewritten to PASS or to a plain scope violation.
classify_quality_json() {
    local code="$1" out="$2" value state reported diagnostics_count
    if ! command -v python3 >/dev/null 2>&1; then
        classify_error python3-unavailable
        return
    fi
    if [[ "$code" -gt 3 ]]; then
        classify_tool_failure unexpected-exit
        return
    fi
    if ! value="$(json_extract "$out" typed-value summary.state)"; then
        classify_error invalid-json
        return
    fi
    if [[ "$value" != string:* ]]; then
        classify_error invalid-outcome-type
        return
    fi
    state="${value#string:}"
    outcome="$state"
    if ! value="$(json_extract "$out" typed-value summary.exit_code)"; then
        classify_error invalid-json
        return
    fi
    if [[ ! "$value" =~ ^integer:(-?[0-9]+)$ ]]; then
        classify_error invalid-exit-code
        return
    fi
    reported="${BASH_REMATCH[1]}"
    if [[ "$reported" != "$code" ]]; then
        classify_error inconsistent-exit
        return
    fi
    if diagnostics_count="$(json_extract "$out" value summary.counts.errors 2>/dev/null)"; then
        diagnostics="$diagnostics_count"
    fi
    if ! value="$(json_extract "$out" typed-value head.resolved 2>/dev/null)"; then
        classify_error head-sha-missing
        return
    fi
    if [[ "$value" != string:* ]]; then
        classify_error head-sha-missing
        return
    fi
    local resolved_head="${value#string:}"
    if [[ ! "$resolved_head" =~ ^[0-9a-f]{40}$ ]]; then
        classify_error invalid-head-sha
        return
    fi
    if [[ "$resolved_head" != "$checked_out_sha" ]]; then
        classify_error head-sha-mismatch
        return
    fi
    scope="head:$resolved_head"
    case "$state" in
        PASS)
            if [[ "$code" -eq 0 ]]; then status="PASS"; kind="pass"; else classify_error inconsistent-exit; fi
            ;;
        CONVERGENCE_ELIGIBLE | APPROVAL_SATISFIED)
            if [[ "$code" -eq 0 ]]; then status="PASS"; kind="pass"; else classify_error inconsistent-exit; fi
            ;;
        SCOPE_VIOLATION | EVIDENCE_MISSING | EVIDENCE_STALE | ACCEPTANCE_FAILED)
            status="VIOLATION"; kind="violation"
            ;;
        APPROVAL_REQUIRED | APPROVAL_STALE)
            status="APPROVAL_REQUIRED"; kind="violation"
            ;;
        INVALID_INPUT)
            status="ERROR"; kind="error"
            ;;
        *) classify_error unknown-outcome ;;
    esac
}

# architecture-analyzer-rs has no outcome field: keep the exit-code mapping and
# only parse the JSON array for counts/validity.
classify_architecture() {
    local code="$1" out="$2"
    case "$code" in
        0) status="PASS"; kind="pass" ;;
        1) status="VIOLATION"; kind="violation" ;;
        2) status="ERROR"; kind="error" ;;
        *) status="TOOL_FAILURE"; kind="infra" ;;
    esac
    [[ "$format" == "json" ]] || return 0
    if ! command -v python3 >/dev/null 2>&1; then
        if [[ "$code" -eq 0 ]]; then classify_error python3-unavailable; fi
        return
    fi
    if diagnostics="$(json_extract "$out" length "")"; then
        unresolved="$(json_extract "$out" count-where "" precision UNRESOLVED)" || unresolved="-"
    else
        diagnostics="-"
        # Exit 0 with unparseable JSON must not be trusted as PASS.
        if [[ "$code" -eq 0 ]]; then classify_error invalid-json; fi
        return
    fi
    if [[ "$code" -eq 0 ]]; then
        local baseline_code=0
        python3 "$REPO_ROOT/tools/analyzers/architecture_baseline.py" \
            --report "$out" \
            --baseline "$REPO_ROOT/tools/analyzers/architecture-baseline.json" \
            >"$out.baseline" 2>&1 || baseline_code=$?
        case "$baseline_code" in
            0) ;;
            1)
                status="INCOMPLETE_SCOPE"
                kind="violation"
                reason="new-unresolved-architecture-diagnostics"
                ;;
            *)
                status="ERROR"
                kind="error"
                reason="architecture-baseline-error"
                ;;
        esac
    fi
}

matched=0
while IFS=$'\t' read -r name url sha binary package status required license; do
    [[ -n "$name" ]] || continue
    is_selected "$name" || continue
    matched=$((matched + 1))

    out="$report_dir/$name.out"
    err="$report_dir/$name.err"
    if [[ "$status" == "unsupported" ]]; then
        echo "UNSUPPORTED: no usable CLI/contract at pinned revision $sha" >"$out"
        : >"$err"
        reset_record
        status="UNSUPPORTED"
        append_record "-"
        missing=1
        continue
    fi

    set +e
    verify_line="$(verify_installed "$name" "$sha" "$binary")"
    code_verify=$?
    set -e
    verify_state="${verify_line%% *}"
    verify_detail=""
    if [[ "$verify_line" == *" "* ]]; then verify_detail="${verify_line#* }"; fi
    if [[ "$code_verify" -eq 0 ]]; then
        :
    else
        case "$verify_state" in
            SETUP_FAILED) status="SETUP_FAILED" ;;
            MISSING_STAMP | BINARY_MISSING | BINARY_NOT_EXECUTABLE | BINARY_NOT_REGULAR | STAMP_MISMATCH)
                status="SETUP_REQUIRED" ;;
            *) status="INTEGRITY_FAILURE" ;;
        esac
        {
            printf '%s: %s\n' "$status" "$verify_state"
            if [[ -n "$verify_detail" ]]; then printf '%s\n' "$verify_detail"; fi
            printf 'Run tools/analyzers/setup.sh and retry.\n'
        } >"$out"
        : >"$err"
        reset_record
        append_record "-"
        infra_failure=1
        if [[ "$code_verify" == 2 ]]; then error_failure=1; fi
        echo "$name: $status ($verify_state)"
        continue
    fi

    if [[ "$name" == "quality-scope-analyzer-rs" && -z "$base_sha" ]]; then
        echo "NO_TARGET: quality-scope-analyzer-rs requires a resolved --base" >"$out"
        : >"$err"
        reset_record
        status="NO_TARGET"
        reason="base-required"
        append_record "-"
        missing=1
        echo "$name: $status ($reason)"
        continue
    fi

    set +e
    run_analyzer "$name" "$ANALYZERS_BIN/$binary" "$out" "$err"
    code=$?
    set -e

    reset_record
    kind="pass"
    case "$name" in
        architecture-analyzer-rs) classify_architecture "$code" "$out" ;;
        documentation-analyzer-rs)
            if [[ "$format" == "json" ]]; then
                classify_documentation_json "$code" "$out"
            else
                case "$code" in
                    0)
                        if [[ "$base_state" == "present" ]]; then
                            status="PASS"
                        else
                            status="PASS_WORKTREE_ONLY"
                            case "$base_state" in
                                absent) reason="contract-first-introduced" ;;
                                unavailable) reason="base-unavailable" ;;
                                *) reason="no-base-requested" ;;
                            esac
                        fi
                        ;;
                    1) status="VIOLATION"; kind="violation" ;;
                    2) status="ERROR"; kind="error" ;;
                    *) status="TOOL_FAILURE"; kind="infra" ;;
                esac
            fi
            ;;
        knowledge-base-rs) classify_knowledge_json "$code" "$out" ;;
        quality-scope-analyzer-rs) classify_quality_json "$code" "$out" ;;
        *)
            case "$code" in
                0) status="PASS" ;;
                1) status="VIOLATION"; kind="violation" ;;
                2) status="ERROR"; kind="error" ;;
                *) status="TOOL_FAILURE"; kind="infra" ;;
            esac
            ;;
    esac
    if [[ -n "$reason" && "$reason" != "-" ]]; then
        printf 'NOTE: %s\n' "$reason" >>"$err"
    fi

    case "$kind" in
        violation) violation=1 ;;
        error) error_failure=1 ;;
        infra) infra_failure=1 ;;
        missing) missing=1 ;;
    esac

    append_record "$code"
    echo "$name: $status (exit $code)"
done <<<"$entries"

# Defense in depth: success is never returned when no analyzer matched.
if [[ "$matched" -eq 0 ]]; then
    echo "CONFIG_ERROR: selection matched no analyzer (see --list)" >&2
    exit 2
fi

{
    printf '{\n  "schema_version": 1,\n  "tools": [\n'
    for i in "${!json_items[@]}"; do
        printf '    %s' "${json_items[$i]}"
        if [[ "$i" -lt $((${#json_items[@]} - 1)) ]]; then printf ','; fi
        printf '\n'
    done
    printf '  ]\n}\n'
} >"$json_summary"

echo "---"
echo "summary: $summary"
echo "json:    $json_summary"
if [[ "$infra_failure" == 1 ]]; then exit 3; fi
if [[ "$error_failure" == 1 ]]; then exit 2; fi
if [[ "$violation" == 1 ]]; then exit 1; fi
if [[ "$missing" == 1 ]]; then exit 4; fi
exit 0
