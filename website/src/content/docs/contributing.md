---
title: "Contributing"
description: "How to build, test and submit a change to OpenDumper, including the required checks and review rules."
---

Contributions are welcome when they are small, evidence-backed and tied to an Issue.
Large speculative changes are discouraged.

## Before you start

1. Open or claim an Issue with clear acceptance criteria.
2. Create **one branch for that Issue**.
3. Keep the change scoped; do not mix unrelated refactoring.
4. Run the local checks.
5. Open a Draft PR that states what was verified and what was not.
6. Wait for independent review and Owner approval. Do not merge.

The repository-wide rules for AI and human contributors are in
[AGENTS.md](https://github.com/mao2009/OpenDumper/blob/main/AGENTS.md). The general
workflow is in [CONTRIBUTING.md](https://github.com/mao2009/OpenDumper/blob/main/CONTRIBUTING.md).

## Development environment

| Requirement | Notes |
| --- | --- |
| Linux | Primary development platform. |
| Rust 1.88+ | MSRV, Rust Edition 2024. |
| Git | - |
| cdrdao | Optional for building and testing; needed only for real dumping or explicit integration tests. |

External tools such as cdrdao, chdman and redumper are never required to build or test
the project.

```sh
cargo build --workspace --locked
cargo test --workspace --locked
```

## Required checks

Run these before opening a PR:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
tools/analyzers/run.sh --all --format json --base origin/main
```

| Gate | Command | On failure |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | Block |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` | Block |
| Tests | `cargo test --workspace` | Block |
| Build | `cargo build --workspace --locked` | Block |
| Analyzers | `tools/analyzers/run.sh --all --format json --base origin/main` | Required check; do not hide failures |
| Dependency licenses | `cargo deny check` | Block |
| Known vulnerabilities | `cargo audit` | Block, or record an explicit exception |
| Independent review | Separate read-only session | Block |

Analyzer setup is described in
[docs/analyzers.md](https://github.com/mao2009/OpenDumper/blob/main/docs/analyzers.md).
Never disable lints in bulk, delete tests, weaken a gate, or hide a failure with
`|| true` / `continue-on-error`.

## Website checks

The website is a separate Astro/Starlight project under `website/`:

```sh
cd website
pnpm install
pnpm build
pnpm check:links
pnpm check:i18n
pnpm check:machine
```

`pnpm generate` regenerates the CLI and MCP reference pages from the implementation
and design documents; `pnpm verify:docs` fails on drift. See
[website/README.md](https://github.com/mao2009/OpenDumper/blob/main/website/README.md).

## Pull request content

- Linked Issue and purpose.
- Behaviour change and affected interfaces (CLI, MCP, library).
- Verification actually performed, with commands and results.
- Known limitations and unverified areas.
- Any Owner decision that is still required.

## Review and merge rules

- An **independent read-only review** is required before a PR is considered ready.
- The implementer never performs the independent review of their own change.
- **Owner approval is required for merge.** Agents never merge to the default branch.
- Required CI checks must succeed on the final HEAD before a Draft is marked ready.

## Commit messages

Use imperative, descriptive messages and reference the Issue when the project
convention requires it.

## License

Contributions are accepted under the repository's MIT license unless an Issue states
otherwise.
