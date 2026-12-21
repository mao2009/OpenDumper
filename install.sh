#!/bin/sh
# OpenDumper installer for Linux x86_64.
#
# Usage (from the official website):
#   curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | sh
#
# Or inspect it first:
#   curl -fsSL https://mao2009.github.io/OpenDumper/install.sh -o install.sh
#   less install.sh
#   sh install.sh
#
# Environment:
#   OPENDUMPER_VERSION       Stable version to install (default: latest stable)
#   OPENDUMPER_INSTALL_DIR   Install directory (default: $HOME/.local/bin)
#   OPENDUMPER_NONINTERACTIVE  Accepted for compatibility; never prompts anyway
#   OPENDUMPER_DRY_RUN       Resolve and report the plan without changing anything
#   OPENDUMPER_FORCE         Overwrite an existing unknown binary / reinstall
#
# The installer never runs sudo, installs packages, changes groups, udev rules
# or shell profiles. See docs/installation.md for the full contract.
#
# Exit codes:
#   0 success (including "already installed")
#   1 unexpected error
#   2 invalid usage or environment
#   3 unsupported OS / architecture
#   4 network, HTTP or GitHub availability error
#   5 release, asset or checksum metadata missing
#   6 SHA-256 mismatch
#   7 install directory, permission or existing-file conflict
#   8 invalid or unsafe archive
#   9 staged binary failed verification

set -eu
umask 022
LC_ALL=C
export LC_ALL
# No pathname expansion on any data that comes from the network or the user.
set -f

PROGRAM=opendumper
REPOSITORY=mao2009/OpenDumper
GITHUB_BASE=https://github.com/$REPOSITORY
RELEASES_LATEST=$GITHUB_BASE/releases/latest
TARGET=x86_64-unknown-linux-gnu

TMP_DIR=
STAGED=
BACKUP=
RESTORE_BACKUP=0
HTTP_CODE=000
EFFECTIVE_URL=
BOOL_RESULT=
SHA256_KIND=

cleanup() {
    if [ -n "$STAGED" ]; then
        rm -f -- "$STAGED" 2>/dev/null || true
        STAGED=
    fi
    if [ -n "$BACKUP" ]; then
        if [ "$RESTORE_BACKUP" = 1 ]; then
            # The target may already have been replaced by an unverified
            # binary. Restore the previous one instead of discarding it.
            if mv -f -- "$BACKUP" "$TARGET_PATH" 2>/dev/null; then
                BACKUP=
            else
                printf 'install.sh: warning: could not restore the previous binary; it remains at %s\n' "$BACKUP" >&2
                BACKUP=
            fi
            RESTORE_BACKUP=0
        else
            rm -f -- "$BACKUP" 2>/dev/null || true
            BACKUP=
        fi
    fi
    if [ -n "$TMP_DIR" ]; then
        rm -rf -- "$TMP_DIR" 2>/dev/null || true
        TMP_DIR=
    fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' HUP TERM

info() { printf 'install.sh: %s\n' "$*" >&2; }
warn() { printf 'install.sh: warning: %s\n' "$*" >&2; }
result() { printf '%s\n' "$*"; }

die() {
    _die_code=$1
    shift
    printf 'install.sh: error: %s\n' "$*" >&2
    exit "$_die_code"
}

usage() {
    cat <<'EOF'
OpenDumper installer for Linux x86_64.

Usage:
  sh install.sh [--help]

Environment:
  OPENDUMPER_VERSION        Stable version to install, for example 0.1.0.
                            Default: the latest stable GitHub Release.
  OPENDUMPER_INSTALL_DIR    Absolute install directory.
                            Default: $HOME/.local/bin
  OPENDUMPER_NONINTERACTIVE Accepted for compatibility. The installer never
                            prompts, so it has no effect.
  OPENDUMPER_DRY_RUN        Resolve the release and print the plan without
                            downloading or changing anything.
  OPENDUMPER_FORCE          Overwrite an existing unknown file at the target
                            path, or reinstall the same version.

This installer never runs sudo, installs system packages, changes user
groups, udev rules or shell profiles. cdrdao (and toc2cue) are reported as
missing dependencies with guidance, but are never installed automatically.

Exit codes:
  0 success (including already installed)   5 release/asset/checksum missing
  1 unexpected error                        6 SHA-256 mismatch
  2 invalid usage or environment            7 install/permission/conflict
  3 unsupported OS or architecture          8 invalid or unsafe archive
  4 network or GitHub error                 9 binary verification failed

Documentation: https://mao2009.github.io/OpenDumper/install/
EOF
}

parse_bool() { # name value
    case $2 in
        ''|0|false|no|off) BOOL_RESULT=false ;;
        1|true|yes|on) BOOL_RESULT=true ;;
        *) die 2 "$1 must be one of 0/1, true/false, yes/no or on/off (got '$2')" ;;
    esac
}

