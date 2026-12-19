# ADR-0005: Phase 0 dependency baseline

- Status: Proposed (Owner decision OD-010)
- Date: 2026-12-19

## Context

The Owner supplied a candidate list but did not approve it. Phase 0 only needs
argument parsing, structured output and error types.

## Decision

Adopt `clap` 4.6.10, `serde` 1.0.230, `serde_json` 1.0.157 and `thiserror`
2.0.21, pinned by `Cargo.lock`. All are MIT/Apache-2.0 compatible.

Do not adopt `rmcp`, `tokio`, `tracing`, `chd-rs`, `opticaldiscs` or external
tools until the corresponding phase and an Owner decision (OD-010, OD-006).

Do not link `libcdio-rs` (GPL-3.0-or-later) or `chdlady`
(AGPL-3.0-or-later) in Phase 0: no concrete requirement for them has been
demonstrated (POC-08), and linking them would affect the distribution license.
This is not a permanent exclusion based on license; see ADR-0012 and OD-001.

## Consequences

- Small build and supply-chain surface in Phase 0.
- MSRV is currently 1.88 (proposed), driven by the future MCP SDK rather than
  Phase 0 dependencies.
- Every future dependency must be added to `docs/dependencies.md` with a reason.
