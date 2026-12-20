#!/usr/bin/env bash
# Build and package one release artifact from an Owner-approved commit.
#
# Usage:
#   APPROVED_SHA=<full main commit SHA> tools/release/package.sh
#
# Environment:
#   APPROVED_SHA  Required. Full SHA approved by the Owner; must be origin/main
#                 and the current HEAD.
#   TARGET        Optional. Defaults to x86_64-unknown-linux-gnu.
#
# The package is written to dist/v<version>-<short sha>/ and never replaces an
# existing directory. Staging always happens in a fresh temporary directory.
set -euo pipefail
export LC_ALL=C

die() { printf 'package: %s\n' "$*" >&2; exit 1; }

repo_root=$(git rev-parse --show-toplevel)
cd "$repo_root"

approved_sha=${APPROVED_SHA:-}
[ -n "$approved_sha" ] || die "APPROVED_SHA must be the Owner-approved full commit SHA"
target=${TARGET:-x86_64-unknown-linux-gnu}

# --- 1. Pin the source -------------------------------------------------------
[ -z "$(git status --porcelain)" ] || die "working tree is not clean"
approved_sha=$(git rev-parse --verify "$approved_sha^{commit}") || die "approved SHA does not exist"
[ "$(git rev-parse HEAD)" = "$approved_sha" ] || die "HEAD != APPROVED_SHA"
[ "$(git rev-parse origin/main)" = "$approved_sha" ] || die "origin/main != APPROVED_SHA"
git merge-base --is-ancestor "$approved_sha" origin/main || die "APPROVED_SHA is not on main"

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
    die "tag v$version already exists"
fi

# --- 3. Target and toolchain -------------------------------------------------
host=$(rustc -vV | sed -n 's/^host: //p')
[ "$host" = "$target" ] || die "cross builds are not supported (host $host, target $target)"

# --- 4. Build ----------------------------------------------------------------
cargo build --workspace --release --locked --target "$target"
binary="target/$target/release/opendumper"
[ -x "$binary" ] || die "release binary was not produced"

# --- 5. Architecture and version of the actual binary ------------------------
case "$target" in
    x86_64-unknown-linux-gnu) expected_machine="Advanced Micro Devices X86-64" ;;
    *) die "no ELF machine expectation for $target" ;;
esac
file "$binary" | grep -q 'ELF 64-bit LSB' || die "binary is not a 64-bit LSB ELF"
machine=$(readelf -h "$binary" | sed -n 's/^[[:space:]]*Machine: *//p')
[ "$machine" = "$expected_machine" ] || die "ELF machine '$machine' != '$expected_machine'"
"$binary" --version | grep -qx "opendumper $version" || die "binary version != $version"
"$binary" --help >/dev/null

# --- 6. Fresh staging with an explicit allowlist ------------------------------
name="opendumper-$version-$target"
staging=$(mktemp -d "${TMPDIR:-/tmp}/opd-release.XXXXXX")
trap 'rm -rf "$staging"' EXIT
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
