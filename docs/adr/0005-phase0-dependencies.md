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

Reject for linking: `libcdio-rs` (GPL-3.0-or-later) and `chdlady`
(AGPL-3.0-or-later), because they are incompatible with an MIT binary.

## Consequences

- Small build and supply-chain surface in Phase 0.
- MSRV is currently 1.88 (proposed), driven by the future MCP SDK rather than
  Phase 0 dependencies.
- Every future dependency must be added to `docs/dependencies.md` with a reason.
