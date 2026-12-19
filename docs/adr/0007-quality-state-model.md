# ADR-0007: Evidence-based quality states

- Status: Proposed (Owner decision OD-012)
- Date: 2026-12-19

## Context

A dump can succeed at the I/O level while missing data or while matching only
one track of a reference. A boolean success would hide that.

## Decision

Represent quality as a state plus evidence and limitations:

- `UNKNOWN`: no quality evidence, or the result is not usable.
- `READ_COMPLETE`: all sectors returned without reported error, no further
  evidence.
- `CONSISTENT`: independent reads agreed; no external reference.
- `VERIFIED`: the whole media matched an external trusted reference.
- `DEGRADED`: information was missing or a documented fallback was needed.

`FAILED` and `CANCELLED` are **job** states, not quality states; see
ADR-0011 and `opendumper-core::job`.

Two matching reads never imply `VERIFIED`. A single matching track never
implies media-wide `VERIFIED`. The state names and exact conditions are
provisional until the Owner confirms them.

## Consequences

- Reports must carry evidence, not just a state.
- Redump matching must specify tracks, offsets, hash kinds and range.
- The model can evolve without changing the boolean "dump succeeded" meaning.
