---
title: "Changelog"
description: "Release history for OpenDumper, starting with v0.1.0 on 2026-12-21."
---

OpenDumper follows [Keep a Changelog](https://keepachangelog.com/) and Semantic
Versioning. Only released versions are listed here.

- [GitHub Releases](https://github.com/mao2009/OpenDumper/releases)
- [CHANGELOG.md](https://github.com/mao2009/OpenDumper/blob/main/CHANGELOG.md)
- [v0.1.0 release notes](https://github.com/mao2009/OpenDumper/blob/main/docs/release-notes-v0.1.0.md)

## v0.1.0 - 2026-12-21

The first MVP release: a Linux CLI that preserves optical discs through cdrdao and
writes TOC/BIN or validated CUE/BIN artifacts.

### Highlights

- **Two output formats**: `dump --format bin-toc` (TOC + raw BIN) and
  `dump --format bin-cue` (CUE + BIN via `toc2cue`).
- **CD-DA audio conversion** (CUE output only): with `--format bin-cue`, cdrdao's
  big-endian byte order is converted to little-endian 16-bit PCM. The default
  `--format bin-toc` keeps cdrdao's original bytes. Data tracks are untouched and
  the conversion is reversible.
- **Validated CUE**: track count, mode, start position and pregap are compared with
  the TOC, and the final CUE is re-checked next to the staged BIN before commit.
- **Safe outputs**: existing output paths are never overwritten, and a failed dump
  does not commit a final artifact.
- **Platform identification** for PC Engine CD-ROM² and PlayStation from TOC/BIN or
  CUE/BIN (`inspect --input`).
- **Machine-readable output** with a documented, tested `--json` contract.

### Added

- cdrdao-backed `dump` producing a TOC and one raw BIN.
- CUE/BIN output through a validated `toc2cue` conversion, with `--toc2cue PATH` and
  CUE-only `inspect --input` support.
- CD-DA audio conversion with byte-for-byte data-track preservation and a reversible
  transform.
- An independent audio-range oracle and rejection tests for unproven track boundaries,
  explicit-length mismatches, overlapping/odd/overflowing ranges, unaligned starts and
  unsupported TOC forms.
- Platform identification for PC Engine CD-ROM² and PlayStation from both TOC/BIN and
  CUE/BIN.
- JSON contract tests for `DumpResult`: `toc_path` is omitted for CUE output and
  `cue_path` is present.
- Basic real-media acceptance for a PC Engine CD-ROM² Mixed Mode disc (5 tracks) and a
  PlayStation disc (SLPS-01294, single MODE2 data track), with Owner-confirmed emulator
  boot and playback.

### Changed

- The TOC reference grammar is shared by all parsing paths and rejects duplicate
  offsets, offsets after values, extra values and unknown tokens.
- The final CUE is re-validated next to the staged BIN before commit.
- `--subchannel` with `--format bin-cue`, and `RW`/`RW_RAW` tracks in CUE output, are
  rejected explicitly. TOC/BIN subchannel behavior is unchanged.

### Fixed

- `bin-cue` accepts the cdrdao disc headers `CD_ROM`, `CD_DA` and `CD_I`.
- Work-directory cleanup failures are reported in `limitations` instead of being
  silently ignored.

### Known limitations

- Quality is `READ_COMPLETE`, not `VERIFIED`.
- Audio offset is uncorrected, C2 errors are not detected, and Redump DAT matching is
  not implemented.
- PS1 CD-DA mixed media and standalone CD-DA media are unverified.
- Subchannel content is not validated, and `--subchannel` cannot be combined with
  `bin-cue`.
- Whether the PCE BGM source is CD-DA, quantitative playback comparison, and
  burning/write compatibility are unverified.
- CHD output, music metadata, the MCP server and the GUI are not implemented.
- `commit_directory` does not guarantee atomic visibility if the process is killed
  while copying (tracked in Issue #9).
