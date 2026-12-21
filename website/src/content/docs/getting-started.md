---
title: "Getting Started"
description: "Install OpenDumper, check your drive, dump a disc, inspect the image and troubleshoot common errors."
---

This page follows the v0.1.0 MVP usage in `docs/mvp.md`. Every command below is
implemented unless it is explicitly marked otherwise.

## Prerequisites

| Requirement | Notes |
| --- | --- |
| Linux x86_64 | Development and verification were done on Zorin OS 18.2 x86_64. Other distributions are not verified. |
| glibc 2.39+ | Only for the prebuilt binary. |
| Rust 1.88+ | Only to build from source (MSRV, Rust Edition 2024). |
| cdrdao 1.2.x | Required for `dump`. Not bundled. |
| toc2cue | Required for `dump --format bin-cue`; it ships with cdrdao. |
| Optical drive | MMC-compliant CD reader. One drive was tested: `hp HLDS DVDRW GUD1N (LD04)` at `/dev/sr0`. |
| Drive permission | Your user must be able to read the device (for example, via the `cdrom` group). Root is not required. |

Supported media are CD-ROM, CD-DA and Mixed Mode CD. DVD/Blu-ray are not supported.
See [Download](/OpenDumper/download/) for the release assets and the verified install
procedure.

## Install

Install the prebuilt archive from [Download](/OpenDumper/download/), or build from
source:

```sh
set -euo pipefail
git clone https://github.com/mao2009/OpenDumper.git
cd OpenDumper
cargo build --release --locked
mkdir -p "$HOME/.local/bin"
install -m 0755 target/release/opendumper "$HOME/.local/bin/opendumper"
```

Make sure `$HOME/.local/bin` is on `PATH`, then check the binary:

```sh
command -v opendumper
opendumper --version
```

OpenDumper does not modify your shell configuration. If the directory is missing
from `PATH`, add `export PATH="$HOME/.local/bin:$PATH"` to your shell profile yourself.

## Install cdrdao and toc2cue

cdrdao is a separate GPL program and is not bundled with OpenDumper. Install it with
your distribution's package manager:

```sh
# Debian/Ubuntu example
sudo apt install cdrdao
```

`toc2cue` is part of the cdrdao package. `dump --format bin-toc` needs only cdrdao;
`dump --format bin-cue` needs both.

## Drive permissions

```sh
ls -l /dev/sr0
id
```

If `/dev/sr0` is owned by `root:cdrom` with mode `660`, add your user to the `cdrom`
group and log in again:

```sh
sudo usermod -aG cdrom "$USER"
```

Do not change udev rules unless you have a specific reason.

## Check the environment

```sh
opendumper doctor
opendumper drives
```

`doctor` prints `PASS`, `WARN`, `FAIL` or `SKIP` for each check. In v0.1.0,
`device-read` and `mcp-server` are shown as `SKIP` even when a drive works; this is a
known display limitation. Confirm actual readability with `drives` and a dump.

## Dump a disc

```sh
mkdir -p "$HOME/dumps"
opendumper dump \
  --drive /dev/sr0 \
  --format bin-toc \
  --output "$HOME/dumps/game-01" \
  --allow-root "$HOME/dumps"
```

Common options:

| Option | Meaning |
| --- | --- |
| `--drive PATH` | Drive to read. Default: `/dev/sr0`. |
| `--format bin-toc\|bin-cue` | Output image format. Default: `bin-toc`. `chd` is not implemented. |
| `--output DIR` | New output directory. An existing path is rejected. |
| `--allow-root PATH` | Trusted root under which output is allowed. Default: the current directory. |
| `--subchannel` | Request R-W subchannel reading. Only with `bin-toc`. |
| `--timeout-seconds N` | Backend timeout, 1-86400. Default: 1800. |

For CUE output, use `--format bin-cue`. The CUE is generated with `toc2cue` and
validated against the TOC (track count, mode, start position and pregap).

:::caution[read, not verified]
A successful dump reaches quality `READ_COMPLETE`, not `VERIFIED`. It does not prove
sector accuracy, the absence of C2 errors, subchannel contents or agreement with an
external reference. Audio offset is uncorrected.
:::

## Inspect a saved image

```sh
opendumper inspect --input "$HOME/dumps/game-01"
opendumper --json inspect --input "$HOME/dumps/game-01"
```

`inspect --input` accepts TOC/BIN or CUE/BIN. Example output:

```text
platform:  PC_ENGINE_CD_ROM2
media:     MIXED_MODE
status:    IDENTIFIED
detector:  1
evidence:  pce-ipl: PC Engine CD-ROM SYSTEM signature at user-data offset 0x20 of LBA 1
```

The platform is `PC_ENGINE_CD_ROM2`, `PLAYSTATION` or `UNKNOWN`. An `UNKNOWN`
identification does not make the dump fail.

## Output layout

```text
bin-toc:
<output>/
  disc.toc
  disc.bin

bin-cue:
<output>/
  disc.cue
  disc.bin   # audio tracks converted to little-endian PCM
```

- The output directory must be new; existing artifacts are never overwritten.
- Pre-validation errors (`INVALID_ARGUMENT`) do not create the work directory.
- On a cdrdao backend failure or a failed artifact check during the cdrdao
  run, the work directory is kept for diagnosis and the tail of cdrdao's stderr
  is shown.
- With `--format bin-cue`, failures after cdrdao succeeds (toc2cue, CUE or layout
  validation) remove the work directory; a toc2cue failure shows its stderr tail.
- `disc.toc` references are relative and must not point outside the work directory.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Success |
| 1 | Internal error |
| 2 | Argument or configuration error |
| 3 | Unsupported or not implemented |
| 4 | Device, permission or I/O error |

With `--json`, a failure is returned as a single JSON document.

## Troubleshooting

| Symptom | What to do |
| --- | --- |
| `cdrdao was not found` | Install cdrdao or pass `--cdrdao PATH`. |
| `Unit not ready` / no media | Insert a disc and check with `cdrdao disk-info --device /dev/sr0`. |
| Permission error | Check the owning group of `/dev/sr0`, add your user to `cdrom`, log in again. |
| `output path already exists` | Choose a new output directory. Do not delete existing data. |
| `output path is outside the allowed roots` | Set `--allow-root` to the parent of the output path. |
| `output parent does not exist` | Create the parent directory. |
| `allowed output root does not exist` | Create the directory passed to `--allow-root`. |
| TOC validation failed | Inspect `disc.toc`, `disc.bin` and stderr in the reported work directory. |
| Identification is `UNKNOWN` | The dump itself succeeded; treat the platform as unidentified. |
| Two dumps have different hashes | Investigate drive, media, offset and read errors before calling it a bug. |
