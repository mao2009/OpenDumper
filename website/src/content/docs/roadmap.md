---
title: "Roadmap"
description: "Where OpenDumper stands after v0.1.0 and what is planned next. Plans are not commitments."
---

The roadmap prioritizes a usable MVP over breadth. Progress is judged by what a user
can actually do, not by test counts or infrastructure completeness.

:::note[Planned is not a commitment]
Items below are **Planned** or still undecided unless stated otherwise. Order, scope
and timing can change. Nothing here is a promise of a future release.
:::

## Current position

| Area | Status |
| --- | --- |
| Phase 0 foundation and architecture | Complete |
| Phase 1 foundation (Application API, capability model, external process, cdrdao) | Implemented |
| Platform identification for PC Engine CD-ROM² and PlayStation | Implemented, real-media verified (with limits) |
| Analyzer required check | Complete |
| First real-media dump and emulator acceptance | Reached for PCE Mixed Mode and PS1 data-only |
| PS1 CD-DA mixed media, C2, offset, Redump matching | Not implemented or deferred |

v0.1.0 is the first MVP release: a Linux CLI that dumps through cdrdao to TOC/BIN or
CUE/BIN. Quality reaches `READ_COMPLETE`, not `VERIFIED`.

## Near-term priorities

| Priority | Work | Status |
| --- | --- | --- |
| 1 | Backend expansion: Aaru integration | **Planned** |
| 1 | Backend expansion: Redumper integration | **Planned** |
| 1 | Backend selection based on media and drive capabilities | **Planned** |
| 2 | CHD conversion via chdman interoperability | **Planned** |
| 3 | CLI completion (`verify`, `convert`, job state) | **Planned** |
| 4 | MCP stdio server | **Planned** |
| 5 | Quality improvements and advanced job management | **Planned** |

CHD support and a possible v0.1.1 release are tracked separately from this website;
they do not depend on it. The website can be updated before or after either.

## Later and undecided

| Item | State |
| --- | --- |
| Audio offset detection and correction | **Planned** (Phase 2 or later) |
| C2 error detection | **Planned** |
| Redump DAT matching | **Planned** |
| AccurateRip matching | **Planned** |
| Aaru / Redumper comparison | **Planned** |
| Advanced TOC grammar | **Planned** |
| GUI | Undecided, not started |
| Windows / macOS support | **Planned** as a long-term extension; not started |
| Music CD ripping and metadata | **Planned** as a future extension; not implemented |
| DVD ripping | **Planned** as a future extension; not supported |

## MVP scope (Owner-confirmed)

The MVP targets Linux CLI dumping with cdrdao, TOC/BIN output, basic artifact
validation, safe failure behavior, repeatability checks, platform identification,
required analyzers, and explicit quality states and known limitations.

Deliberately outside the MVP: full job management and persistence, the MCP server,
CHD conversion, Aaru/Redumper integration, advanced filesystem sandboxing, a GUI,
Windows/macOS, and new abstraction frameworks.

High-accuracy features are separated from MVP completion, but mandatory safety
requirements such as preventing data destruction and overwriting are not deferred.

## How to follow progress

- [Issues](https://github.com/mao2009/OpenDumper/issues) - current work and deferrals.
- [docs/roadmap.md](https://github.com/mao2009/OpenDumper/blob/main/docs/roadmap.md) - the full roadmap.
- [Changelog](/OpenDumper/changelog/) - what has actually shipped.
- [Compatibility](/OpenDumper/compatibility/) - what has actually been verified.
