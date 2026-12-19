# ADR-0011: Separate job state from preservation quality

- Status: Accepted (Owner decision OD-012)
- Date: 2026-12-19

## Context

A dump process can complete while the data is incomplete or unverified.
Conflating process success with data trust hides missing information.

## Decision

Two independent models:

- `JobState`: `QUEUED`, `RUNNING`, `COMPLETED`, `FAILED`, `CANCELLED`,
  `INTERRUPTED` (`opendumper-core::job`).
- `QualityState`: `UNKNOWN`, `READ_COMPLETE`, `CONSISTENT`, `VERIFIED`,
  `DEGRADED` (`opendumper-core::quality`).

Rules:

- `COMPLETED` never implies `VERIFIED`.
- `FAILED` and `CANCELLED` belong only to the job state.
- `VERIFIED` requires a whole-media external reference match.
- `CONSISTENT` means reads agreed, not that the data is authentic.
- `DEGRADED` and `UNKNOWN` require recorded limitations.
- CLI JSON and MCP expose both as separate fields with `schema_version`.

## Consequences

- Reports can say "job completed, quality degraded".
- Redump matching must state its scope.
- Consumers cannot mistake a finished job for a verified dump.