validate_version() {
    case $1 in
        ''|*[!0-9.]*) return 1 ;;
    esac
    printf '%s\n' "$1" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'
}

require_https() {
    case $1 in
        https://*) ;;
        *) die 1 "refusing a non-HTTPS URL: $1" ;;
    esac
}

detect_platform() {
    _os=$(uname -s 2>/dev/null) || die 3 "could not detect the operating system"
    _arch=$(uname -m 2>/dev/null) || die 3 "could not detect the CPU architecture"
    case $_os in
        Linux) ;;
        *) die 3 "unsupported operating system '$_os'; only Linux is supported" ;;
    esac
    case $_arch in
        x86_64|amd64) ;;
        *) die 3 "unsupported CPU architecture '$_arch'; only x86_64 is supported" ;;
    esac
    info "platform: $_os $_arch"
}

detect_tools() {
    for _tool in curl tar mktemp awk sed grep uname find od; do
        command -v "$_tool" >/dev/null 2>&1 ||
            die 1 "required tool '$_tool' was not found on PATH"
    done
    TIMEOUT_CMD=
    if command -v timeout >/dev/null 2>&1; then
        TIMEOUT_CMD=timeout
    fi
    if command -v sha256sum >/dev/null 2>&1; then
        SHA256_KIND=sha256sum
    elif command -v shasum >/dev/null 2>&1; then
        SHA256_KIND=shasum
    elif command -v openssl >/dev/null 2>&1; then
        SHA256_KIND=openssl
    else
        die 1 "no SHA-256 tool found (need sha256sum, shasum or openssl)"
    fi
}

sha256_of() {
    case $SHA256_KIND in
        sha256sum) sha256sum -- "$1" | awk '{print $1}' ;;
        shasum) shasum -a 256 -- "$1" | awk '{print $1}' ;;
        openssl) openssl dgst -sha256 -- "$1" | sed 's/^.*= //' ;;
        *) die 1 "internal error: no SHA-256 tool selected" ;;
    esac
}

# Runs curl with HTTPS-only transfers and no user curlrc. Sets HTTP_CODE and
# returns curl's status. The output file is written only on success.
http_get() { # url output
    require_https "$1"
    _http_out=$(curl -q --proto '=https' --proto-redir '=https' --tlsv1.2 \
        --silent --show-error --location --fail \
        --connect-timeout 10 --max-time 120 --retry 2 --retry-delay 1 \
        --output "$2" --write-out '%{http_code}' "$1") && _http_rc=0 || _http_rc=$?
    HTTP_CODE=${_http_out:-000}
    return "$_http_rc"
}

# Like http_get, but discards the body and records the final URL. Used to
# resolve the latest stable release through GitHub's /releases/latest redirect.
http_effective() { # url
    require_https "$1"
    _http_out=$(curl -q --proto '=https' --proto-redir '=https' --tlsv1.2 \
        --silent --show-error --location --fail \
        --connect-timeout 10 --max-time 60 --retry 2 --retry-delay 1 \
        --output /dev/null --write-out '%{http_code} %{url_effective}' "$1") &&
        _http_rc=0 || _http_rc=$?
    HTTP_CODE=${_http_out%% *}
    case $_http_out in
        *' '*) EFFECTIVE_URL=${_http_out#* } ;;
        *) EFFECTIVE_URL=$1 ;;
    esac
    return "$_http_rc"
}

http_die() { # description
    case $HTTP_CODE in
        403) die 4 "$1: access denied (HTTP 403)" ;;
        404) die 5 "$1: not found (HTTP 404)" ;;
        429) die 4 "$1: rate limited (HTTP 429); try again later" ;;
        5*) die 4 "$1: GitHub server error (HTTP $HTTP_CODE)" ;;
        000) die 4 "$1: network error (could not connect or timed out)" ;;
        *) die 4 "$1: request failed (HTTP $HTTP_CODE)" ;;
    esac
}

