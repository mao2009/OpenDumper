# ADR-0003: Separate dumping engine from image formats

- Status: Accepted (Owner policy, `docs/requirements.md` FR-030)
- Date: 2026-12-19

## Context

The same read data may need to be written as BIN/CUE, CHD, ISO or other
formats. Format-specific code inside the read loop would mix device concerns
with container concerns and make verification harder.

## Decision

- The dumping engine produces tracks, sectors, metadata and a quality report.
- Image format backends consume that result and write formats.
- Conversion operates on existing images independently of the engine.
- Every conversion reports information loss and refuses or confirms when the
  target cannot represent the source (for example Mixed Mode to ISO).

## Consequences

- Multiple output formats can be requested from one dump.
- Format constraints are documented per backend.
- A conversion is never mistaken for an accurate re-read of the media.
