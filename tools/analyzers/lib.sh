#!/usr/bin/env bash
# Shared helpers for the OpenDumper development analyzer tooling.
# Sourced by setup.sh and run.sh. No side effects on source.

set -euo pipefail

ANALYZERS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$ANALYZERS_DIR/../.." && pwd)"
ANALYZERS_LOCK="${ANALYZERS_LOCK:-$ANALYZERS_DIR/analyzers.lock}"
if [[ -n "${ANALYZERS_WORK_DIR:-}" ]]; then
    if [[ "$ANALYZERS_WORK_DIR" != /* || "$ANALYZERS_WORK_DIR" == "/" || "$ANALYZERS_WORK_DIR" == *..* ]]; then
        echo "CONFIG_ERROR: ANALYZERS_WORK_DIR must be an absolute path below / without '..'" >&2
        exit 2
    fi
fi
# Kept under target/ so build artifacts are never mistaken for repository documents
# by the documentation analyzer and never committed.
ANALYZERS_WORK="${ANALYZERS_WORK_DIR:-$REPO_ROOT/target/analyzer-tools}"
ANALYZERS_SRC="$ANALYZERS_WORK/src"
ANALYZERS_BIN="$ANALYZERS_WORK/bin"

# Policy: these four tools are mandatory. Removing, disabling or renaming one is
# an explicit policy change that needs Owner approval and a docs update.
REQUIRED_ANALYZERS=(
    architecture-analyzer-rs
    documentation-analyzer-rs
    knowledge-base-rs
    quality-scope-analyzer-rs
)

# Permissive licenses accepted in the lock. Copyleft licenses are not allowed
# by the OpenDumper development rules.
ALLOWED_LICENSES=(
    MIT MIT-0 Apache-2.0 BSD-2-Clause BSD-3-Clause ISC MPL-2.0 Unicode-3.0 Zlib CC0-1.0
)

# Lock format (tab separated, 8 fields):
#   name  repository_url  commit_sha  binary  cargo_package  status  required  license
# status: supported | unsupported
# required: yes | no
lock_entries() {
    local line line_no=0 name url sha binary package status required license
    local seen_names=" " seen_binaries=" " seen_paths=" " out=""
    local count=0 required_count=0 tabs stripped field
    local -A by_name=()
    local -A required_seen=()

    if [[ ! -r "$ANALYZERS_LOCK" ]]; then
        echo "CONFIG_ERROR: cannot read lock file $ANALYZERS_LOCK" >&2
        return 2
    fi

    while IFS= read -r line || [[ -n "$line" ]]; do
        line_no=$((line_no + 1))
        line="${line%$'\r'}"
        if [[ "$line" =~ ^[[:space:]]*(#|$) ]]; then
            continue
        fi

        # Count tabs explicitly: IFS=$'\t' read collapses runs of whitespace and
        # would silently shift fields after an empty field.
        stripped="${line//$'\t'/}"
        tabs=$(( ${#line} - ${#stripped} ))
        if [[ "$tabs" -ne 7 ]]; then
            echo "CONFIG_ERROR: analyzers.lock:$line_no: expected 8 tab-separated fields, found $((tabs + 1))" >&2
            return 2
        fi
        IFS=$'\t' read -r name url sha binary package status required license <<<"$line"

        for field in name url sha binary package status required license; do
            if [[ -z "${!field}" ]]; then
                echo "CONFIG_ERROR: analyzers.lock:$line_no: field '$field' is empty" >&2
                return 2
            fi
        done

        if [[ ! "$name" =~ ^[A-Za-z0-9._-]+$ || "$name" == "." || "$name" == ".." || "$name" == *..* ]]; then
            echo "CONFIG_ERROR: analyzers.lock:$line_no: unsafe tool name '$name'" >&2
            return 2
        fi
        if [[ ! "$binary" =~ ^[A-Za-z0-9._-]+$ || "$binary" == "." || "$binary" == ".." || "$binary" == *..* ]]; then
            echo "CONFIG_ERROR: analyzers.lock:$line_no: unsafe binary name '$binary'" >&2
            return 2
        fi
        if [[ ! "$package" =~ ^[A-Za-z0-9._-]+$ || "$package" == "." || "$package" == ".." || "$package" == *..* || "$package" == -* ]]; then
            echo "CONFIG_ERROR: analyzers.lock:$line_no: unsafe cargo package name '$package'" >&2
            return 2
        fi
        if [[ "$url" =~ [[:space:]] || "$url" != https://github.com/* ]]; then
            echo "CONFIG_ERROR: analyzers.lock:$line_no: repository must be an https://github.com URL without whitespace" >&2
            return 2
        fi
        if [[ ! "$sha" =~ ^[0-9a-f]{40}$ ]]; then
            echo "CONFIG_ERROR: analyzers.lock:$line_no: commit must be a full 40-character lowercase SHA" >&2
            return 2
        fi
        if [[ "$status" != supported && "$status" != unsupported ]]; then
            echo "CONFIG_ERROR: analyzers.lock:$line_no: status must be supported or unsupported" >&2
            return 2
        fi
        if [[ "$required" != yes && "$required" != no ]]; then
            echo "CONFIG_ERROR: analyzers.lock:$line_no: required must be yes or no" >&2
            return 2
        fi
        local allowed=0 candidate
        for candidate in "${ALLOWED_LICENSES[@]}"; do
            if [[ "$license" == "$candidate" ]]; then
                allowed=1
            fi
        done
        if [[ "$allowed" != 1 ]]; then
            echo "CONFIG_ERROR: analyzers.lock:$line_no: license '$license' is not in the allowed permissive list" >&2
            return 2
        fi
        if [[ "$seen_names" == *" $name "* ]]; then
            echo "CONFIG_ERROR: analyzers.lock:$line_no: duplicate tool name '$name'" >&2
            return 2
        fi
        if [[ "$seen_binaries" == *" $binary "* ]]; then
            echo "CONFIG_ERROR: analyzers.lock:$line_no: duplicate binary name '$binary'" >&2
            return 2
        fi
        # The binary and every stamp file share one directory: their names must
        # be disjoint (a binary called 'x.stamp' would overwrite tool x's stamp).
        for field in "$binary" "$name.stamp" "$name.failed"; do
            if [[ "$seen_paths" == *" $field "* ]]; then
                echo "CONFIG_ERROR: analyzers.lock:$line_no: path name collision '$field' in the tool bin directory" >&2
                return 2
            fi
            seen_paths+="$field "
        done
        if [[ "$binary" == *.stamp || "$binary" == *.failed ]]; then
            echo "CONFIG_ERROR: analyzers.lock:$line_no: binary name '$binary' collides with a state file suffix" >&2
            return 2
        fi

        seen_names+="$name "
        seen_binaries+="$binary "
        by_name["$name"]="$status:$required"
        if [[ "$required" == yes ]]; then
            required_count=$((required_count + 1))
        fi
        count=$((count + 1))
        out+="$name"$'\t'"$url"$'\t'"$sha"$'\t'"$binary"$'\t'"$package"$'\t'"$status"$'\t'"$required"$'\t'"$license"$'\n'
    done <"$ANALYZERS_LOCK"

    if [[ "$count" -eq 0 ]]; then
        echo "CONFIG_ERROR: analyzers.lock has no entries" >&2
        return 2
    fi
    if [[ "$required_count" -ne "${#REQUIRED_ANALYZERS[@]}" ]]; then
        echo "CONFIG_ERROR: expected ${#REQUIRED_ANALYZERS[@]} required analyzers, found $required_count (policy change needs Owner approval)" >&2
        return 2
    fi
    for name in "${REQUIRED_ANALYZERS[@]}"; do
        if [[ -z "${by_name[$name]:-}" ]]; then
            echo "CONFIG_ERROR: required analyzer '$name' is missing from the lock (policy change needs Owner approval)" >&2
            return 2
        fi
        if [[ "${by_name[$name]}" != "supported:yes" ]]; then
            echo "CONFIG_ERROR: required analyzer '$name' must be supported and required (found ${by_name[$name]})" >&2
            return 2
        fi
        required_seen["$name"]=1
    done
    for name in "${!by_name[@]}"; do
        if [[ "${by_name[$name]}" == *":yes" ]] && [[ -z "${required_seen[$name]:-}" ]]; then
            echo "CONFIG_ERROR: '$name' is marked required but is not in the required analyzer policy (Owner approval needed)" >&2
            return 2
        fi
    done

    printf '%s' "$out"
}

find_lock_entry() {
    local wanted="$1"
    lock_entries | awk -F'\t' -v n="$wanted" '$1 == n { print; found = 1 } END { exit found ? 0 : 1 }'
}

stamp_path() { printf '%s/%s.stamp\n' "$ANALYZERS_BIN" "$1"; }
failed_path() { printf '%s/%s.failed\n' "$ANALYZERS_BIN" "$1"; }

# Read exactly one occurrence of key=value from a stamp/marker file.
# Duplicate keys, CRLF leftovers, empty values or unreadable files fail.
stamp_field() {
    local file="$1" key="$2"
    [[ -r "$file" ]] || return 1
    awk -F'=' -v k="$key" '
        { sub(/\r$/, "") }
        $1 == k {
            if (found) bad = 1
            found = 1
            v = substr($0, length(k) + 2)
        }
        END {
            if (bad || !found || v == "") exit 1
            print v
        }' "$file"
}

installed_sha() {
    stamp_field "$(stamp_path "$1")" source_sha
}

installed_binary_sha256() {
    stamp_field "$(stamp_path "$1")" binary_sha256
}

sha256_file() {
    local file="$1"
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$file" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$file" | awk '{print $1}'
    elif command -v openssl >/dev/null 2>&1; then
        openssl dgst -sha256 -r "$file" | awk '{print $1}'
    else
        return 1
    fi
}

new_attempt_id() {
    printf '%s-%s-%s\n' "$(date -u +%Y%m%dT%H%M%SZ)" "$$" "$RANDOM"
}

# Fail-closed verification of an installed artifact.
# Prints one state token and returns 0 only for OK.
#   0 OK
#   1 MISSING_STAMP | BINARY_MISSING | BINARY_NOT_EXECUTABLE | BINARY_NOT_REGULAR
#     BAD_STAMP | STAMP_MISMATCH | BINARY_HASH_MISMATCH | SOURCE_MISMATCH
#     SETUP_FAILED | VERSION_FAILED | VERSION_EMPTY
#   2 verification could not be performed (no SHA-256 tool)
verify_installed() {
    local name="$1" pinned="$2" binary="$3" with_version="${4:-}"
    local stamp marker tool bin source_sha bin_sha attempt
    local path actual_hash version output

    VERIFY_DETAIL=""
    stamp="$(stamp_path "$name")"
    marker="$(failed_path "$name")"
    path="$ANALYZERS_BIN/$binary"

    if [[ ! -e "$stamp" ]]; then
        if [[ -e "$marker" ]]; then
            VERIFY_DETAIL="setup failed; see $marker"
            printf 'SETUP_FAILED %s\n' "$VERIFY_DETAIL"
        else
            printf 'MISSING_STAMP\n'
        fi
        return 1
    fi

    tool="$(stamp_field "$stamp" tool)" || { printf 'BAD_STAMP unreadable stamp\n'; return 1; }
    bin="$(stamp_field "$stamp" binary)" || { printf 'BAD_STAMP unreadable stamp\n'; return 1; }
    source_sha="$(stamp_field "$stamp" source_sha)" || { printf 'BAD_STAMP unreadable stamp\n'; return 1; }
    bin_sha="$(stamp_field "$stamp" binary_sha256)" || { printf 'BAD_STAMP unreadable stamp\n'; return 1; }
    attempt="$(stamp_field "$stamp" attempt)" || { printf 'BAD_STAMP unreadable stamp\n'; return 1; }
    if [[ "$tool" != "$name" || "$bin" != "$binary" ]]; then
        printf 'BAD_STAMP stamp names do not match the lock\n'
        return 1
    fi
    if [[ ! "$source_sha" =~ ^[0-9a-f]{40}$ || ! "$bin_sha" =~ ^[0-9a-f]{64}$ ]]; then
        printf 'BAD_STAMP malformed source or binary hash\n'
        return 1
    fi

    if [[ "$source_sha" != "$pinned" ]]; then
        printf 'STAMP_MISMATCH installed source %s, pinned %s\n' "$source_sha" "$pinned"
        return 1
    fi

    if [[ ! -e "$path" ]]; then
        printf 'BINARY_MISSING %s\n' "$path"
        return 1
    fi
    if [[ -L "$path" || ! -f "$path" ]]; then
        printf 'BINARY_NOT_REGULAR %s\n' "$path"
        return 1
    fi
    if [[ ! -x "$path" ]]; then
        printf 'BINARY_NOT_EXECUTABLE %s\n' "$path"
        return 1
    fi

    if ! actual_hash="$(sha256_file "$path")"; then
        printf 'HASH_UNAVAILABLE no SHA-256 tool available\n'
        return 2
    fi
    if [[ "$actual_hash" != "$bin_sha" ]]; then
        printf 'BINARY_HASH_MISMATCH binary %s does not match the stamp\n' "$actual_hash"
        return 1
    fi

    if [[ -e "$marker" ]]; then
        local m_sha m_attempt
        if ! m_sha="$(stamp_field "$marker" source_sha)"; then
            printf 'SETUP_FAILED unreadable failure marker %s\n' "$marker"
            return 1
        fi
        if ! m_attempt="$(stamp_field "$marker" attempt)"; then
            printf 'SETUP_FAILED unreadable failure marker %s\n' "$marker"
            return 1
        fi
        if [[ "$m_sha" == "$pinned" && "$m_attempt" != "$attempt" ]]; then
            printf 'SETUP_FAILED a newer setup attempt failed; previous verified artifact retained\n'
            return 1
        fi
    fi

    if [[ -d "$ANALYZERS_SRC/$name/.git" ]]; then
        local head
        head="$(git -C "$ANALYZERS_SRC/$name" rev-parse HEAD 2>/dev/null || true)"
        if [[ "$head" != "$pinned" ]]; then
            printf 'SOURCE_MISMATCH checkout HEAD %s, pinned %s\n' "$head" "$pinned"
            return 1
        fi
    fi

    if [[ "$with_version" == "--with-version" ]]; then
        if command -v timeout >/dev/null 2>&1; then
            if output="$(timeout 10 "$path" --version 2>&1)"; then version=0; else version=$?; fi
        else
            if output="$("$path" --version 2>&1)"; then version=0; else version=$?; fi
        fi
        if [[ "$version" -ne 0 ]]; then
            printf 'VERSION_FAILED --version exited %s\n' "$version"
            return 1
        fi
        if [[ -z "$output" ]]; then
            printf 'VERSION_EMPTY --version produced no output\n'
            return 1
        fi
        printf 'OK %s\n' "$output"
        return 0
    fi

    printf 'OK\n'
    return 0
}

# Print present|absent for <path> at <ref>. Returns 2 (never 'absent') when git
# cannot answer the question.
base_contract_state() {
    local repo="$1" ref="$2" path="$3" entry type
    if [[ "$ref" == -* ]]; then
        return 2
    fi
    entry="$(git -C "$repo" ls-tree --name-only "$ref" -- ":(literal)$path" 2>/dev/null)" || return 2
    if [[ -z "$entry" ]]; then
        printf 'absent\n'
        return 0
    fi
    type="$(git -C "$repo" cat-file -t "$ref:$path" 2>/dev/null)" || return 2
    if [[ "$type" != blob ]]; then
        printf 'expected a blob at %s:%s, found %s\n' "$ref" "$path" "$type" >&2
        return 2
    fi
    printf 'present\n'
}

# Extract <path> at <ref> into <dest> atomically. On failure <dest> is removed so
# a stale trusted contract is never reused.
extract_base_contract() {
    local repo="$1" ref="$2" path="$3" dest="$4"
    local tmp="$dest.tmp.$$"
    if ! git -C "$repo" show "$ref:$path" >"$tmp" 2>/dev/null; then
        rm -f "$tmp" "$dest"
        return 2
    fi
    if [[ ! -s "$tmp" ]]; then
        rm -f "$tmp" "$dest"
        return 2
    fi
    if ! mv "$tmp" "$dest"; then
        rm -f "$tmp" "$dest"
        return 2
    fi
}

# Machine-readable JSON extraction used by run.sh. The analyzers emit JSON as a
# stable contract; the wrapper must never grep human text to classify results.
# python3 performs a real parse. When it is unavailable the caller must fail
# closed (a non-PASS status), never guess.
#
#   json_extract <file> value       <dotted.path>
#   json_extract <file> type        <dotted.path>
#   json_extract <file> typed-value <dotted.path>
#   json_extract <file> length      <dotted.path>
#   json_extract <file> optional-length <dotted.path>
#   json_extract <file> rows        <dotted.path> <field,field,...>
#   json_extract <file> join-values <dotted.path>
#   json_extract <file> join        <dotted.path> <field>
#   json_extract <file> count-where <dotted.path> <field> <value>
#   json_extract <file> first-not   <dotted.path> <field> <value> <wanted>
#
# `typed-value` prefixes the JSON type (string/boolean/integer/number/null),
# so `true` and "true", or 1 and "1", are never conflated. `optional-length`
# returns 0 for a missing or null value, the length for an array, and fails for
# any other type. `rows` prints one tab-separated line per array element.
json_extract() {
    local file="$1" op="$2"
    shift 2
    if ! command -v python3 >/dev/null 2>&1; then
        return 4
    fi
    python3 - "$file" "$op" "$@" <<'PY'
import json
import sys

file, op, args = sys.argv[1], sys.argv[2], sys.argv[3:]
try:
    with open(file, encoding="utf-8") as handle:
        doc = json.load(handle)
except Exception:
    sys.exit(3)


def walk(value, path):
    if path == "":
        return value
    for part in path.split("."):
        if isinstance(value, dict) and part in value:
            value = value[part]
        elif isinstance(value, list) and part.isdigit() and int(part) < len(value):
            value = value[int(part)]
        else:
            sys.exit(3)
    return value


def scalar(value):
    if value is None:
        return "null"
    if value is True:
        return "true"
    if value is False:
        return "false"
    if isinstance(value, (int, float, str)):
        return str(value)
    return json.dumps(value, sort_keys=True, separators=(",", ":"))


def row_field(value):
    # Keep one TSV field per value even if an upstream string contains a
    # control character: escape it visibly instead of splitting the row.
    return scalar(value).replace("\t", "\\t").replace("\n", "\\n").replace("\r", "\\r")


def json_type(value):
    if value is None:
        return "null"
    if isinstance(value, bool):
        return "boolean"
    if isinstance(value, int):
        return "integer"
    if isinstance(value, float):
        return "number"
    if isinstance(value, str):
        return "string"
    if isinstance(value, list):
        return "array"
    return "object"


try:
    if op == "value":
        print(scalar(walk(doc, args[0])))
    elif op == "type":
        print(json_type(walk(doc, args[0])))
    elif op == "typed-value":
        value = walk(doc, args[0])
        kind = json_type(value)
        if kind in ("array", "object"):
            print(kind)
        else:
            print(f"{kind}:{scalar(value)}")
    elif op == "optional-length":
        try:
            value = walk(doc, args[0])
        except SystemExit:
            print(0)
            sys.exit(0)
        if value is None:
            print(0)
        elif isinstance(value, list):
            print(len(value))
        else:
            sys.exit(3)
    elif op == "rows":
        value = walk(doc, args[0])
        fields = args[1].split(",")
        if not isinstance(value, list):
            sys.exit(3)
        for item in value:
            if not isinstance(item, dict):
                sys.exit(3)
            print("\t".join(row_field(item.get(field, "")) for field in fields))
    elif op == "length":
        value = walk(doc, args[0])
        if not isinstance(value, list):
            sys.exit(3)
        print(len(value))
    elif op == "join-values":
        value = walk(doc, args[0])
        if not isinstance(value, list):
            sys.exit(3)
        print(",".join(scalar(item) for item in value))
    elif op == "join":
        value = walk(doc, args[0])
        field = args[1]
        if not isinstance(value, list):
            sys.exit(3)
        print(",".join(scalar(item[field]) for item in value if isinstance(item, dict) and field in item))
    elif op == "count-where":
        value = walk(doc, args[0])
        field, wanted = args[1], args[2]
        if not isinstance(value, list):
            sys.exit(3)
        print(sum(1 for item in value if isinstance(item, dict) and scalar(item.get(field)) == wanted))
    elif op == "first-not":
        value = walk(doc, args[0])
        field, unwanted, wanted = args[1], args[2], args[3]
        if not isinstance(value, list):
            sys.exit(3)
        for item in value:
            if isinstance(item, dict) and scalar(item.get(field)) != unwanted:
                print(scalar(item.get(wanted)))
                break
    else:
        sys.exit(3)
except (KeyError, TypeError):
    sys.exit(3)
PY
}