read_version_from_env() {
    REQUESTED_VERSION=
    _raw=${OPENDUMPER_VERSION:-}
    if [ -n "$_raw" ]; then
        case $_raw in
            v*) _raw=${_raw#v} ;;
        esac
        validate_version "$_raw" ||
            die 2 "OPENDUMPER_VERSION must be a stable version like 0.1.0 (got '${OPENDUMPER_VERSION:-}')"
        REQUESTED_VERSION=$_raw
    fi
}

read_install_dir_from_env() {
    _dir=${OPENDUMPER_INSTALL_DIR:-}
    if [ -z "$_dir" ]; then
        [ -n "${HOME:-}" ] ||
            die 2 "HOME is not set; set OPENDUMPER_INSTALL_DIR explicitly"
        _dir=$HOME/.local/bin
    fi
    case $_dir in
        /*) ;;
        *) die 2 "OPENDUMPER_INSTALL_DIR must be an absolute path (got '$_dir')" ;;
    esac
    case $_dir in
        *'
'*) die 2 "OPENDUMPER_INSTALL_DIR must not contain control characters" ;;
    esac
    if printf '%s' "$_dir" | grep -q '[[:cntrl:]]'; then
        die 2 "OPENDUMPER_INSTALL_DIR must not contain control characters"
    fi
    case /$_dir/ in
        */../*) die 2 "OPENDUMPER_INSTALL_DIR must not contain '..' components" ;;
    esac
    while [ "$_dir" != / ] && [ "${_dir%/}" != "$_dir" ]; do
        _dir=${_dir%/}
    done
    INSTALL_DIR=$_dir
    TARGET_PATH=$INSTALL_DIR/$PROGRAM
}

read_flags_from_env() {
    parse_bool OPENDUMPER_DRY_RUN "${OPENDUMPER_DRY_RUN:-}"
    DRY_RUN=$BOOL_RESULT
    parse_bool OPENDUMPER_FORCE "${OPENDUMPER_FORCE:-}"
    FORCE=$BOOL_RESULT
    # Validate the compatibility variable, but never prompt regardless.
    if [ -n "${OPENDUMPER_NONINTERACTIVE:-}" ]; then
        parse_bool OPENDUMPER_NONINTERACTIVE "$OPENDUMPER_NONINTERACTIVE"
    fi
}

resolve_version() {
    if [ -n "$REQUESTED_VERSION" ]; then
        VERSION=$REQUESTED_VERSION
        _tag_url=$GITHUB_BASE/releases/tag/v$VERSION
        http_effective "$_tag_url" || http_die "release v$VERSION"
        case $EFFECTIVE_URL in
            "$_tag_url"|"$_tag_url"/*) ;;
            *) die 5 "release v$VERSION was not found (unexpected page '$EFFECTIVE_URL')" ;;
        esac
        info "release: v$VERSION (pinned)"
        return
    fi
    http_effective "$RELEASES_LATEST" || http_die "latest stable release"
    case $EFFECTIVE_URL in
        "$GITHUB_BASE/releases/tag/"*) ;;
        *) die 5 "could not resolve the latest stable release (got '$EFFECTIVE_URL')" ;;
    esac
    _tag=${EFFECTIVE_URL##*/}
    case $_tag in
        v*) VERSION=${_tag#v} ;;
        *) die 5 "latest release tag '$_tag' does not start with 'v'" ;;
    esac
    validate_version "$VERSION" ||
        die 5 "latest release tag '$_tag' is not a stable version; refusing to guess"
    info "release: v$VERSION (latest stable)"
}

# The prebuilt binary is dynamically linked against glibc. This is a warning,
# not a gate: the staged binary is executed before anything is replaced.
check_glibc() {
    command -v ldd >/dev/null 2>&1 || {
        warn "ldd was not found; the binary may fail to run"
        return
    }
    _ldd=$(ldd --version 2>&1 | head -n 1) || _ldd=
    case $_ldd in
        *musl*|*Musl*)
            warn "musl libc detected; the published Linux binary is built for glibc"
            return
            ;;
    esac
    _glibc=$(printf '%s\n' "$_ldd" | awk '{print $NF}')
    _glibc=${_glibc%%-*}
    case $_glibc in
        [0-9]*.[0-9]*) ;;
        *) warn "could not determine the glibc version; the binary may fail to run"; return ;;
    esac
    if awk -v have="$_glibc" -v need=2.39 'BEGIN {
            nh = split(have, h, "."); nn = split(need, n, ".");
            for (i = 1; i <= (nh > nn ? nh : nn); i++) {
                if ((h[i] + 0) > (n[i] + 0)) exit 0;
                if ((h[i] + 0) < (n[i] + 0)) exit 1;
            }
            exit 0;
        }'; then
        info "glibc: $_glibc"
    else
        warn "glibc $_glibc is older than 2.39; the published binary may fail to run"
    fi
}

