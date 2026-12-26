---
title: "Download"
description: "Download OpenDumper v0.1.0 for Linux x86_64, verify the checksum and install it."
---

OpenDumper v0.1.0 is a Linux x86_64 CLI. The binary distribution is a portable
archive published on GitHub Releases together with a checksum file.

- [All releases](https://github.com/mao2009/OpenDumper/releases)
- [v0.1.0 release](https://github.com/mao2009/OpenDumper/releases/tag/v0.1.0)

## v0.1.0 assets

| Asset | Purpose |
| --- | --- |
| `opendumper-0.1.0-x86_64-unknown-linux-gnu.tar.gz` | Portable archive containing `bin/opendumper` |
| `SHA256SUMS` | SHA-256 checksums for the release assets |

Not provided in v0.1.0: deb package, rpm package, cryptographic signatures,
SBOM, crates.io package, Windows build, macOS build, architectures other than
x86_64. The v0.1.0 GitHub Release publishes only the two assets in the table
above.

:::caution[glibc requirement]
The prebuilt binary requires **glibc 2.39 or newer** on Linux x86_64. Older glibc
cannot load it. Other Linux distributions are not verified; development and
verification were done on Zorin OS 18.2 x86_64.
:::

## One-command install

The installer selects the latest stable release for your platform, verifies its
SHA-256 checksum and installs to `$HOME/.local/bin` without `sudo`:

```sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | sh
```

See [Install](/OpenDumper/install/) for version pinning, updates, uninstall,
dependencies and troubleshooting. The manual procedure below remains the
verified procedure from the v0.1.0 release notes.

## Install the prebuilt binary

The procedure below is the verified install procedure from the v0.1.0 release notes.
It stops on the first failure and replaces an existing binary only after the
checksum, extraction, staging and a version check all succeed. The example uses the
GitHub CLI (`gh`) to download the assets; if you download them from the Releases
page instead, skip only the `gh release download` line and keep the setup lines
that enable `set -euo pipefail` and set `version`.

```bash
set -euo pipefail
version=0.1.0                   # match the release you are verifying
archive="opendumper-$version-x86_64-unknown-linux-gnu.tar.gz"
sums=SHA256SUMS
gh release download "v$version" --repo mao2009/OpenDumper --pattern "$archive" --pattern "$sums"
test -f "$archive"             # the archive was downloaded
test -f "$sums"                # abort if SHA256SUMS is missing
pattern=${archive//./\\.}       # escape regex metacharacters
grep -E "^[0-9a-f]{64}  ${pattern}\$" "$sums" | sha256sum -c --strict -
extract=$(mktemp -d)
staged=""
cleanup() { [ -z "$staged" ] || rm -f "$staged"; rm -rf "$extract"; }
trap cleanup EXIT
tar -xzf "$archive" -C "$extract"                # abort if extraction fails
src="$extract/opendumper-$version-x86_64-unknown-linux-gnu/bin/opendumper"
test -x "$src"
mkdir -p "$HOME/.local/bin"
# Stage under a unique temporary name on the same filesystem, then replace only
# after the staged binary runs.
staged=$(mktemp "$HOME/.local/bin/.opendumper.XXXXXX")
install -m 755 "$src" "$staged"
"$staged" --version | grep -qx "opendumper $version"   # abort if it cannot run or mismatches
"$staged" --help >/dev/null                            # abort on a non-zero exit
mv "$staged" "$HOME/.local/bin/opendumper"            # replace only after everything succeeded
staged=""
trap - EXIT
rm -rf "$extract"
```

If `~/.local/bin` is not on `PATH`, add it in your shell profile. No root privileges
are required for this per-user install.

## Build from source

Building requires Rust 1.88 or newer (MSRV) with Rust Edition 2024 and Linux for the
platform backend.

```bash
set -euo pipefail
target=x86_64-unknown-linux-gnu
version=$(awk '/^\[workspace.package\]/{f=1;next} /^\[/{f=0} f && /^version = /{gsub(/[",]/,"",$3);print $3;exit}' Cargo.toml)
cargo build --release --locked --target "$target"
mkdir -p "$HOME/.local/bin"
staged=$(mktemp "$HOME/.local/bin/.opendumper.XXXXXX")
trap 'rm -f "$staged"' EXIT
install -m 755 "target/$target/release/opendumper" "$staged"
"$staged" --version | grep -qx "opendumper $version"
"$staged" --help >/dev/null
mv "$staged" "$HOME/.local/bin/opendumper"
trap - EXIT
"$HOME/.local/bin/opendumper" --version
```

## Runtime dependencies

OpenDumper does not bundle cdrdao or toc2cue. Install them separately with your
distribution's package manager:

- **cdrdao 1.2.x** is required for `dump`.
- **toc2cue** (from the cdrdao package) is required for `dump --format bin-cue`.

```sh
# Debian/Ubuntu example
sudo apt install cdrdao
```

See [Getting Started](/OpenDumper/getting-started/) for drive permissions and a first
dump, and the [v0.1.0 release notes](https://github.com/mao2009/OpenDumper/blob/main/docs/release-notes-v0.1.0.md)
for the complete release statement.
