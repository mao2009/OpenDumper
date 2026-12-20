# OpenDumper v0.1.0

> 状態: リリース候補。正式公開は Owner の承認後で、日付は公開時に確定する。

OpenDumper v0.1.0 is the first MVP release: a Linux CLI that preserves optical
discs through cdrdao and writes either TOC/BIN or validated CUE/BIN artifacts.

## Highlights

- **Two output formats**: `dump --format bin-toc` (TOC + raw BIN) and
  `dump --format bin-cue` (CUE + BIN via `toc2cue`).
- **CD-DA audio conversion**: audio tracks are converted from cdrdao's
  big-endian byte order to little-endian 16-bit PCM. Data tracks are left
  untouched and the conversion is verified to be reversible.
- **Validated CUE**: track count, mode, start position and pregap are compared
  against the TOC, and the final CUE is re-checked next to the staged BIN
  before anything is committed.
- **Safe outputs**: an existing output path is never overwritten and a failed
  dump does not commit a final artifact. See "Error handling and crash safety".
- **Platform identification**: PC Engine CD-ROM² and PlayStation are detected
  from the dumped image (`inspect --input` accepts TOC/BIN or CUE/BIN).
- **Machine-readable output**: `--json` follows a documented, tested contract.

## Requirements

- Linux, x86_64.
- glibc 2.39 or newer for the published binary (it references symbols up to
  `GLIBC_2.39`). Older glibc cannot load the binary; other distributions are
  **not verified**.
- cdrdao 1.2.x for `dump`.
- toc2cue (from the cdrdao package) for `--format bin-cue`.

## Distribution

The planned binary distribution is a portable archive on GitHub Releases:

```text
opendumper-0.1.0-x86_64-unknown-linux-gnu.tar.gz
SHA256SUMS
```

`SHA256SUMS` is published with the archive. Not provided: deb/rpm packages,
architectures other than x86_64, cryptographic signatures and an SBOM.

## Install the binary

Bash. Every step stops on failure; the binary is replaced only after the
checksum, extraction and staging all succeed.

<!-- install-procedure-start -->
```bash
set -euo pipefail
version=0.1.0                   # 検証する Release に合わせる
archive="opendumper-$version-x86_64-unknown-linux-gnu.tar.gz"
sums=SHA256SUMS
gh release download "v$version" --pattern "$archive" --pattern "$sums"
test -f "$archive"
test -f "$sums"
grep -Eq "^[0-9a-f]{64}  ${archive}\$" "$sums"
sha256sum -c --strict "$sums"
extract=$(mktemp -d)
trap 'rm -rf "$extract"' EXIT
tar -xzf "$archive" -C "$extract"
src="$extract/opendumper-$version-x86_64-unknown-linux-gnu/bin/opendumper"
test -x "$src"
mkdir -p "$HOME/.local/bin"
staged="$HOME/.local/bin/.opendumper.new"
install -m 755 "$src" "$staged"
mv "$staged" "$HOME/.local/bin/opendumper"
"$HOME/.local/bin/opendumper" --version
"$HOME/.local/bin/opendumper" --help >/dev/null
rm -rf "$extract"
trap - EXIT
```
<!-- install-procedure-end -->

If `~/.local/bin` is not on `PATH`, add it in your shell profile. No root
privileges are required for this per-user install.

## Build from source

Requires Rust 1.88 or newer:

```bash
set -euo pipefail
target=x86_64-unknown-linux-gnu
cargo build --release --locked --target "$target"
mkdir -p "$HOME/.local/bin"
install -m 755 "target/$target/release/opendumper" "$HOME/.local/bin/opendumper"
"$HOME/.local/bin/opendumper" --version
```

## Verification

- Required CI: Rust (fmt, clippy, test, build), MSRV 1.88, cargo deny, cargo
  audit and the Analyzers.
- 218 automated tests, including an independent audio-range oracle and
  mutation-tested boundaries.
- Real saved PC Engine media verified read-only through the full CLI path
  (no optical drive access), including an external libcdio CUE/BIN read.
- Playback/burning in real consumer software is **not yet verified**.

## Error handling and crash safety

- **Ordinary errors**: the final output directory is not committed. Backend or
  artifact-validation failures keep the work directory for diagnosis. CUE
  post-processing failures currently do not keep it (known follow-up).
- **Process kill or power loss**: `commit_directory` creates the destination
  and then copies into it, so an interrupted copy can leave an incomplete
  directory at the final path. Atomic visibility is not guaranteed; this is
  tracked in Issue #9 (CR-62). A completed directory is not reported as
  verified data.

## Known issues

- Little-endian PCM is the intended consumer convention, but playback and
  burning in real consumer software is still unverified (F4, Issue #41).
- `--subchannel` cannot be combined with `bin-cue`.
- PlayStation real media is unverified.
- No CHD, FLAC/MP3, music metadata or DVD support.
- Directory commit is not atomic against a process kill (Issue #9).

## License

MIT. See `LICENSE`. GPL external tools such as cdrdao are not bundled.
