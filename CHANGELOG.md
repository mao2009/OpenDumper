# Changelog

All notable changes to OpenDumper are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/) and versions follow SemVer.

## [Unreleased]

### Added

- One-command Linux installer `install.sh`, published at
  `https://mao2009.github.io/OpenDumper/install.sh` (#60). It supports version
  pinning, idempotent re-runs, updates and explicit downgrades, verifies the
  release SHA-256 checksum, validates the archive before extraction, replaces
  the binary atomically and never runs `sudo` or changes shell profiles.
- Offline installer tests (mocked `curl`, fixture archives) and an Install page
  on the official website.
- Installer hardening: an existing binary is never executed (identification by
  SHA-256 plus hash-checked metadata), a per-directory `flock`, bounded
  `--version`/`--help` checks, archive size/entry limits, `mv -T` replacement,
  and a transactional backup/rollback that is restored on signals.
- `docs/platform-support.md`: Linux First / Cross-platform by Design policy and
  the WSL2, Windows and macOS backlog (not supported, not verified).

## [0.1.0] - 2026-12-21

First MVP release.

### Added

- cdrdao-backed `dump` producing a TOC and one raw BIN (`--format bin-toc`).
- CUE/BIN output (`--format bin-cue`) via a validated `toc2cue` conversion,
  with `--toc2cue PATH` and CUE-only `inspect --input` support (#37, #40).
- CD-DA audio conversion from cdrdao big-endian to little-endian 16-bit PCM.
  Data tracks are preserved byte for byte and the conversion is reversible.
- An independent audio-range oracle and rejection tests for unproven track
  boundaries, explicit-length mismatches, overlapping/odd/overflowing ranges,
  unaligned starts and unsupported TOC forms.
- Platform identification for PC Engine CD-ROM² and PlayStation from both
  TOC/BIN and CUE/BIN.
- JSON contract tests for `DumpResult`: `toc_path` is omitted for CUE output
  and `cue_path` is present.
- Basic real-media acceptance (not full F4 completion): PC Engine CD-ROM²
  (Mixed Mode, 5 tracks) and PlayStation (SLPS-01294, single MODE2 data track)
  were dumped to CUE/BIN and identified by OpenDumper; the Owner confirmed
  basic emulator boot/control and playback in Geargrafx / DuckStation.
  Confirmed by OpenDumper checks: DATA tracks compared byte for byte, the PCE
  CD-DA conversion was reversible, and an external libcdio read matched
  36,642,984 audio samples with 0 differences. Not verified: whether the PCE
  BGM source is CD-DA, quantitative playback comparison, PS1 CD-DA mixed media
  and write compatibility.

### Changed

- The TOC reference grammar is shared by all TOC parsing paths and rejects
  duplicate offsets, offsets after values, extra values and unknown tokens.
- The final CUE is re-validated next to the staged BIN before it is committed,
  so a CUE that only resolved through a work-directory symlink is refused.
- `--subchannel` with `--format bin-cue`, and `RW`/`RW_RAW` tracks in CUE
  output, are rejected explicitly. TOC/BIN subchannel behavior is unchanged.

### Fixed

- `bin-cue` accepts the cdrdao disc headers `CD_ROM`, `CD_DA` and `CD_I`.
- Work-directory cleanup failures are reported in `limitations` instead of
  being silently ignored.

### Known limitations

- Little-endian PCM is the intended consumer convention. Basic emulator
  playback was confirmed by the Owner, but quantitative comparison,
  burning/write compatibility and PS1 CD-DA mixed media are unverified
  (F4, Issue #41).
- `--subchannel` cannot be combined with `bin-cue`; subchannel content is not
  validated for `bin-toc`.
- PlayStation real media was verified for one data-only disc; PS1 CD-DA
  mixed-mode media is not verified.
- The PCE BGM source being CD-DA, quantitative playback comparison, writing
  compatibility, audio offset correction, C2 error reporting, Redump matching,
  CHD output and music metadata are not verified or not implemented.
- `commit_directory` does not guarantee atomic visibility if the process is
  killed while copying (CR-62, tracked in Issue #9).
