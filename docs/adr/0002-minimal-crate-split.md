# ADR-0002: Four crates for Phase 0

- Status: Proposed (Owner decision OD-009)
- Date: 2026-12-19

## Context

Phase 0 needs to demonstrate the dependency direction and OS isolation without
building a large skeleton.

## Decision

```text
opendumper-core             domain only
opendumper-app              Application API and ports
opendumper-platform-linux   Linux adapter implementing app ports
opendumper-cli              CLI adapter
```

Rules:

- `core` depends on nothing project-specific.
- `app` depends on `core` only.
- `platform-*` depends on `app` and `core`.
- `cli` may depend on all of them.
- MCP will be a new `opendumper-mcp` crate depending on `app` and `core` only.

## Consequences

- OS code cannot leak into `core` or `app`.
- The CLI is the only composition root in Phase 0.
- Adding Windows/macOS means adding `opendumper-platform-*`, not editing core.
