# Installer tests

Offline tests for the repository-root [`install.sh`](../../install.sh).

```sh
python3 -m unittest discover -s tools/installer/tests -p 'test_*.py' -v
```

Requirements: Python 3.9+, `sh`, `tar` and the standard Linux userland. No
network access is needed.

## How the tests isolate the installer

- A fake `curl` is placed on `PATH`. It reads a JSON map of URL to fixture
  response (`FAKE_CURL_CONFIG`) and records requests (`FAKE_CURL_LOG`), so
  HTTP 403/404/429/500, network failures and malformed redirects are simulated
  deterministically.
- `PATH` points at symlinks to the host tools except `cdrdao` and `toc2cue`, so
  dependency reporting is the same on every host.
- `HOME`, `TMPDIR` and the install directory are temporary and removed after
  each test.
- Release archives are generated as real `tar.gz` fixtures, including
  malicious ones (path traversal, absolute paths, symlinks, hardlinks,
  unexpected top-level entries).

The suite also asserts that a failure never destroys an existing installation
and never leaves staged files behind.

ShellCheck is run separately:

```sh
shellcheck -s sh install.sh
```
