# Agent instructions for OpenDumper

These instructions apply to every AI agent working in this repository. Global
agent rules still apply; this file adds project-specific constraints.

## Non-negotiable evidence rules

- Never present a guess, an assumption or a proposed design as a confirmed
  fact. Distinguish **confirmed**, **measured**, **proposed** and **unverified**.
- Do not claim a command, test, CI job or hardware check passed unless it was
  actually executed in this repository at the stated HEAD.
- Do not infer drive capabilities from a spec sheet or from another drive.
  Capabilities come from the device, and unavailable capabilities must be
  reported.
- Never fill unreadable sectors with plausible data.
- Do not copy proprietary ROMs, BIOS images or commercial disc images into the
  repository or tests.

## Reuse First

- Prefer existing OSS, libraries and external tools. Do not reimplement mature
  technology without a proven gap (PRD-011).
- Do not reject a candidate only because its license is GPL/LGPL/AGPL/MPL.
  Record the license and the distribution consequences instead.
- A new in-house dumping engine is not a goal. Propose it only with evidence,
  alternatives and maintenance cost, in a separate Owner-approved Issue.
- When integrating an external tool, treat its output as untrusted and verify
  it before reporting success.

## Scope discipline

- Work on one Issue per branch. State the Issue and its acceptance criteria
  before editing.
- Do not add abstractions, crates, plugins or dependencies without a recorded
  reason (ADR or `docs/dependencies.md`).
- Do not silently change build configuration, CI gates or safety policy.
- Do not modify the Owner's analyzer repositories from this workspace.

## Architecture rules

- Interfaces (CLI, MCP, future GUI) call the Application API; they do not
  duplicate logic.
- `opendumper-core` must not depend on OS APIs, CLI, MCP or GUI.
- OS-specific code belongs in `opendumper-platform-*`.
- `unsafe` is denied by default; any exception needs a written safety argument
  and an ADR.
- The contracts in `architecture.contract.json`, `documentation.contract.json`
  and `knowledge-contract.toml` are enforcement, not suggestions.

## Required local checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
tools/analyzers/run.sh --all --format json --base origin/main
```

Analyzer setup is described in [`docs/analyzers.md`](docs/analyzers.md).

## Review

- An independent read-only review is required before a PR is considered ready.
- The implementer never reviews their own change as the independent review.
- Owner approval is required for merge; agents never merge to the default
  branch.