download_and_verify() {
    ASSET=$PROGRAM-$VERSION-$TARGET.tar.gz
    _release_base=$GITHUB_BASE/releases/download/v$VERSION
    SUMS_FILE=$TMP_DIR/SHA256SUMS
    ARCHIVE_FILE=$TMP_DIR/$ASSET

    info "downloading SHA256SUMS..."
    http_get "$_release_base/SHA256SUMS" "$SUMS_FILE" ||
        http_die "SHA256SUMS for v$VERSION (refusing to install without a checksum)"

    _expected=$(awk -v want="$ASSET" '
        { name = $2; sub(/^\*/, "", name); if (name == want) print $1 }
    ' "$SUMS_FILE")
    _matches=$(printf '%s\n' "$_expected" | grep -c . || true)
    [ "$_matches" -eq 1 ] ||
        die 5 "SHA256SUMS must contain exactly one entry for $ASSET (found ${_matches:-0})"
    case $_expected in
        *[!0-9a-f]*) die 5 "SHA256SUMS entry for $ASSET is not lowercase hexadecimal" ;;
    esac
    [ "${#_expected}" -eq 64 ] ||
        die 5 "SHA256SUMS entry for $ASSET is not a 64-character SHA-256 digest"
    EXPECTED_SHA=$_expected

    info "downloading $ASSET..."
    http_get "$_release_base/$ASSET" "$ARCHIVE_FILE" ||
        http_die "asset $ASSET for v$VERSION"

    _actual=$(sha256_of "$ARCHIVE_FILE") ||
        die 1 "could not compute the SHA-256 of the downloaded archive"
    if [ "$_actual" != "$EXPECTED_SHA" ]; then
        die 6 "SHA-256 mismatch for $ASSET (expected $EXPECTED_SHA, got $_actual)"
    fi
    info "checksum: SHA-256 verified for $ASSET"
}

