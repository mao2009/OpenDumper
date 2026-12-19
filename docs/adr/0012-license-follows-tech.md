# ADR-0012: License decision follows technical selection

- Status: Accepted (Owner decision OD-001, Round 3: MIT maintained)
- Date: 2026-12-19

## Context

Round 1 treated MIT/GPL as simply incompatible. The accurate position is that
MIT code can be incorporated into a GPL work, but a distributed work that
includes GPL code must satisfy GPL terms. The real question is whether
OpenDumper can stay MIT given the selected stack.

## Decision

- **Keep MIT for OpenDumper itself** (Owner decision OD-001). Do not change
  `LICENSE` without explicit Owner approval.
- Do not exclude a candidate because its license is GPL/LGPL/AGPL/MPL.
- Evaluate the distribution model together with the technical choice:
  - linking (static/dynamic/FFI),
  - bundling,
  - external process,
  - IPC/data exchange.
- Do not bundle GPL external tools for now (OD-013). If a future stack
  requires GPL, present GPL-3.0-or-later as a new Owner decision.
- Record legal uncertainty; obtain professional advice where needed.
- Do not assume that process separation removes all obligations.

## Consequences

- OpenDumper itself stays MIT (OD-001 resolved); third-party distribution obligations remain dependent on the selected stack.
- Portable distribution and bundled tools are part of the license analysis.
- Version-specific licenses matter (opticaldiscs and libchdman changed).
