# ADR-0006: Keep the MIT license

- Status: Superseded by ADR-0012 (license decision follows technical selection)
- Date: 2026-12-19

## Context

The repository already contains an MIT `LICENSE` (Copyright (c) 2026 loach).
Several interesting optical-disc projects are GPL, and some libraries are
GPL/AGPL.

## Decision

Keep MIT provisionally unless the Owner decides otherwise. A GPL/AGPL library
is not linked in Phase 0 because no concrete need has been demonstrated, not
because the license is permanently excluded. External GPL tools may only be
invoked when an ADR defines the distribution consequences.

## Consequences

- Redumper and libcdio code are not copied or linked in Phase 0; a future technical need is evaluated under ADR-0012.
- chdman may be used for interoperability testing if its license permits it.
- If the Owner wants GPL compatibility, that is a deliberate relicensing
  decision with a new ADR.
