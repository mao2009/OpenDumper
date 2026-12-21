---
title: "Architecture"
description: "How OpenDumper is structured: a small Rust workspace with one Application API and isolated platform code."
---

OpenDumper is a Rust workspace with four crates. The design keeps domain logic
independent of the operating system and of any particular interface.

## Design principles

1. **One Application API**: the CLI, the MCP server and a future GUI call the same use
   cases.
2. **Dependencies point inward**: the domain does not know about the OS, devices, CLI,
   MCP or GUI.
3. **OS-specific code is isolated**: Linux, Windows and macOS differences stay in
   platform crates.
4. **No speculative abstraction**: crates and traits are added when a need is
   demonstrated.
5. **Failures are not hidden**: unavailable capabilities, data and quality are
   returned in a structured form.

## Crate layout

| Crate | Responsibility |
| --- | --- |
| `opendumper-core` | Domain only: media, tracks, quality, job states, errors. No OS, CLI, MCP or GUI dependencies. |
| `opendumper-app` | Application API, use cases and ports (including device abstraction). No OS-specific device I/O. |
| `opendumper-platform-linux` | Linux device backend; implements the ports from `opendumper-app`. |
| `opendumper-cli` | The `opendumper` binary; wires app, core and platform together. |

Future crates are added only when needed, for example `opendumper-mcp` when the MCP
server is implemented, or `opendumper-platform-windows` when Windows support starts.

## Dependency direction

```text
core  <-  app  <-  platform-linux
  ^        ^             ^
  |        |             |
  +--------+------ cli --+
```

Forbidden: `core` depending on `app`, `platform-*`, `cli`, `mcp` or a GUI; `app`
depending on `platform-*`, `cli`, `mcp` or a GUI; `platform-*` depending on `cli`,
`mcp` or a GUI; and dependency cycles. The direction is checked mechanically by
`architecture.contract.json`.

## Interfaces over one API

The CLI is one adapter. The MCP server, when implemented, will be another adapter over
the same Application API rather than a second implementation. The MCP server is **not
implemented** in v0.1.0; `opendumper mcp serve` returns `NOT_IMPLEMENTED`.

Interfaces handle argument parsing, human or JSON rendering and exit codes. Use-case
logic, job state and quality decisions belong to the application and domain layers.

## Dumping pipeline

The v0.1.0 dump path integrates **cdrdao** as an external process:

```text
CLI -> Application API -> Drive/backend services
    -> cdrdao (external process, no shell)
    -> artifact validation (TOC references, BIN size/alignment)
    -> quality evaluation (READ_COMPLETE)
```

External processes are invoked with an argument array, never through a shell. The
process layer enforces a timeout and cancellation, separates stdout and stderr, and
checks the child process group on exit. A zero exit code alone is not success: the
TOC tracks and `DATAFILE` references are validated, and artifacts are committed
without overwriting existing data.

The backend integration is cdrdao in the MVP. Aaru and Redumper are **Planned** and
have not been started; CHD output is **Not supported**.

## Job state and quality

Job state (`QUEUED`, `RUNNING`, `COMPLETED`, `FAILED`, `CANCELLED`, `INTERRUPTED`) and
preservation quality (`UNKNOWN`, `READ_COMPLETE`, `CONSISTENT`, `VERIFIED`, `DEGRADED`)
are separate types. `COMPLETED` only means the worker finished. Only `VERIFIED` means
the whole disc matched a trusted external reference.

## Platform isolation

Drive enumeration and device access live in `opendumper-platform-linux`. The
application layer talks to ports, not to `/dev` nodes or sysfs. This keeps the domain
portable and lets a future Windows or macOS backend implement the same contracts
without changing use-case logic.

## Further reading

- [docs/architecture.md](https://github.com/mao2009/OpenDumper/blob/main/docs/architecture.md)
- [docs/cli.md](https://github.com/mao2009/OpenDumper/blob/main/docs/cli.md)
- [docs/mcp.md](https://github.com/mao2009/OpenDumper/blob/main/docs/mcp.md)
- [docs/requirements.md](https://github.com/mao2009/OpenDumper/blob/main/docs/requirements.md)
- [CLI Reference](/OpenDumper/cli-reference/) and [MCP Reference](/OpenDumper/mcp-reference/)
