---
title: "Supported Formats"
description: "Media, platforms, output formats and audio handling supported by OpenDumper v0.1.0."
---

This page separates what the code can do from what has actually been verified on real
media. A capability is never labelled available just because it is planned.

## Status labels

| Label | Meaning |
| --- | --- |
| **Implemented** | The code path exists and is covered by automated tests. |
| **Real-media verified** | Exercised on at least one physical disc, with the result recorded in `docs/mvp.md`. |
| **Real-media unverified** | Implemented, but not exercised on a physical disc. |
| **Experimental** | Available, but its output is not validated and may change. |
| **Planned** | Not implemented; described in the design or roadmap only. |
| **Not supported** | Outside the current scope. |

## Input media

| Media | Status | Notes |
| --- | --- | --- |
| CD-ROM (data track) | **Implemented**, **Real-media verified** | PlayStation SLPS-01294 data-only disc, and the data tracks of the PC Engine disc. |
| CD-DA (audio-only disc) | **Implemented**, **Real-media unverified** | Audio tracks in a Mixed Mode disc were handled, but a standalone audio CD was not verified. |
| Mixed Mode CD | **Implemented**, **Real-media verified** | PC Engine CD-ROM² disc with 5 tracks. |
| DVD / Blu-ray | **Not supported** | CD-family media only. |
| PS2 | **Not supported** | No PS2 media handling or platform identification. |
| GD-ROM | **Not supported** | - |

Only CD-family media is in scope. The drive must be an MMC-compliant CD reader.

## Platform identification

`inspect --input` reads only the sectors needed to identify a platform. It accepts
TOC/BIN or CUE/BIN. Identification failure does not fail a dump.

| Platform | Status | Evidence |
| --- | --- | --- |
| PC Engine CD-ROM² | **Implemented**, **Real-media verified** | Identified on a real Mixed Mode disc. Signature: `PC Engine CD-ROM SYSTEM` at user-data offset `0x20` of LBA 1. |
| PlayStation | **Implemented**, **Real-media verified** for one data-only disc | SLPS-01294 identified from the ISO 9660 root `SYSTEM.CNF;1` with `BOOT ... cdrom:`. PS1 CD-DA mixed media is **Real-media unverified**. |
| Unknown platform | **Implemented** | Reported as `UNKNOWN`; the dump is still successful. |

The result also reports `media_type`, `status`, `evidence` and a detector version.
Platform identification does not change the quality state of a dump.

## Output formats

| Format | Command | Status | Notes |
| --- | --- | --- | --- |
| TOC + raw BIN | `dump --format bin-toc` | **Implemented**, **Real-media verified** | Default. Produces `disc.toc` and `disc.bin`. |
| CUE + BIN | `dump --format bin-cue` | **Implemented**, **Real-media verified** | Uses `toc2cue`; the CUE is validated against the TOC for track count, mode, start position and pregap. Produces `disc.cue` and `disc.bin`. |
| CHD | `dump --format chd` | **Not supported** | Returns `NOT_IMPLEMENTED` (exit 3). |
| ISO | - | **Not supported** | No ISO output. |
| FLAC / MP3 | - | **Not supported** | No compressed audio output or music metadata. |

## Audio handling

| Capability | Status | Notes |
| --- | --- | --- |
| CD-DA to little-endian PCM (CUE output) | **Implemented**, **Real-media verified** | cdrdao writes big-endian audio; with `--format bin-cue` OpenDumper converts 16-bit PCM samples to little-endian. The default `--format bin-toc` keeps cdrdao's original bytes. Data tracks are preserved byte for byte. |
| Reversibility | **Implemented**, verified by tests and on the PC Engine disc | Converting back reproduces the original audio data. |
| Playback on emulators | **Real-media verified** (Owner-confirmed) | Basic boot, control and playback in Geargrafx and DuckStation. |
| Quantitative playback comparison | **Real-media unverified** | Not performed. Whether the PC Engine BGM source is CD-DA is also unconfirmed. |
| Audio offset correction | **Not supported** | Offset is uncorrected and accepted as a known limitation. |

:::note[What little-endian means]
`disc.bin` from CUE output contains audio as little-endian 16-bit PCM, the usual
consumer convention. Data tracks keep their original byte order.
:::

## Subchannel

| Capability | Status | Notes |
| --- | --- | --- |
| `--subchannel` with `bin-toc` | **Experimental** | The read is requested, but subchannel content is not validated. |
| `--subchannel` with `bin-cue` | **Not supported** | Rejected early: subchannel cannot be represented in CUE/BIN. |

## Drive and error capabilities

| Capability | Status |
| --- | --- |
| C2 error detection | **Not supported** |
| Redump DAT matching | **Not supported** |
| Aaru / Redumper backends | **Planned** (not started) |
| SCSI replay | **Planned** (deferred by the Owner) |
| Advanced TOC grammar | **Planned** (follow-up issues) |

The integrated dumping backend is **cdrdao**. It is not Aaru or Redumper.

## What a successful dump proves

Quality `READ_COMPLETE` means the backend exited successfully and basic artifact
checks passed: TOC tracks and references, BIN existence, size, 2352-byte alignment
and a minimum size. It does **not** prove that every sector is correct, that C2 errors
are absent, that subchannel data is complete, or that the image matches an external
reference. `READ_COMPLETE` is not `VERIFIED`.

See [Compatibility](/OpenDumper/compatibility/) for the quality states and known
limitations, and [CLI Reference](/OpenDumper/cli-reference/) for every option.
