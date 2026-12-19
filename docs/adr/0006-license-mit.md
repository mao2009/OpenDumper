# ADR-0006: Keep the MIT license

- Status: Proposed (Owner decision OD-001)
- Date: 2026-12-19

## Context

The repository already contains an MIT `LICENSE` (Copyright (c) 2026 loach).
Several interesting optical-disc projects are GPL, and some libraries are
GPL/AGPL.

## Decision

Keep MIT unless the Owner decides otherwise. Do not link GPL/AGPL libraries.
External GPL tools may only be invoked as separate processes when an ADR
defines the distribution consequences.

## Consequences

- Redumper and libcdio code cannot be copied or linked into OpenDumper.
- chdman may be used for interoperability testing if its license permits it.
- If the Owner wants GPL compatibility, that is a deliberate relicensing
  decision with a new ADR.
