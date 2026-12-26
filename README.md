# OpenDumper

**OpenDumper v0.1.0 MVP — Linux CLI for optical disc dumping via cdrdao.**

**Official website: <https://mao2009.github.io/OpenDumper/>** (AI agents:
[`llms.txt`](https://mao2009.github.io/OpenDumper/llms.txt)).

Implemented: `dump` (`bin-toc`, `bin-cue`, `chd` via TOC/BIN intermediate),
`inspect --input`, `convert` (CUE/BIN or TOC/BIN -> CHD, CHD -> CUE/BIN),
`verify` (CHD library integrity verification via `libchdman-rs`), `doctor`,
`drives`, JSON output. Not implemented yet: standalone `identify`,
non-CHD `verify`, `resume`, `cancel`, the MCP server, music-CD ripping and metadata.
CHD support uses `libchdman-rs` (vendored MAME CHD core); official `chdman`
interop is not executed automatically.

OpenDumper is an open-source, AI-ready optical disc preservation tool focused on
retro-game media: dumping, verification, format conversion and archival.

Its central goal is to make accurate preservation practical on ordinary
internal and USB optical drives, instead of requiring a rare drive model. It
does not replace existing tools; it aims to reuse and interoperate with their
technology where that is sound.

- **Linux first**, with OS-specific code isolated for future Windows/macOS
  backends.
- **CLI and MCP** are both first-class interfaces over one Application API.
- **CD first**: CD-ROM, CD-DA, Mixed Mode, PC Engine CD-ROM² and PlayStation
  CD-ROM are the initial media targets.
- **Reuse First**: existing OSS, libraries and external tools are preferred;
  a proprietary dumping engine is not a project goal. Licenses are evaluated
  as part of the technical and distribution decision, not as an early filter.
- **Drive compatibility first**: drive capabilities are detected and the read
  strategy adapts; unsupported capabilities and quality loss are reported, never
  hidden.
- **Preservation first**: missing or unreadable data is never filled in by
  guesswork, and a successful read is not the same thing as verified data.

See [`docs/requirements.md`](docs/requirements.md) for the requirement IDs,
[`docs/architecture.md`](docs/architecture.md) for the design and
[`docs/roadmap.md`](docs/roadmap.md) for the phased plan.

## Status

| Area | State |
| --- | --- |
| Rust workspace and Application API skeleton | implemented |
| CLI `doctor` / `drives` | implemented |
| Job state and preservation quality models | implemented (provisional) |
| CLI MCP operations and unsupported verify/convert/dump cases | `NOT_IMPLEMENTED` / `UNSUPPORTED` stubs |
| External process safety layer | implemented (Linux) |
| cdrdao dump path (`dump --format bin-toc`) | implemented; real media dumped on PC Engine CD-ROM² and PlayStation |
| CUE descriptor output (`dump --format bin-cue`) | implemented; TOC/CUE semantic validation; real media on both platforms |
| Platform identification (`inspect --input`) | implemented; PC Engine CD-ROM² and PlayStation identified on real media |
| Real-media acceptance | PC Engine CD-ROM² and PlayStation booted in emulators (Owner-confirmed); see `docs/mvp.md` |
| Backend integration | cdrdao integrated (MVP); Aaru/Redumper not started |
| MCP server | not started |
| GUI | not decided, not started |

## Build

Requires Rust 1.88 or newer (MSRV, Owner-confirmed) with Rust Edition 2024, and Linux for the platform backend.

```sh
cargo build --workspace --release --locked
cargo test --workspace --locked
cargo run -- doctor
cargo run -- drives
```

Install the latest stable release for the current user without root:

```sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | sh
```

Options (`OPENDUMPER_VERSION`, `OPENDUMPER_INSTALL_DIR`, dry run, force), exit
codes and the security model are documented in
[`docs/installation.md`](docs/installation.md). The manual verified procedure
remains in [`docs/release.md`](docs/release.md) §9.

`dump` needs cdrdao on `PATH`; `--format bin-cue` also needs `toc2cue`. The
prebuilt x86_64 binary requires glibc 2.39 or newer (see the release notes).

The CLI supports `--json` for machine-readable output. Image-format selection
(`dump --format bin-toc|bin-cue|chd`, `convert` for CHD create/restore) is separate from output encoding.

## Documentation

- [MVP usage, constraints and acceptance](docs/mvp.md)
- [Requirements](docs/requirements.md)
- [Architecture](docs/architecture.md)
- [CLI design](docs/cli.md) / [MCP design](docs/mcp.md)
- [Technical research](docs/research/technical.md)
- [Competitor research](docs/research/competitors.md)
- [Reuse evaluation](docs/research/reuse-evaluation.md)
- [PoC results](docs/research/poc-results.md)
- [Dependency evaluation](docs/dependencies.md)
- [Testing strategy](docs/testing.md)
- [Quality gates](docs/quality-gates.md)
- [Distribution](docs/distribution.md)
- [Installation](docs/installation.md)
- [Platform support policy](docs/platform-support.md)
- [Release procedure](docs/release.md)
- [v0.1.0 release notes](docs/release-notes-v0.1.0.md)
- [Open questions and Owner decisions](docs/open-questions.md)
- [Analyzer integration](docs/analyzers.md)

## License

MIT. See [`LICENSE`](LICENSE). Third-party tools keep their own licenses; see
[`docs/dependencies.md`](docs/dependencies.md).