validate_archive() {
    TOP_DIR=$PROGRAM-$VERSION-$TARGET
    _entries=$TMP_DIR/entries.txt
    _listing=$TMP_DIR/listing.txt

    tar -tzf "$ARCHIVE_FILE" >"$_entries" 2>/dev/null ||
        die 8 "the downloaded file is not a valid gzip tar archive"
    [ -s "$_entries" ] || die 8 "the archive is empty"

    while IFS= read -r _entry; do
        case $_entry in
            '') die 8 "the archive contains an empty entry name" ;;
            /*) die 8 "the archive contains an absolute path: $_entry" ;;
            ..|../*|*/..|*/../*) die 8 "the archive contains a path traversal entry: $_entry" ;;
        esac
        case $_entry in
            "$TOP_DIR"|"$TOP_DIR"/*) ;;
            *) die 8 "the archive contains an unexpected entry: $_entry" ;;
        esac
    done <"$_entries"

    tar -tvzf "$ARCHIVE_FILE" >"$_listing" 2>/dev/null ||
        die 8 "could not inspect the archive entries"
    while IFS= read -r _line; do
        case $_line in
            -*) ;;
            d*) ;;
            *) die 8 "the archive contains a non-regular entry: $_line" ;;
        esac
    done <"$_listing"

    EXTRACT_DIR=$TMP_DIR/extract
    mkdir -p "$EXTRACT_DIR" || die 1 "could not create a temporary extraction directory"
    tar -xzf "$ARCHIVE_FILE" -C "$EXTRACT_DIR" ||
        die 8 "the archive could not be extracted"

    [ -d "$EXTRACT_DIR/$TOP_DIR" ] || die 8 "the archive has no $TOP_DIR directory"
    [ ! -L "$EXTRACT_DIR/$TOP_DIR" ] || die 8 "the archive top-level directory is a symbolic link"
    _src=$EXTRACT_DIR/$TOP_DIR/bin/$PROGRAM
    [ -f "$_src" ] || die 8 "the archive has no regular bin/$PROGRAM"
    [ ! -L "$_src" ] || die 8 "bin/$PROGRAM is a symbolic link"
    if find "$EXTRACT_DIR" \( -type l -o -type p -o -type s -o -type b -o -type c \) \
        -print | grep -q .; then
        die 8 "the extracted archive contains links or special files"
    fi
    SOURCE_BINARY=$_src
}

is_elf() { # file
    [ -r "$1" ] || return 1
    _magic=$(od -An -tx1 -N4 "$1" 2>/dev/null | tr -d ' \n')
    [ "$_magic" = 7f454c46 ]
}

check_existing_target() {
    if [ -L "$TARGET_PATH" ]; then
        die 7 "'$TARGET_PATH' is a symbolic link; refusing to replace it"
    fi
    if [ -e "$TARGET_PATH" ]; then
        [ -f "$TARGET_PATH" ] ||
            die 7 "'$TARGET_PATH' exists and is not a regular file; refusing to replace it"
        if [ "$DRY_RUN" = true ]; then
            info "dry run: '$TARGET_PATH' already exists; its version was not checked"
            return
        fi
        _existing=
        if is_elf "$TARGET_PATH"; then
            if [ -n "$TIMEOUT_CMD" ]; then
                _existing=$($TIMEOUT_CMD 10 "$TARGET_PATH" --version 2>/dev/null | head -n 1 || true)
            else
                _existing=$("$TARGET_PATH" --version 2>/dev/null | head -n 1 || true)
            fi
        fi
        _recognised=false
        _existing_version=
        if printf '%s\n' "$_existing" | grep -Eq "^$PROGRAM [0-9]+\\.[0-9]+\\.[0-9]+$"; then
            _recognised=true
            _existing_version=${_existing#"$PROGRAM "}
        fi
        if [ "$_recognised" = true ] && [ "$_existing" = "$PROGRAM $VERSION" ] && [ "$FORCE" != true ]; then
            info "$PROGRAM $VERSION is already installed at $TARGET_PATH"
            result "$PROGRAM $VERSION is already installed at $TARGET_PATH"
            cleanup
            trap - EXIT
            exit 0
        fi
        if [ "$_recognised" = true ]; then
            info "replacing existing installation ($PROGRAM $_existing_version) with $PROGRAM $VERSION"
        elif [ "$FORCE" != true ]; then
            die 7 "refusing to overwrite '$TARGET_PATH' (not a recognised $PROGRAM binary); set OPENDUMPER_FORCE=1 to overwrite"
        fi
    fi
}

install_binary() {
    [ -d "$INSTALL_DIR" ] || mkdir -p "$INSTALL_DIR" ||
        die 7 "could not create the install directory '$INSTALL_DIR'"
    [ -w "$INSTALL_DIR" ] || die 7 "the install directory '$INSTALL_DIR' is not writable"

    STAGED=$(mktemp "$INSTALL_DIR/.$PROGRAM.XXXXXX") ||
        die 7 "could not create a temporary file in '$INSTALL_DIR'"
    cp -- "$SOURCE_BINARY" "$STAGED" || die 7 "could not copy the binary to '$STAGED'"
    chmod 0755 "$STAGED" || die 7 "could not make the staged binary executable"

    _staged_version=$("$STAGED" --version 2>&1) ||
        die 9 "the staged binary could not run: $_staged_version"
    [ "$_staged_version" = "$PROGRAM $VERSION" ] ||
        die 9 "the staged binary reports '$_staged_version', expected '$PROGRAM $VERSION'"
    "$STAGED" --help >/dev/null 2>&1 ||
        die 9 "the staged binary failed '--help'"

    if [ -e "$TARGET_PATH" ]; then
        _backup=$(mktemp "$INSTALL_DIR/.$PROGRAM.backup.XXXXXX") ||
            die 7 "could not create a backup file in '$INSTALL_DIR'"
        if ! ln -f -- "$TARGET_PATH" "$_backup" 2>/dev/null; then
            if ! cp -p -- "$TARGET_PATH" "$_backup"; then
                rm -f -- "$_backup" 2>/dev/null || true
                die 7 "could not back up the existing binary"
            fi
        fi
        # Only publish the backup once it is complete: cleanup() must never
        # restore a partial copy over the existing binary.
        BACKUP=$_backup
        RESTORE_BACKUP=1
    fi

    if ! mv -f -- "$STAGED" "$TARGET_PATH"; then
        # rename(2) failed, so the existing target is still intact.
        if [ -n "$BACKUP" ]; then
            rm -f -- "$BACKUP" 2>/dev/null || warn "could not remove the backup file $BACKUP"
            BACKUP=
            RESTORE_BACKUP=0
        fi
        die 7 "could not replace '$TARGET_PATH'"
    fi
    STAGED=

    _installed=$("$TARGET_PATH" --version 2>&1) || _installed=
    if [ "$_installed" != "$PROGRAM $VERSION" ]; then
        if [ -n "$BACKUP" ]; then
            if mv -f -- "$BACKUP" "$TARGET_PATH"; then
                BACKUP=
                RESTORE_BACKUP=0
                die 9 "post-install verification failed ('$_installed'); the previous binary was restored"
            fi
            die 9 "post-install verification failed ('$_installed'); could not restore, the previous binary is kept at $BACKUP"
        fi
        rm -f -- "$TARGET_PATH" || true
        die 9 "post-install verification failed ('$_installed'); the new binary was removed"
    fi
    # The new binary is verified: never let cleanup() restore the backup.
    RESTORE_BACKUP=0
    if [ -n "$BACKUP" ]; then
        rm -f -- "$BACKUP" || warn "could not remove the backup file $BACKUP"
        BACKUP=
    fi
}

check_path() {
    if printf '%s' "${PATH:-}" | awk -v want="$INSTALL_DIR" 'BEGIN { RS = ":" } $0 == want { found = 1 } END { exit !found }'; then
        return
    fi
    warn "$INSTALL_DIR is not on PATH"
    warn "add it yourself, for example: export PATH=\"$INSTALL_DIR:\$PATH\""
}

dependency_hint() {
    _id=${ID:-}
    _like=${ID_LIKE:-}
    _ids=" $_id $_like "
    case $_ids in
        *debian*|*ubuntu*)
            printf 'sudo apt install cdrdao'
            ;;
        *fedora*|*rhel*|*centos*)
            printf 'sudo dnf install cdrdao'
            ;;
        *arch*)
            printf 'sudo pacman -S cdrdao'
            ;;
        *suse*)
            printf 'sudo zypper install cdrdao'
            ;;
        *)
            printf 'install cdrdao with your distribution package manager'
            ;;
    esac
}

read_os_release() {
    ID=
    ID_LIKE=
    if [ -r /etc/os-release ]; then
        ID=$(sed -n 's/^ID=//p' /etc/os-release | head -n 1 | tr -d '"')
        ID_LIKE=$(sed -n 's/^ID_LIKE=//p' /etc/os-release | head -n 1 | tr -d '"')
    fi
}

check_runtime_dependencies() {
    read_os_release
    _missing=0
    if ! command -v cdrdao >/dev/null 2>&1; then
        _missing=1
        warn "cdrdao was not found: 'dump' needs it"
        warn "install it yourself with: $(dependency_hint)"
    fi
    if ! command -v toc2cue >/dev/null 2>&1; then
        _missing=1
        warn "toc2cue was not found: 'dump --format bin-cue' needs it"
        warn "toc2cue is usually shipped with cdrdao"
    fi
    if [ "$_missing" -eq 0 ]; then
        info "runtime dependencies: cdrdao and toc2cue found"
    else
        info "the binary itself is installed; missing runtime tools are reported above"
    fi
}

main() {
    while [ $# -gt 0 ]; do
        case $1 in
            -h|--help) usage; exit 0 ;;
            *) die 2 "unknown argument '$1' (only --help is accepted)" ;;
        esac
    done

    read_version_from_env
    read_install_dir_from_env
    read_flags_from_env
    detect_platform
    detect_tools
    check_glibc
    resolve_version

    ASSET=$PROGRAM-$VERSION-$TARGET.tar.gz
    check_existing_target
    if [ "$DRY_RUN" = true ]; then
        result "dry run: would install $PROGRAM $VERSION"
        result "dry run: asset https://github.com/$REPOSITORY/releases/download/v$VERSION/$ASSET"
        result "dry run: target $TARGET_PATH"
        exit 0
    fi

    TMP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/opendumper-install.XXXXXX") ||
        die 1 "could not create a temporary directory"
    download_and_verify
    validate_archive
    install_binary

    info "installed: $TARGET_PATH"
    result "$PROGRAM $VERSION installed at $TARGET_PATH"
    check_path
    check_runtime_dependencies
}

main "$@"
