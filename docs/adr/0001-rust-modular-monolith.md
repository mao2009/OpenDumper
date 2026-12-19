# ADR-0001: Rust modular monolith with a small workspace

- Status: Proposed (Owner decision OD-009)
- Date: 2026-12-19

## Context

OpenDumper needs clear boundaries between domain, application, OS backends and
interfaces, but Phase 0 has very little code. Over-splitting would add
maintenance cost without evidence.

## Decision

Use one Cargo workspace with a modular monolith. Boundaries are enforced by the
`architecture.contract.json` dependency rules, not by a large number of crates.
Split a module into a crate only when a concrete need appears (separate OS
backend, MCP adapter, format backend, test support).

## Consequences

- Fast builds and simple navigation early on.
- The architecture contract must carry the boundary discipline.
- Future splits are cheap because the dependency direction is already
  enforced.
