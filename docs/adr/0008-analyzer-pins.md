# ADR-0008: Pin the Owner's analyzers by full commit SHA

- Status: Proposed
- Date: 2026-12-19

## Context

The Owner's analyzers are separate repositories under active development.
Depending on a moving HEAD makes results irreproducible and can change the
quality gate without a code change in OpenDumper.

## Decision

- `tools/analyzers/analyzers.lock` is the single source of truth for the
  repository URL, full 40-character commit SHA, binary name, Cargo package,
  support status, required flag and license of each analyzer.
- `setup.sh` clones the pinned SHA into `target/analyzer-tools/` and records the
  source SHA plus the binary SHA-256 in a stamp.
- `run.sh` verifies the stamp before executing; a mismatch is reported as
  `SETUP_REQUIRED`, `SETUP_FAILED` or `INTEGRITY_FAILURE`, never silently used.
- Analyzers are development/CI tools and are never part of the OpenDumper
  runtime dependency graph.
- Updating a pin requires a reviewed commit that states the reason, the
  upstream verification and the resulting analyzer report.

## Consequences

- Reproducible analysis across machines and CI.
- Pin updates are explicit and reviewable.
- Analyzer repositories are read-only from this project.
