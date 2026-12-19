# ADR-0009: Reuse First

- Status: Accepted (Owner policy PRD-011)
- Date: 2026-12-19

## Context

Mature optical-disc tooling already exists. Reimplementing a dumping engine
would add maintenance and risk without a demonstrated requirement.

## Decision

- Prefer existing OSS, libraries and external tools.
- Do not make a proprietary dumping engine a goal.
- Do not exclude a candidate because of its license; evaluate the license as
  part of the technical and distribution decision.
- Implement ourselves only after a concrete gap is proven, and only with an
  Owner-approved Issue that states evidence, alternatives and maintenance cost.
- Contribute improvements upstream where practical.

OpenDumper's value is integration, drive compatibility, safety, quality
reporting, CLI/MCP, Redump matching, format choice and distribution.

## Consequences

- Phase 2 becomes backend integration, not engine development.
- License choice depends on the final technical selection (ADR-0012).
- Backend capability differences must be modelled explicitly.
