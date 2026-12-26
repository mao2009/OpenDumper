---
title: "Install"
description: "One-command install of OpenDumper on Linux x86_64, with version pinning, updates, uninstall, dependencies and troubleshooting."
---

OpenDumper is distributed as a portable archive on GitHub Releases. The
installer downloads the latest stable release, verifies its SHA-256 checksum and
installs `opendumper` into `$HOME/.local/bin` without `sudo`.

:::caution[Platform support]
The installer supports **Linux x86_64 only**, matching the published assets. The
prebuilt binary requires **glibc 2.39 or newer**. Other operating systems and
architectures are rejected before anything is installed.
:::

## One-command install

```sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | sh
```

The code blocks on this site have a copy button. The installer never prompts,
so it is safe for scripts and AI agents.

### Inspect before running

Piping a downloaded script into a shell gives it full control as your user. To
read it first:

```sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh -o install.sh
less install.sh
sh install.sh
```

The installer source is [`install.sh`](https://github.com/mao2009/OpenDumper/blob/main/install.sh)
in the repository.

## Options

All options are environment variables:

| Variable | Purpose |
| --- | --- |
| `OPENDUMPER_VERSION` | Stable version to install, for example `0.1.0`. Default: latest stable release. A leading `v` is accepted. |
| `OPENDUMPER_INSTALL_DIR` | Absolute install directory. Default: `$HOME/.local/bin`. |
| `OPENDUMPER_NONINTERACTIVE` | Accepted for compatibility; the installer never prompts. |
| `OPENDUMPER_DRY_RUN` | Resolve the release and print the plan without downloading or changing files. |
| `OPENDUMPER_FORCE` | Replace an unknown existing file at the target path, or reinstall the same version. |

Values `1/0`, `true/false`, `yes/no` and `on/off` are accepted for the boolean
variables.

```sh
# Pin a version
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | OPENDUMPER_VERSION=0.1.0 sh

# Install somewhere else
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | OPENDUMPER_INSTALL_DIR="$HOME/bin" sh

# Show what would happen
OPENDUMPER_DRY_RUN=1 sh install.sh
```

## Update, downgrade and reinstall

Run the same command again. The installer identifies the existing file from its
content hash and a small advisory metadata file (never by executing it), holds a
per-directory lock, replaces the binary atomically and keeps the existing one if
downloading, verification or the staged binary check fails; if the post-install
check fails, it restores the previous binary.

An installation made by hand, without metadata, is migrated with
`OPENDUMPER_FORCE=1` once. After that, updates and downgrades work without it.

```sh
# Update to the latest stable release
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | sh

# Explicit downgrade or reinstall
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | OPENDUMPER_VERSION=0.1.0 OPENDUMPER_FORCE=1 sh
```

Draft and pre-release versions are never selected automatically. Only stable
versions of the form `X.Y.Z` are accepted. If GitHub is unavailable, or a
release, asset or checksum is missing, the installer stops instead of falling
back to another version.

## PATH

If `$HOME/.local/bin` is not on `PATH`, the installer prints instructions but
**does not modify your shell profile**:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

Add that line to your shell profile yourself if you want it permanently.

## Uninstall

The installer writes the binary and a small metadata file, so uninstalling is a
file removal:

```sh
rm "$HOME/.local/bin/opendumper" "$HOME/.local/bin/.opendumper.install"
rm -f "$HOME/.local/bin/.opendumper.lock"
```

If you installed to a custom directory, remove `$OPENDUMPER_INSTALL_DIR/opendumper`.
Temporary files are deleted on exit, including on failure.

## Runtime dependencies

The OpenDumper binary installs independently of these tools. Missing tools are
reported as warnings, never installed automatically.

| Tool | Needed for | Notes |
| --- | --- | --- |
| `cdrdao` 1.2.x | `dump` | Required to read discs. |
| `toc2cue` | `dump --format bin-cue` | Usually shipped with cdrdao. |

The installer never runs `sudo`, installs packages, changes user groups, edits
udev rules or touches optical-drive permissions. Install cdrdao yourself:

```sh
# Debian / Ubuntu
sudo apt install cdrdao

# Fedora / Nobara
sudo dnf install cdrdao

# Arch Linux
sudo pacman -S cdrdao

# openSUSE
sudo zypper install cdrdao
```

Package names follow each distribution's cdrdao package. If your distribution
differs, use its package search.

Drive access may require your user to be in the `cdrom` group or an equivalent
permission; see [Getting Started](/OpenDumper/getting-started/) before changing
anything.

## AI agents and MCP

The installer is designed for non-interactive use: no prompts, no GUI, no
`sudo`, a pinnable version, stable exit codes and clear stderr messages. It is
idempotent, so retrying is safe.

```text
0 success (including already installed)   6 SHA-256 mismatch
1 unexpected error                        7 install/permission/conflict
2 invalid usage or environment            8 invalid or unsafe archive
3 unsupported OS or architecture          9 binary verification failed
4 network or GitHub error                10 another install holds the lock
5 release/asset/checksum missing
```

The MCP server is **not implemented** in v0.1.0 (`opendumper mcp serve` returns
`NOT_IMPLEMENTED`), so there is no MCP client configuration to add yet. When it
ships, the stdio configuration will be documented here and in the
[MCP Reference](/OpenDumper/mcp-reference/).

## Troubleshooting

| Symptom (exit code) | Cause and fix |
| --- | --- |
| `unsupported operating system` / `unsupported CPU architecture` (3) | Only Linux x86_64 has published assets. Nothing was installed. |
| `network error`, HTTP 403/429/5xx (4) | Check connectivity or a proxy, wait for a rate limit to reset, retry. |
| `not found (HTTP 404)` (5) | The release, asset or `SHA256SUMS` does not exist for that version. Check the version or the [Releases page](https://github.com/mao2009/OpenDumper/releases). |
| `SHA-256 mismatch` (6) | The download is corrupt or was modified. Retry; report it if it persists. The existing binary is untouched. |
| `install directory ... not writable` (7) | Choose `OPENDUMPER_INSTALL_DIR` you can write to. |
| `refusing to overwrite` (7) | A different file is at the target path. Keep it, or set `OPENDUMPER_FORCE=1` if you are sure. |
| `invalid or unsafe archive` (8) | The archive failed validation. Do not retry with a modified archive; report it. |
| binary verification failed (9) | Wrong glibc, corrupt binary, a hang (20 s limit) or wrong architecture. Before replacement the existing installation is unchanged; after replacement the installer restores the backup, or reports where the backup was kept. |
| another installation holds the lock (10) | Another `install.sh` is using the same install directory. Retry when it finishes; the lock is released automatically even after a crash. |

## Security

- Downloads use HTTPS with certificate verification; the installer never
  disables TLS checks.
- The SHA-256 checksum from the release's `SHA256SUMS` is verified before
  extraction, and installation is aborted if it is missing or mismatched.
- Archives are inspected before extraction: absolute paths, `..` traversal,
  links, devices and unexpected top-level entries are rejected.
- The existing target is **never executed**, even with `OPENDUMPER_FORCE=1` or in
  a dry run. It is identified by SHA-256 and metadata whose hash is checked
  against the actual file.
- The binary is staged next to the target and only replaces it after bounded
  (`timeout`) `--version` and `--help` checks. A per-directory `flock` serialises
  concurrent installs.
- The installer writes the binary plus advisory metadata
  (`.opendumper.install`) and leaves an empty `.opendumper.lock`.

`curl | sh` detects HTTP errors through `curl -f`, but a connection cut in the
middle of the transfer cannot be detected completely: the shell stops on a
syntax error, but a cut at a command boundary may run a prefix of the script.
For important environments, download, read and then run it.

SHA-256 verification confirms integrity against the published checksum; it does
not independently prove who published the release. Cryptographic signatures,
Sigstore and GitHub Artifact Attestations are not provided yet. Report security
issues as described in [the security policy](https://github.com/mao2009/OpenDumper/blob/main/SECURITY.md).
