# OpenDumper v0.1.0

OpenDumper v0.1.0 is the first MVP release: a Linux CLI that preserves optical
discs through cdrdao and writes either TOC/BIN or validated CUE/BIN artifacts.

## Highlights

- **Two output formats**: `dump --format bin-toc` (TOC + raw BIN) and
  `dump --format bin-cue` (CUE + BIN via `toc2cue`).
- **Correct CD-DA audio**: audio tracks are converted from cdrdao's big-endian
  byte order to little-endian 16-bit PCM. Data tracks are left untouched and
  the conversion is verified to be reversible.
- **Validated CUE**: track count, mode, start position and pregap are compared
  against the TOC before anything is committed.
- **Safe outputs**: an existing output path is never overwritten; failures do
  not commit a partial artifact; the work directory is kept for diagnosis when
  the backend or artifact validation fails.
- **Platform identification**: PC Engine CD-ROM² and PlayStation are detected
  from the dumped image (`inspect --input` accepts TOC/BIN or CUE/BIN).
- **Machine-readable output**: `--json` follows a documented, tested contract.

## Requirements

- Linux (the only supported platform in this release).
- cdrdao 1.2.x for `dump`.
- toc2cue (from the cdrdao package) for `--format bin-cue`.

## Install

Build from source with Rust 1.88 or newer:

```sh
cargo build --release --locked
install -m 755 target/release/opendumper ~/.local/bin/opendumper
```

No prebuilt binaries or packages are published yet.

## Verification

- Required CI: Rust (fmt, clippy, test, build), MSRV 1.88, cargo deny, cargo
  audit and the Analyzers.
- 218 automated tests, including an independent audio-range oracle and
  mutation-tested boundaries.
- Real saved PC Engine media verified read-only through the full CLI path
  (no optical drive access), including an external libcdio CUE/BIN read.

## Known issues

- Little-endian PCM is the intended consumer convention; playback and burning
  in real consumer software is still unverified (F4, Issue #41).
- `--subchannel` cannot be combined with `bin-cue`.
- PlayStation real media is unverified.
- No CHD, FLAC/MP3, music metadata or DVD support.
- Directory commit is not atomic against a process kill (Issue #9).

## License

MIT. See `LICENSE`. GPL external tools such as cdrdao are not bundled.
