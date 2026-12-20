#!/usr/bin/env bash
# Build and package one release artifact from an Owner-approved commit.
#
# Usage:
#   APPROVED_SHA=<full main commit SHA> tools/release/package.sh
#
# Environment:
#   APPROVED_SHA  Required. Full 40-character lowercase SHA approved by the
#                 Owner; must be origin/main and the current HEAD.
#   TARGET        Optional. Defaults to x86_64-unknown-linux-gnu.
#
# The package is written to dist/v<version>-<short sha>/ and never replaces an
# existing directory. Build and staging always use fresh temporary directories.
set -euo pipefail
umask 022
export LC_ALL=C

die() { printf 'package: %s\n' "$*" >&2; exit 1; }

repo_root=$(git rev-parse --show-toplevel)
cd "$repo_root"

target=${TARGET:-x86_64-unknown-linux-gnu}

# --- 1. Approved SHA: format, freshness and identity (CR-76, CR-78) ----------
approved_sha=${APPROVED_SHA:-}
[[ "$approved_sha" =~ ^[0-9a-f]{40}$ ]] ||
    die "APPROVED_SHA must be a full 40-character lowercase commit SHA (got '$approved_sha')"

[ -z "$(git status --porcelain)" ] || die "working tree is not clean"
# Refresh the remote ref first: a stale origin/main must not be compared.
git fetch --no-tags origin main ||
    die "cannot refresh origin/main; check network and credentials"
approved_sha=$(git rev-parse --verify "$approved_sha^{commit}") ||
    die "approved SHA does not exist"
[ "$(git rev-parse HEAD)" = "$approved_sha" ] || die "HEAD != APPROVED_SHA"
[ "$(git rev-parse origin/main)" = "$approved_sha" ] ||
    die "origin/main != APPROVED_SHA; do not change the approved target without the Owner"
git merge-base --is-ancestor "$approved_sha" origin/main ||
    die "APPROVED_SHA is not on main"

# --- 2. Version consistency --------------------------------------------------
read_version() {
    awk '/^\[workspace.package\]/ { in_section = 1; next }
         /^\[/ { in_section = 0 }
         in_section && /^version = / { gsub(/[",]/, "", $3); print $3; exit }' Cargo.toml
}
version=$(read_version)
[ -n "$version" ] || die "cannot read the workspace version"
grep -q "^## \[$version\]" CHANGELOG.md || die "CHANGELOG has no $version section"
[ -f "docs/release-notes-v$version.md" ] || die "missing docs/release-notes-v$version.md"
if git rev-parse -q --verify "refs/tags/v$version" >/dev/null; then
    die "tag v$version already exists locally"
fi
# CR-81: 0 = tag exists, 2 = absent, anything else is an error, not "absent".
tag_status=0
tag_output=$(git ls-remote --exit-code --tags origin "refs/tags/v$version" 2>&1) ||
    tag_status=$?
case $tag_status in
    0) die "tag v$version already exists on origin" ;;
    2) : ;;
    *)
        printf '%s\n' "$tag_output" >&2
        die "cannot query origin tags (exit $tag_status); refusing to guess"
        ;;
esac

# --- 3. Target and toolchain -------------------------------------------------
host=$(rustc -vV | sed -n 's/^host: //p')
[ "$host" = "$target" ] || die "cross builds are not supported (host $host, target $target)"

# --- 4. Build in a fresh, explicit target directory (CR-77) ------------------
build_dir=$(mktemp -d "${TMPDIR:-/tmp}/opd-target.XXXXXX")
staging=""
cleanup() {
    [ -z "$staging" ] || rm -rf "$staging"
    rm -rf "$build_dir"
}
trap cleanup EXIT
cargo build --workspace --release --locked --target "$target" --target-dir "$build_dir"
binary="$build_dir/$target/release/opendumper"
[ -x "$binary" ] || die "release binary was not produced"

# --- 5. Architecture, version and glibc ceiling of the actual binary --------
case "$target" in
    x86_64-unknown-linux-gnu) expected_machine="Advanced Micro Devices X86-64" ;;
    *) die "no ELF machine expectation for $target" ;;
esac
file "$binary" | grep -q 'ELF 64-bit LSB' || die "binary is not a 64-bit LSB ELF"
machine=$(readelf -h "$binary" | sed -n 's/^[[:space:]]*Machine: *//p')
[ "$machine" = "$expected_machine" ] || die "ELF machine '$machine' != '$expected_machine'"
"$binary" --version | grep -qx "opendumper $version" || die "binary version != $version"
"$binary" --help >/dev/null

