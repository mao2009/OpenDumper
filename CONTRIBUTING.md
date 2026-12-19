# Contributing to OpenDumper

OpenDumper is in an early design phase. Small, evidence-backed changes with a
linked Issue are preferred over large speculative ones.

## Development environment

- Linux (primary), Rust 1.88+ (MSRV, Owner-confirmed), Rust Edition 2024, Git.
- Optional external tools (cdrdao, chdman, redumper) are never required to
  build or test the project; they are used only by explicit integration tests
  or user-invoked operations.

## Workflow

1. Open or claim an Issue with clear acceptance criteria.
2. Create one branch for that Issue.
3. Keep the change scoped; do not mix unrelated refactoring.
4. Run the local checks listed in [`AGENTS.md`](AGENTS.md).
5. Open a Draft PR that states what was verified and what was not.
6. Wait for independent review and Owner approval. Do not merge.

## Pull request content

- Linked Issue and purpose.
- Behaviour change and affected interfaces (CLI, MCP, library).
- Verification actually performed, with commands and results.
- Known limitations and unverified areas.
- Any Owner decision that is still required.

## Commit messages

Use imperative, descriptive messages. Reference the Issue when the project
convention requires it.

## License

Contributions are accepted under the repository's MIT license unless stated
otherwise in an Issue.
