# ADR-0010: Hybrid backend strategy

- Status: Accepted (Owner decisions OD-004, OD-006)
- Date: 2026-12-19

## Context

Three broad options were compared: external backends (A), direct libraries
(B), and hybrid (C). Evidence is in `docs/research/reuse-evaluation.md`.

## Decision

Adopt the hybrid approach for evaluation:

- Dumping: cdrdao as the initial primary candidate; Aaru and Redumper as
  optional alternates selected by capability.
- Drive/media info: the existing Linux sysfs adapter and opticaldiscs.
- Image analysis: opticaldiscs (current MIT version).
- CHD: libchdman-rs, cross-checked with official chdman.
- libcdio direct linking: not adopted unless a concrete gap is proven.

No backend is mandatory. A backend that cannot provide a feature must report
that, and the common API must not pretend otherwise.

## Consequences

- The integration layer (process supervision, capability model, quality
  evaluation) is ours; the dumping algorithm is not.
- Real-media comparison is still required before claiming compatibility.
- The final stack is an Owner decision, not settled by this ADR.
