---
title: "Home"
description: "OpenDumper is an open-source, AI-ready optical disc preservation tool for retro game media."
template: splash
hero:
  title: OpenDumper
  tagline: Open-source optical disc preservation for retro game media, built on cdrdao.
  actions:
    - text: Get started
      link: /OpenDumper/getting-started/
      variant: primary
    - text: Download v0.1.0
      link: /OpenDumper/download/
      variant: minimal
---

OpenDumper is an open-source, AI-ready optical disc preservation tool focused on
retro-game media: dumping, verification, format conversion and archival. Its central
goal is to make accurate preservation practical on ordinary internal and USB optical
drives instead of requiring a rare drive model. Existing open-source tools are reused
where that is sound; a proprietary dumping engine is not a project goal.

## Key features

- **Linux-first CLI** with human-readable and `--json` machine-readable output.
- **cdrdao-backed dumping** to TOC/BIN and validated CUE/BIN.
- **CD-DA audio handling**: with CUE output (`--format bin-cue`) audio tracks are
  converted to little-endian 16-bit PCM; the default TOC output keeps cdrdao's
  original bytes. Data tracks are preserved byte for byte.
- **Safe outputs**: an existing output path is never overwritten.
- **Platform identification** for PC Engine CD-ROM² and PlayStation images
  (`inspect --input`).
- **CLI and MCP as first-class interfaces** over one Application API. The MCP server
  is not implemented yet.

## Status at v0.1.0

| Area | Status |
| --- | --- |
| CLI `dump` (`bin-toc`, `bin-cue`) | Implemented, real-media verified on two discs |
| `inspect --input` platform identification | Implemented, real-media verified |
| `doctor`, `drives`, `--json` output | Implemented |
| `verify`, `convert`, `resume`, `cancel`, `identify`, `plan`, `status`, `compare`, `report` | Not implemented |
| `mcp serve` | Not implemented |
| CHD output, ISO output | Not supported |
| GUI | Not decided, not started |

:::caution[Quality, not just success]
The current cdrdao path reaches quality `READ_COMPLETE`, which is **not** `VERIFIED`.
Audio offset is uncorrected, C2 errors are not detected, and no Redump DAT matching is
performed. A completed dump is not proof of data authenticity.
:::

## Quick start

Install the latest stable release (Linux x86_64, no `sudo`):

```sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | sh
```

Then check the environment and dump a disc:

```sh
# Optional: install cdrdao from your distribution, for example:
# sudo apt install cdrdao

opendumper doctor
opendumper drives

mkdir -p "$HOME/dumps"
opendumper dump \
  --drive /dev/sr0 \
  --format bin-toc \
  --output "$HOME/dumps/game-01" \
  --allow-root "$HOME/dumps"

opendumper inspect --input "$HOME/dumps/game-01"
```

The prebuilt binary requires Linux x86_64 and glibc 2.39 or newer. See
[Getting Started](/OpenDumper/getting-started/) for prerequisites, permissions and
troubleshooting.

## Explore

- [Download](/OpenDumper/download/) - v0.1.0 release assets and install procedure.
- [Getting Started](/OpenDumper/getting-started/) - install, dump, inspect and diagnose.
- [CLI Reference](/OpenDumper/cli-reference/) - generated command reference.
- [MCP Reference](/OpenDumper/mcp-reference/) - proposed MCP interface (not implemented).
- [GitHub repository](https://github.com/mao2009/OpenDumper)
- [Releases](https://github.com/mao2009/OpenDumper/releases)
- [Issues](https://github.com/mao2009/OpenDumper/issues)

## AI-ready

OpenDumper is designed to be usable by AI agents as well as people. The site
publishes a machine-readable summary at [llms.txt](/OpenDumper/llms.txt), with the
full English documentation at [llms-full.txt](/OpenDumper/llms-full.txt). The
[CLI Reference](/OpenDumper/cli-reference/) and [MCP Reference](/OpenDumper/mcp-reference/)
remain the most structured pages.