# CR-82/89: the v0.1.0 distribution target supports glibc 2.39 at most.
# The exit status of objdump is checked on its own: partial output followed by
# a failure must never be analysed as if it were complete.
objdump_status=0
objdump_output=$(objdump -T "$binary" 2>/dev/null) || objdump_status=$?
[ "$objdump_status" -eq 0 ] ||
    die "objdump -T failed (exit $objdump_status); cannot verify the GLIBC requirement"
glibc_versions=$(printf '%s\n' "$objdump_output" | grep -o 'GLIBC_[0-9.]*' | sort -Vu || true)
glibc_token=$(printf '%s\n' "$glibc_versions" | tail -1)
[ -n "$glibc_token" ] || die "cannot determine the required GLIBC symbol version"
glibc=${glibc_token#GLIBC_}
[[ "$glibc" =~ ^[0-9]+(\.[0-9]+)+$ ]] || die "unparseable GLIBC version '$glibc_token'"
lowest=$(printf '%s\n2.39\n' "$glibc" | sort -V | head -1)
[ "$lowest" = "$glibc" ] || die "binary requires GLIBC_$glibc but v0.1.0 supports at most 2.39"
printf 'toolchain: %s / %s\n' "$(rustc --version)" "$(cargo --version)"
printf 'glibc: max required GLIBC_%s (ceiling 2.39)\n' "$glibc"
ldd "$binary" | sed 's/^/dependency: /'

# --- 6. Fresh staging with an explicit allowlist ------------------------------
name="opendumper-$version-$target"
staging=$(mktemp -d "${TMPDIR:-/tmp}/opd-release.XXXXXX")
package="$staging/$name"
mkdir -p "$package/bin" "$package/share/doc/opendumper"
install -m 755 "$binary" "$package/bin/opendumper"
install -m 644 README.md LICENSE CHANGELOG.md "$package/share/doc/opendumper/"

# --- 7. Archive and verify its exact contents --------------------------------
archive="$staging/$name.tar.gz"
# Deterministic archive: sorted names, fixed owner and mtime (the commit
# timestamp), and gzip without a name/timestamp header.
epoch=$(git show -s --format=%ct "$approved_sha")
tar --sort=name --mtime="@$epoch" --owner=0 --group=0 --numeric-owner \
    --pax-option=exthdr.name=%d/PaxHeaders/%f,delete=atime,delete=ctime \
    -C "$staging" -cf - "$name" | gzip -n > "$archive"
expected_entries=$(printf '%s\n' \
    "$name" "$name/bin" "$name/bin/opendumper" "$name/share" \
    "$name/share/doc" "$name/share/doc/opendumper" \
    "$name/share/doc/opendumper/CHANGELOG.md" \
    "$name/share/doc/opendumper/LICENSE" \
    "$name/share/doc/opendumper/README.md" | sort)
actual_entries=$(tar -tzf "$archive" | sed 's:/$::' | sort)
[ "$actual_entries" = "$expected_entries" ] || {
    printf 'expected:\n%s\nactual:\n%s\n' "$expected_entries" "$actual_entries" >&2
    die "archive contents differ from the allowlist"
}
if tar -tzf "$archive" | grep -Eq '^/|(^|/)\.\.(/|$)|(^|/)\.'; then
    die "archive contains an unsafe path"
fi

# --- 8. Publish without replacing anything -----------------------------------
out="dist/v$version-${approved_sha:0:12}"
mkdir -p dist
mkdir "$out" || die "$out already exists; move it away instead of overwriting"
cleanup_out() { rm -f "$out/$name.tar.gz" "$out/SHA256SUMS"; rmdir "$out" 2>/dev/null || true; }
if ! cp "$archive" "$out/$name.tar.gz"; then cleanup_out; die "cannot copy the archive"; fi
if ! ( cd "$out" && sha256sum "$name.tar.gz" > SHA256SUMS ); then cleanup_out; die "cannot write SHA256SUMS"; fi
if ! ( cd "$out" && sha256sum -c SHA256SUMS ); then cleanup_out; die "checksum verification failed"; fi

printf 'artifact: %s\n' "$out/$name.tar.gz"
printf 'checksum: %s\n' "$(cut -d' ' -f1 "$out/SHA256SUMS")"
printf 'size:     %s bytes\n' "$(stat -c %s "$out/$name.tar.gz")"
