# Security policy

## Reporting

Report vulnerabilities privately to the Owner (mao2009) rather than opening a
public Issue. Include the affected version/commit, a reproduction, and the
impact you observed. Acknowledgement and disclosure timing will be agreed with
you.

## Threat model (Phase 0 draft)

Untrusted inputs include:

- media contents, TOC/subchannel data, CUE sheets and DAT files;
- image files and metadata from third parties;
- file names and paths;
- output of external tools invoked by the user.

Primary risks:

- arbitrary command execution or argument injection when invoking tools;
- path traversal, symlink tricks or overwriting existing data;
- unbounded device or SCSI commands exposed through MCP;
- denial of service through malformed media metadata;
- leaking user media information to the network.

The design rules are in [`docs/requirements.md`](docs/requirements.md)
(SAFE-*) and [`docs/mcp.md`](docs/mcp.md).

## Supported versions

No release exists yet. Once releases exist, the supported versions will be
listed here.
