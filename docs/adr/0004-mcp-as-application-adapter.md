# ADR-0004: MCP is an Application API adapter

- Status: Accepted (Owner policy, `docs/requirements.md` PRD-003)
- Date: 2026-12-19

## Context

MCP is a required interface, not an add-on. If MCP calls device or domain code
directly, CLI and MCP will diverge and security rules will be duplicated.

## Decision

- `opendumper-mcp` depends only on `opendumper-app` and `opendumper-core`.
- Every MCP tool maps to an Application API use case.
- The MCP layer owns transport, schemas, progress and cancellation mapping.
- It never exposes arbitrary shell or SCSI command execution.
- stdout is reserved for protocol traffic; logs go to stderr.

## Consequences

- CLI and MCP behaviour can be tested against the same fake ports.
- MCP cannot bypass path, overwrite or device-exclusivity checks.
- The Application API must be rich enough for long-running jobs.
