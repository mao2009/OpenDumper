# OpenDumper v0.1.0

> 状態: v0.1.0 リリース候補。公開予定日: **2026-12-21 (JST)**。公開は Owner の個別承認後。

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
test -f "$archive"             # ダウンロード済みであること
test -f "$sums"                # SHA256SUMS 欠落は中止
pattern=${archive//./\\.}       # 正規表現のメタ文字をエスケープ
grep -E "^[0-9a-f]{64}  ${pattern}\$" "$sums" | sha256sum -c --strict -
extract=$(mktemp -d)
staged=""
cleanup() { [ -z "$staged" ] || rm -f "$staged"; rm -rf "$extract"; }
trap cleanup EXIT
tar -xzf "$archive" -C "$extract"                # 展開失敗は中止
src="$extract/opendumper-$version-x86_64-unknown-linux-gnu/bin/opendumper"
test -x "$src"
mkdir -p "$HOME/.local/bin"
# 同じファイルシステム上に一意な一時名で置き、実行確認後にだけ置換する。
staged=$(mktemp "$HOME/.local/bin/.opendumper.XXXXXX")
install -m 755 "$src" "$staged"
"$staged" --version | grep -qx "opendumper $version"   # 実行不能・非ゼロ・不一致は中止
"$staged" --help >/dev/null                            # 非ゼロは中止
mv "$staged" "$HOME/.local/bin/opendumper"            # すべて成功した後だけ置換
staged=""
trap - EXIT
rm -rf "$extract"
```
<!-- install-procedure-end -->

If `~/.local/bin` is not on `PATH`, add it in your shell profile. No root
privileges are required for this per-user install.

## Build from source

Requires Rust 1.88 or newer:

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

## Verification

- Required CI: Rust (fmt, clippy, test, build), MSRV 1.88, cargo deny, cargo
  audit and the Analyzers.
- 218 automated tests, including an independent audio-range oracle for the
  track boundaries.
- Real saved PC Engine media verified read-only through the full CLI path
  (no optical drive access), and an external libcdio CUE/BIN read matched
  36,642,984 audio samples with 0 differences.
- Basic real-media acceptance (not full F4 completion): PC Engine CD-ROM² and
  PlayStation (SLPS-01294) were dumped and identified by OpenDumper; the Owner
  confirmed basic emulator boot/control and playback in Geargrafx /
  DuckStation.
- Confirmed by OpenDumper checks: PCE CD-DA data conversion and reversal, and
  an external libcdio read of 36,642,984 samples with 0 differences.
- **Not verified**: whether the PCE BGM source is CD-DA, quantitative playback
  comparison, PS1 CD-DA mixed media and burning/write compatibility.

## Verification status

- Verified: PCE Mixed Mode and PS1 data-only basic dump/identify/emulator
  acceptance; TOC/BIN and CUE/BIN output; PCE CD-DA conversion reversibility;
  external libcdio comparison.
- Not verified (deferred by the Owner, tracked in Issue #41): PS1 CD-DA mixed
  media, PCE BGM source kind and quantitative comparison, write compatibility,
  subchannel integrity, multiple drives, clean OS environment, Aaru/Redumper
  comparison.
- Not implemented: CHD, C2 detection, audio offset correction, Redump matching,
  manual/automatic file naming, web metadata, music-CD ripping, MCP server, GUI.

Quality remains `READ_COMPLETE`, not `VERIFIED`. A deferral is not a
verification success.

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

- Little-endian PCM is the intended consumer convention. Basic emulator
  playback was confirmed by the Owner, but quantitative comparison,
  burning/write compatibility and PS1 CD-DA mixed media are unverified
  (F4, Issue #41).
- `--subchannel` cannot be combined with `bin-cue`.
- PlayStation real media is verified for one data-only disc; PS1 CD-DA
  mixed-mode media is unverified.
- No CHD, FLAC/MP3, music metadata or DVD support.
- Directory commit is not atomic against a process kill (Issue #9).

## License

MIT. See `LICENSE`. GPL external tools such as cdrdao are not bundled.
