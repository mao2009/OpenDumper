#!/usr/bin/env python3
"""Offline tests for the OpenDumper installer (install.sh).

The installer is executed as a black box with:
  - a fake `curl` on PATH that serves fixture responses from a JSON config,
  - a `bin` directory containing only the host tools the installer needs,
  - a temporary HOME, install directory and TMPDIR.

No network access is required. Run with:
    python3 -m unittest discover -s tools/installer/tests -p 'test_*.py'
"""

import fcntl
import hashlib
import io
import json
import os
import shutil
import signal
import subprocess
import sys
import tarfile
import tempfile
import time
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
INSTALLER = REPO_ROOT / "install.sh"
TARGET_TRIPLE = "x86_64-unknown-linux-gnu"
RELEASE_BASE = "https://github.com/mao2009/OpenDumper/releases"
LATEST_URL = f"{RELEASE_BASE}/latest"

FAKE_CURL = r"""#!{python}
import json, os, shutil, sys

args = sys.argv[1:]
out = None
fmt = None
url = None
value_options = {{
    "--proto", "--proto-redir", "--connect-timeout", "--max-time",
    "--retry", "--retry-delay", "--max-filesize",
}}
i = 0
while i < len(args):
    arg = args[i]
    if arg in ("-o", "--output"):
        out = args[i + 1]
        i += 2
    elif arg in ("-w", "--write-out"):
        fmt = args[i + 1]
        i += 2
    elif arg in value_options:
        i += 2
    elif arg.startswith("-"):
        i += 1
    else:
        url = arg
        i += 1

config = json.load(open(os.environ["FAKE_CURL_CONFIG"], encoding="utf-8"))
log = os.environ.get("FAKE_CURL_LOG")
if log:
    with open(log, "a", encoding="utf-8") as handle:
        handle.write(f"{{url}}\t{{json.dumps(args)}}\n")

response = config.get(url, {{"status": 404}})
status = response.get("status", 404)
effective = response.get("effective", url)

if fmt:
    print(fmt.replace("%{{http_code}}", str(status).zfill(3)).replace("%{{url_effective}}", effective))

if status == 0:
    print("curl: (7) Failed to connect", file=sys.stderr)
    sys.exit(7)
if status != 200:
    print(f"curl: (22) The requested URL returned error: {{status}}", file=sys.stderr)
    sys.exit(22)

if out and out != "/dev/null":
    if "file" in response:
        shutil.copyfile(response["file"], out)
    else:
        with open(out, "w", encoding="utf-8") as handle:
            handle.write(response.get("body", ""))
sys.exit(0)
"""

UNAME_SHIM = """#!/bin/sh
if [ -n "${FAKE_UNAME_S:-}" ] && [ "$1" = "-s" ]; then printf '%s\\n' "$FAKE_UNAME_S"; exit 0; fi
if [ -n "${FAKE_UNAME_M:-}" ] && [ "$1" = "-m" ]; then printf '%s\\n' "$FAKE_UNAME_M"; exit 0; fi
exec "$REAL_UNAME" "$@"
"""


def binary_script(version, *, version_ok=True, help_ok=True):
    if version_ok:
        version_case = f'  --version) echo "opendumper {version}" ;;'
    else:
        version_case = "  --version) exit 1 ;;"
    if help_ok:
        help_case = "  --help) echo usage ;;"
    else:
        help_case = "  --help) exit 1 ;;"
    return (
        "#!/bin/sh\n"
        'case "${1:-}" in\n'
        f"{version_case}\n"
        f"{help_case}\n"
        "  *) exit 0 ;;\n"
        "esac\n"
    )


class InstallerTest(unittest.TestCase):
    maxDiff = None

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="od-installer-test-"))
        self.addCleanup(self._cleanup)
        self.home = self.tmp / "home"
        self.home.mkdir()
        self.shim = self.tmp / "shim"
        self.shim.mkdir()
        self.tools = self.tmp / "tools"
        self.tools.mkdir()
        self.tmpdir = self.tmp / "tmpdir"
        self.tmpdir.mkdir()
        self.install_dir = self.home / ".local" / "bin"
        self.target = self.install_dir / "opendumper"
        self.config = self.tmp / "curl-config.json"
        self.log = self.tmp / "curl.log"
        self.responses = {}
        self.write_fake_curl()
        self.link_host_tools()
        self.real_uname = shutil.which("uname")

    def _cleanup(self):
        # Read-only directories created by the permission test.
        for path in self.tmp.rglob("*"):
            try:
                if path.is_dir():
                    path.chmod(0o755)
            except OSError:
                pass
        shutil.rmtree(self.tmp, ignore_errors=True)

    def link_host_tools(self):
        excluded = {"cdrdao", "toc2cue", "curl"}
        for name in sorted(os.listdir("/usr/bin")):
            if name in excluded:
                continue
            source = Path("/usr/bin") / name
            if source.is_file() or source.is_symlink():
                os.symlink(source, self.tools / name)

    def write_fake_curl(self):
        path = self.shim / "curl"
        path.write_text(FAKE_CURL.format(python=sys.executable), encoding="utf-8")
        path.chmod(0o755)

    def add_uname_shim(self):
        path = self.shim / "uname"
        path.write_text(UNAME_SHIM, encoding="utf-8")
        path.chmod(0o755)

    def add_tool(self, name, body="#!/bin/sh\nexit 0\n"):
        path = self.shim / name
        path.write_text(body, encoding="utf-8")
        path.chmod(0o755)

    def env(self, **overrides):
        base = {
            "HOME": str(self.home),
            "PATH": f"{self.shim}:{self.tools}",
            "TMPDIR": str(self.tmpdir),
            "FAKE_CURL_CONFIG": str(self.config),
            "FAKE_CURL_LOG": str(self.log),
            "REAL_UNAME": str(self.real_uname),
            "LC_ALL": "C",
        }
        for key, value in overrides.items():
            if value is None:
                base.pop(key, None)
            else:
                base[key] = value
        return base

    def run_installer(self, *args, env=None, stdin=subprocess.DEVNULL):
        self.config.write_text(json.dumps(self.responses), encoding="utf-8")
        command = ["sh", str(INSTALLER), *args]
        return subprocess.run(
            command,
            cwd=self.tmp,
            env=self.env(**(env or {})),
            stdin=stdin,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            timeout=120,
            check=False,
        )

    # --- fixtures ---------------------------------------------------------

    def release_urls(self, version):
        asset = f"opendumper-{version}-{TARGET_TRIPLE}.tar.gz"
        base = f"{RELEASE_BASE}/download/v{version}"
        return {
            "tag": f"{RELEASE_BASE}/tag/v{version}",
            "asset": f"{base}/{asset}",
            "sums": f"{base}/SHA256SUMS",
            "asset_name": asset,
        }

    def compile_binary(self, version, salt="release"):
        if shutil.which("cc") is None:
            self.skipTest("cc is required to build the ELF fixture")
        source = self.tmp / f"fixture-{version}-{salt}.c"
        output = self.tmp / f"fixture-{version}-{salt}"
        source.write_text(
            "#include <stdio.h>\n"
            "#include <stdlib.h>\n"
            "#include <string.h>\n"
            "int main(int argc, char **argv) {\n"
            '    if (argc > 1 && strcmp(argv[1], "--version") == 0) {\n'
            '        const char *marker = getenv("FIXTURE_MARKER");\n'
            '        if (marker) { FILE *handle = fopen(marker, "w"); if (handle) fclose(handle); }\n'
            '        puts("opendumper ' + version + '"); return 0;\n'
            "    }\n"
            '    if (argc > 1 && strcmp(argv[1], "--help") == 0) { puts("usage"); return 0; }\n'
            "    if (argc > 100) puts(\"FIXTURE-SALT-' + salt + '\");\n"
            "    return 0;\n"
            "}\n",
            encoding="utf-8",
        )
        subprocess.run(
            ["cc", "-O2", "-o", str(output), str(source)],
            env={**os.environ, "LC_ALL": "C"},
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=True,
        )
        return output.read_bytes()

    def make_archive(self, version, *, script=None, binary_bytes=None, members=None):
        top = f"opendumper-{version}-{TARGET_TRIPLE}"
        path = self.tmp / f"archive-{version}-{len(list(self.tmp.glob('archive-*')))}.tar.gz"
        with tarfile.open(path, "w:gz") as archive:
            if members is not None:
                for member in members:
                    archive.addfile(member)
            else:
                if binary_bytes is not None:
                    data = binary_bytes
                elif script is not None:
                    data = script.encode()
                else:
                    data = self.compile_binary(version)
                info = tarfile.TarInfo(f"{top}/bin/opendumper")
                info.size = len(data)
                info.mode = 0o755
                archive.addfile(info, io.BytesIO(data))
        return path, top

    def tar_member(self, name, *, kind=tarfile.REGTYPE, data=b"", linkname=""):
        info = tarfile.TarInfo(name)
        info.type = kind
        info.linkname = linkname
        info.size = len(data) if kind == tarfile.REGTYPE else 0
        info.mode = 0o755
        return info, data

    def setup_release(
        self,
        version="0.1.0",
        *,
        script=None,
        members=None,
        sums=True,
        sums_entry=True,
        checksum="ok",
        asset=True,
        tag=True,
        latest=True,
        latest_effective=None,
    ):
        urls = self.release_urls(version)
        archive, _top = self.make_archive(version, script=script, members=members)
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        if checksum == "bad":
            digest = ("0" if digest[0] != "0" else "1") + digest[1:]
        sums_file = self.tmp / f"SHA256SUMS-{version}"
        if sums_entry:
            sums_file.write_text(f"{digest}  {urls['asset_name']}\n", encoding="utf-8")
        else:
            sums_file.write_text(f"{'0' * 64}  another-file.tar.gz\n", encoding="utf-8")

        if latest:
            effective = latest_effective or urls["tag"]
            self.responses[LATEST_URL] = {"status": 200, "effective": effective}
        if tag:
            self.responses[urls["tag"]] = {"status": 200, "effective": urls["tag"]}
        if sums:
            self.responses[urls["sums"]] = {"status": 200, "file": str(sums_file)}
        if asset:
            self.responses[urls["asset"]] = {"status": 200, "file": str(archive)}
        self.responses.setdefault(urls["tag"], {"status": 404})
        self.responses.setdefault(urls["sums"], {"status": 404})
        self.responses.setdefault(urls["asset"], {"status": 404})
        return {"version": version, "archive": archive, "sums_file": sums_file, **urls}

    def existing_binary(self, version="0.0.9"):
        # A real ELF executable: the installer only executes a target that
        # starts with the ELF magic, never an arbitrary script.
        data = self.compile_binary(version, salt="existing")
        self.install_dir.mkdir(parents=True, exist_ok=True)
        self.target.write_bytes(data)
        self.target.chmod(0o755)
        return self.target

    def metadata_text(self, version, digest, asset=None):
        asset = asset or f"opendumper-{version}-{TARGET_TRIPLE}.tar.gz"
        return (
            "schema=1\n"
            f"version={version}\n"
            f"sha256={digest}\n"
            f"asset={asset}\n"
        )

    def write_metadata(self, version, digest=None):
        self.install_dir.mkdir(parents=True, exist_ok=True)
        if digest is None:
            digest = hashlib.sha256(self.target.read_bytes()).hexdigest()
        path = self.install_dir / ".opendumper.install"
        path.write_text(self.metadata_text(version, digest), encoding="utf-8")
        return path

    def metadata_path(self):
        return self.install_dir / ".opendumper.install"

    def requested_lines(self):
        if not self.log.exists():
            return []
        return self.log.read_text(encoding="utf-8").splitlines()

    def requested_urls(self):
        return [line.split("\t", 1)[0] for line in self.requested_lines()]

    def requested_args(self):
        return [json.loads(line.split("\t", 1)[1]) for line in self.requested_lines()]

    def assert_target_version(self, version):
        self.assertTrue(self.target.is_file(), f"{self.target} does not exist")
        output = subprocess.check_output([str(self.target), "--version"], text=True).strip()
        self.assertEqual(output, f"opendumper {version}")

    def assert_no_staging_left(self):
        persistent = {".opendumper.install", ".opendumper.lock"}
        leftovers = [
            path
            for path in (self.install_dir.glob(".opendumper.*") if self.install_dir.exists() else [])
            if path.name not in persistent
        ]
        self.assertEqual(leftovers, [])

    def assert_no_temp_left(self):
        self.assertEqual(list(self.tmpdir.iterdir()), [])

    # --- success cases ----------------------------------------------------

    def test_installs_latest_stable(self):
        self.setup_release()
        result = self.run_installer()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assert_target_version("0.1.0")
        self.assertIn("installed at", result.stdout)
        self.assertIn("is not on PATH", result.stderr)
        self.assert_no_temp_left()
        urls = self.requested_urls()
        asset = self.release_urls("0.1.0")["asset"]
        sums = self.release_urls("0.1.0")["sums"]
        self.assertLess(urls.index(LATEST_URL), urls.index(sums))
        self.assertLess(urls.index(sums), urls.index(asset))
        first_args = self.requested_args()[0]
        self.assertEqual(first_args[0], "-q")
        self.assertIn("--proto", first_args)
        self.assertIn("=https", first_args)
        self.assertIn("--proto-redir", first_args)
        self.assertNotIn("--insecure", first_args)

    def test_installs_pinned_version(self):
        self.setup_release(version="0.1.0")
        result = self.run_installer(env={"OPENDUMPER_VERSION": "0.1.0"})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assert_target_version("0.1.0")
        self.assertIn(f"{RELEASE_BASE}/tag/v0.1.0", self.requested_urls())

    def test_pinned_version_with_v_prefix(self):
        self.setup_release(version="0.1.0")
        result = self.run_installer(env={"OPENDUMPER_VERSION": "v0.1.0"})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assert_target_version("0.1.0")

    def test_rerun_same_version_is_idempotent(self):
        self.setup_release()
        first = self.run_installer()
        self.assertEqual(first.returncode, 0, first.stderr)
        before = self.target.read_bytes()
        second = self.run_installer()
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertIn("already installed", second.stdout)
        self.assertEqual(self.target.read_bytes(), before)
        self.assert_no_staging_left()

    def test_updates_an_existing_installation(self):
        self.existing_binary("0.0.9")
        self.write_metadata("0.0.9")
        self.setup_release(version="0.1.0")
        result = self.run_installer()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assert_target_version("0.1.0")
        self.assertIn("updating to opendumper 0.1.0", result.stderr)
        self.assert_no_staging_left()

    def test_explicit_downgrade(self):
        self.existing_binary("0.1.0")
        self.write_metadata("0.1.0")
        self.setup_release(version="0.0.9")
        result = self.run_installer(env={"OPENDUMPER_VERSION": "0.0.9"})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assert_target_version("0.0.9")

    def test_custom_install_dir(self):
        custom = self.tmp / "custom" / "bin"
        self.setup_release()
        result = self.run_installer(env={"OPENDUMPER_INSTALL_DIR": str(custom)})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue((custom / "opendumper").is_file())
        self.assertFalse(self.target.exists())

    def test_noninteractive_without_a_tty(self):
        self.setup_release()
        result = self.run_installer(env={"OPENDUMPER_NONINTERACTIVE": "1"})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assert_target_version("0.1.0")

    def test_dry_run_changes_nothing(self):
        self.setup_release()
        result = self.run_installer(env={"OPENDUMPER_DRY_RUN": "1"})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(self.install_dir.exists())
        self.assertNotIn(self.release_urls("0.1.0")["asset"], self.requested_urls())
        self.assertIn("dry run: would install opendumper 0.1.0", result.stdout)

    def test_path_warning_gives_guidance(self):
        self.setup_release()
        result = self.run_installer()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"export PATH='{self.install_dir}':$PATH", result.stderr)

    def test_no_path_warning_when_install_dir_is_on_path(self):
        self.setup_release()
        path = f"{self.install_dir}:{self.shim}:{self.tools}"
        result = self.run_installer(env={"PATH": path})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotIn("is not on PATH", result.stderr)

    def test_path_warning_is_not_emitted_when_install_dir_is_last(self):
        self.setup_release()
        path = f"{self.shim}:{self.tools}:{self.install_dir}"
        result = self.run_installer(env={"PATH": path})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotIn("is not on PATH", result.stderr)

    def test_missing_runtime_dependency_is_reported_not_installed(self):
        self.setup_release()
        result = self.run_installer()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assert_target_version("0.1.0")
        self.assertIn("cdrdao was not found", result.stderr)
        self.assertIn("toc2cue was not found", result.stderr)
        self.assertFalse((self.install_dir / "cdrdao").exists())
        self.assertFalse((self.shim / "cdrdao").exists())

    def test_present_runtime_dependencies_are_reported(self):
        self.add_tool("cdrdao")
        self.add_tool("toc2cue")
        self.setup_release()
        result = self.run_installer()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("cdrdao and toc2cue found", result.stderr)
        self.assertNotIn("cdrdao was not found", result.stderr)

    def test_force_reinstalls_the_same_version(self):
        self.setup_release()
        first = self.run_installer()
        self.assertEqual(first.returncode, 0, first.stderr)
        second = self.run_installer(env={"OPENDUMPER_FORCE": "1"})
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertIn("installed at", second.stdout)
        self.assert_no_staging_left()

    def test_help(self):
        result = self.run_installer("--help")
        self.assertEqual(result.returncode, 0)
        for variable in (
            "OPENDUMPER_VERSION",
            "OPENDUMPER_INSTALL_DIR",
            "OPENDUMPER_NONINTERACTIVE",
            "OPENDUMPER_DRY_RUN",
            "OPENDUMPER_FORCE",
        ):
            self.assertIn(variable, result.stdout)

    # --- HTTP and metadata failures ---------------------------------------

    def test_http_403_is_a_network_error(self):
        self.setup_release(latest=False)
        self.responses[LATEST_URL] = {"status": 403}
        result = self.run_installer()
        self.assertEqual(result.returncode, 4, result.stderr)
        self.assertIn("HTTP 403", result.stderr)

    def test_http_404_for_latest_is_a_release_error(self):
        self.setup_release(latest=False)
        self.responses[LATEST_URL] = {"status": 404}
        result = self.run_installer()
        self.assertEqual(result.returncode, 5, result.stderr)

    def test_http_429_is_a_network_error(self):
        self.setup_release(latest=False)
        self.responses[LATEST_URL] = {"status": 429}
        result = self.run_installer()
        self.assertEqual(result.returncode, 4, result.stderr)
        self.assertIn("rate limited", result.stderr)

    def test_http_500_is_a_network_error(self):
        self.setup_release(latest=False)
        self.responses[LATEST_URL] = {"status": 500}
        result = self.run_installer()
        self.assertEqual(result.returncode, 4, result.stderr)

    def test_network_failure_is_reported(self):
        self.setup_release(latest=False)
        self.responses[LATEST_URL] = {"status": 0}
        result = self.run_installer()
        self.assertEqual(result.returncode, 4, result.stderr)
        self.assertIn("network error", result.stderr)

    def test_malformed_latest_response_does_not_guess(self):
        self.setup_release(latest=False)
        self.responses[LATEST_URL] = {
            "status": 200,
            "effective": f"{RELEASE_BASE}/expanded_assets/not-a-tag",
        }
        result = self.run_installer()
        self.assertEqual(result.returncode, 5, result.stderr)
        self.assertFalse(self.target.exists())

    def test_pinned_release_not_found(self):
        self.setup_release(tag=False)
        result = self.run_installer(env={"OPENDUMPER_VERSION": "9.9.9"})
        self.assertEqual(result.returncode, 5, result.stderr)

    def test_missing_asset(self):
        self.setup_release(asset=False)
        result = self.run_installer()
        self.assertEqual(result.returncode, 5, result.stderr)
        self.assertIn("asset", result.stderr)
        self.assertFalse(self.target.exists())

    def test_missing_sums(self):
        self.setup_release(sums=False)
        result = self.run_installer()
        self.assertEqual(result.returncode, 5, result.stderr)
        self.assertIn("SHA256SUMS", result.stderr)
        self.assertFalse(self.target.exists())

    def test_missing_checksum_entry(self):
        self.setup_release(sums_entry=False)
        result = self.run_installer()
        self.assertEqual(result.returncode, 5, result.stderr)
        self.assertIn("exactly one entry", result.stderr)

    def test_duplicate_checksum_entries_are_rejected(self):
        release = self.setup_release()
        text = release["sums_file"].read_text(encoding="utf-8")
        release["sums_file"].write_text(text + text, encoding="utf-8")
        result = self.run_installer()
        self.assertEqual(result.returncode, 5, result.stderr)
        self.assertIn("exactly one entry", result.stderr)

    def test_uppercase_checksum_digest_is_rejected(self):
        release = self.setup_release()
        digest, name = release["sums_file"].read_text(encoding="utf-8").split()
        release["sums_file"].write_text(f"{digest.upper()}  {name}\n", encoding="utf-8")
        result = self.run_installer()
        self.assertEqual(result.returncode, 5, result.stderr)
        self.assertIn("lowercase hexadecimal", result.stderr)

    def test_short_checksum_digest_is_rejected(self):
        release = self.setup_release()
        _digest, name = release["sums_file"].read_text(encoding="utf-8").split()
        release["sums_file"].write_text(f"abc123  {name}\n", encoding="utf-8")
        result = self.run_installer()
        self.assertEqual(result.returncode, 5, result.stderr)
        self.assertIn("64-character", result.stderr)

    def test_checksum_mismatch_keeps_the_existing_binary(self):
        self.existing_binary("0.0.9")
        before = self.target.read_bytes()
        self.setup_release(checksum="bad")
        result = self.run_installer()
        self.assertEqual(result.returncode, 6, result.stderr)
        self.assertIn("SHA-256 mismatch", result.stderr)
        self.assertEqual(self.target.read_bytes(), before)
        self.assert_no_temp_left()

    # --- platform and environment -----------------------------------------

    def test_unsupported_os(self):
        self.add_uname_shim()
        self.setup_release()
        result = self.run_installer(env={"FAKE_UNAME_S": "Darwin", "FAKE_UNAME_M": "x86_64"})
        self.assertEqual(result.returncode, 3, result.stderr)
        self.assertIn("unsupported operating system", result.stderr)
        self.assertFalse(self.target.exists())

    def test_unsupported_architecture(self):
        self.add_uname_shim()
        self.setup_release()
        result = self.run_installer(env={"FAKE_UNAME_S": "Linux", "FAKE_UNAME_M": "aarch64"})
        self.assertEqual(result.returncode, 3, result.stderr)
        self.assertIn("unsupported CPU architecture", result.stderr)
        self.assertFalse(self.target.exists())

    def test_install_dir_permission_failure(self):
        if os.geteuid() == 0:
            self.skipTest("running as root; permission failure cannot be simulated")
        readonly = self.tmp / "readonly"
        readonly.mkdir()
        readonly.chmod(0o555)
        self.setup_release()
        result = self.run_installer(env={"OPENDUMPER_INSTALL_DIR": str(readonly / "bin")})
        self.assertEqual(result.returncode, 7, result.stderr)
        self.assertIn("install directory", result.stderr)

    def test_invalid_version_is_rejected_without_execution(self):
        marker = self.tmp / "pwned"
        result = self.run_installer(
            env={"OPENDUMPER_VERSION": f"1.2.3; touch {marker}"}
        )
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertFalse(marker.exists())

    def test_invalid_install_dir_is_rejected(self):
        result = self.run_installer(env={"OPENDUMPER_INSTALL_DIR": "relative/bin"})
        self.assertEqual(result.returncode, 2, result.stderr)

    def test_install_dir_with_newline_is_rejected(self):
        result = self.run_installer(env={"OPENDUMPER_INSTALL_DIR": f"{self.tmp}/a\nb"})
        self.assertEqual(result.returncode, 2, result.stderr)

    def test_install_dir_with_parent_component_is_rejected(self):
        result = self.run_installer(env={"OPENDUMPER_INSTALL_DIR": str(self.tmp / "a" / ".." / "b")})
        self.assertEqual(result.returncode, 2, result.stderr)

    def test_invalid_boolean_is_rejected(self):
        result = self.run_installer(env={"OPENDUMPER_DRY_RUN": "maybe"})
        self.assertEqual(result.returncode, 2, result.stderr)

    def test_unknown_argument_is_rejected(self):
        result = self.run_installer("--verbose")
        self.assertEqual(result.returncode, 2, result.stderr)

    # --- existing files and atomicity -------------------------------------

    def test_existing_unknown_file_is_not_overwritten(self):
        self.install_dir.mkdir(parents=True)
        marker = self.tmp / "existing-was-executed"
        self.target.write_text(
            f"#!/bin/sh\ntouch '{marker}'\necho something-else\n", encoding="utf-8"
        )
        self.target.chmod(0o755)
        before = self.target.read_bytes()
        self.setup_release()
        result = self.run_installer()
        self.assertEqual(result.returncode, 7, result.stderr)
        self.assertIn("refusing to overwrite", result.stderr)
        self.assertEqual(self.target.read_bytes(), before)
        self.assertFalse(marker.exists(), "an unrecognised existing file must not be executed")

    def test_dry_run_does_not_execute_an_unknown_existing_file(self):
        self.install_dir.mkdir(parents=True)
        marker = self.tmp / "existing-was-executed-in-dry-run"
        self.target.write_text(
            f"#!/bin/sh\ntouch '{marker}'\necho something-else\n", encoding="utf-8"
        )
        self.target.chmod(0o755)
        self.setup_release()
        result = self.run_installer(env={"OPENDUMPER_DRY_RUN": "1"})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(marker.exists(), "dry run must not execute the existing target")

    def test_non_regular_target_is_refused_without_a_force_hint(self):
        (self.install_dir / "opendumper").mkdir(parents=True)
        self.setup_release()
        result = self.run_installer(env={"OPENDUMPER_FORCE": "1"})
        self.assertEqual(result.returncode, 7, result.stderr)
        self.assertIn("not a regular file", result.stderr)
        self.assertNotIn("OPENDUMPER_FORCE=1", result.stderr)

    def test_symlink_target_is_refused_even_with_force(self):
        self.install_dir.mkdir(parents=True)
        real = self.tmp / "real-binary"
        real.write_text(binary_script("0.0.9"), encoding="utf-8")
        real.chmod(0o755)
        self.target.symlink_to(real)
        self.setup_release()
        result = self.run_installer(env={"OPENDUMPER_FORCE": "1"})
        self.assertEqual(result.returncode, 7, result.stderr)
        self.assertTrue(self.target.is_symlink())
        self.assertEqual(real.read_text(encoding="utf-8"), binary_script("0.0.9"))

    def test_force_overwrites_an_unknown_file(self):
        self.install_dir.mkdir(parents=True)
        self.target.write_text("#!/bin/sh\necho something-else\n", encoding="utf-8")
        self.target.chmod(0o755)
        self.setup_release()
        result = self.run_installer(env={"OPENDUMPER_FORCE": "1"})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assert_target_version("0.1.0")

    def test_failed_staged_verification_keeps_the_existing_binary(self):
        self.existing_binary("0.0.9")
        self.write_metadata("0.0.9")
        before = self.target.read_bytes()
        self.setup_release(script=binary_script("0.1.0", version_ok=False))
        result = self.run_installer()
        self.assertEqual(result.returncode, 9, result.stderr)
        self.assertEqual(self.target.read_bytes(), before)
        self.assert_no_staging_left()

    def test_failed_help_verification_keeps_the_existing_binary(self):
        self.existing_binary("0.0.9")
        self.write_metadata("0.0.9")
        before = self.target.read_bytes()
        self.setup_release(script=binary_script("0.1.0", help_ok=False))
        result = self.run_installer()
        self.assertEqual(result.returncode, 9, result.stderr)
        self.assertEqual(self.target.read_bytes(), before)
        self.assert_no_staging_left()

    def test_post_install_verification_failure_restores_the_existing_binary(self):
        self.existing_binary("0.0.9")
        self.write_metadata("0.0.9")
        before = self.target.read_bytes()
        # Runs from the temporary staging name, fails once installed as
        # `opendumper`, so only the post-replacement check can catch it.
        script = (
            "#!/bin/sh\n"
            'case "$0" in */opendumper) exit 1 ;; esac\n'
            'case "${1:-}" in\n'
            '  --version) echo "opendumper 0.1.0" ;;\n'
            "  --help) exit 0 ;;\n"
            "esac\n"
        )
        self.setup_release(script=script)
        result = self.run_installer()
        self.assertEqual(result.returncode, 9, result.stderr)
        self.assertEqual(self.target.read_bytes(), before)
        self.assert_no_staging_left()
        self.assert_target_version("0.0.9")

    def test_partial_backup_failure_never_replaces_the_existing_binary(self):
        self.existing_binary("0.0.9")
        self.write_metadata("0.0.9")
        before = self.target.read_bytes()
        real_cp = shutil.which("cp")
        # Force the cp fallback (ln fails) and make the backup copy fail after
        # a partial write. The incomplete backup must never be restored.
        (self.shim / "ln").write_text("#!/bin/sh\nexit 1\n", encoding="utf-8")
        (self.shim / "ln").chmod(0o755)
        (self.shim / "cp").write_text(
            "#!/bin/sh\n"
            'for last in "$@"; do :; done\n'
            'case $last in\n'
            "  *.opendumper.backup.*) printf partial > \"$last\"; exit 1 ;;\n"
            "esac\n"
            f'exec "{real_cp}" "$@"\n',
            encoding="utf-8",
        )
        (self.shim / "cp").chmod(0o755)
        self.setup_release()
        result = self.run_installer()
        self.assertEqual(result.returncode, 7, result.stderr)
        self.assertEqual(self.target.read_bytes(), before)
        self.assert_no_staging_left()

    def test_dry_run_does_not_execute_an_elf_existing_target(self):
        self.existing_binary("0.0.9")
        marker = self.tmp / "elf-was-executed"
        self.setup_release()
        result = self.run_installer(
            env={"OPENDUMPER_DRY_RUN": "1", "FIXTURE_MARKER": str(marker)}
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(marker.exists(), "dry run must not execute the existing ELF target")

    # --- archive validation -----------------------------------------------

    def test_invalid_archive(self):
        self.existing_binary("0.0.9")
        before = self.target.read_bytes()
        urls = self.release_urls("0.1.0")
        bad = self.tmp / "bad.tar.gz"
        bad.write_bytes(b"this is not a gzip tar archive")
        sums = self.tmp / "SHA256SUMS-bad"
        sums.write_text(f"{hashlib.sha256(bad.read_bytes()).hexdigest()}  {urls['asset_name']}\n")
        self.responses[LATEST_URL] = {"status": 200, "effective": urls["tag"]}
        self.responses[urls["sums"]] = {"status": 200, "file": str(sums)}
        self.responses[urls["asset"]] = {"status": 200, "file": str(bad)}
        result = self.run_installer()
        self.assertEqual(result.returncode, 8, result.stderr)
        self.assertEqual(self.target.read_bytes(), before)
        self.assert_no_temp_left()

    def test_path_traversal_archive_is_rejected(self):
        member, data = self.tar_member("../evil.txt", data=b"pwned")
        self.setup_release(members=[member])
        result = self.run_installer()
        self.assertEqual(result.returncode, 8, result.stderr)
        self.assertIn("traversal", result.stderr)
        self.assertFalse((self.tmp / "evil.txt").exists())
        self.assertFalse(self.target.exists())

    def test_absolute_path_archive_is_rejected(self):
        member, _data = self.tar_member("/tmp/evil.txt")
        self.setup_release(members=[member])
        result = self.run_installer()
        self.assertEqual(result.returncode, 8, result.stderr)
        self.assertIn("absolute path", result.stderr)

    def test_symlink_archive_is_rejected(self):
        outside = self.tmp / "outside"
        outside.mkdir()
        link, _data = self.tar_member(
            f"opendumper-0.1.0-{TARGET_TRIPLE}/bin",
            kind=tarfile.SYMTYPE,
            linkname=str(outside),
        )
        file_info, data = self.tar_member(
            f"opendumper-0.1.0-{TARGET_TRIPLE}/bin/opendumper",
            data=b"#!/bin/sh\nexit 0\n",
        )
        self.setup_release(members=[link, file_info])
        result = self.run_installer()
        self.assertEqual(result.returncode, 8, result.stderr)
        self.assertIn("non-regular", result.stderr)
        self.assertEqual(list(outside.iterdir()), [])

    def test_hardlink_archive_is_rejected(self):
        link, _data = self.tar_member(
            f"opendumper-0.1.0-{TARGET_TRIPLE}/bin/opendumper",
            kind=tarfile.LNKTYPE,
            linkname="/etc/passwd",
        )
        self.setup_release(members=[link])
        result = self.run_installer()
        self.assertEqual(result.returncode, 8, result.stderr)

    def test_unexpected_top_level_entry_is_rejected(self):
        member, _data = self.tar_member("other/file.txt")
        self.setup_release(members=[member])
        result = self.run_installer()
        self.assertEqual(result.returncode, 8, result.stderr)
        self.assertIn("unexpected entry", result.stderr)


    # --- CR-01 / CR-03: identification without execution ------------------

    def test_unknown_elf_is_not_executed(self):
        self.existing_binary("0.0.9")
        marker = self.tmp / "unknown-elf-executed"
        self.setup_release()
        result = self.run_installer(env={"FIXTURE_MARKER": str(marker)})
        self.assertEqual(result.returncode, 7, result.stderr)
        self.assertFalse(marker.exists(), "an unknown existing ELF must not be executed")
        self.assertIn("refusing to overwrite", result.stderr)

    def test_version_spoofing_elf_is_not_trusted(self):
        # It prints the requested version, but its hash is not the release one.
        self.existing_binary("0.1.0")
        marker = self.tmp / "spoof-executed"
        self.setup_release()
        result = self.run_installer(env={"FIXTURE_MARKER": str(marker)})
        self.assertEqual(result.returncode, 7, result.stderr)
        self.assertFalse(marker.exists(), "a version string alone must not identify an install")

    def test_force_does_not_execute_an_unknown_elf(self):
        self.existing_binary("0.0.9")
        marker = self.tmp / "force-executed"
        self.setup_release(script=binary_script("0.1.0"))
        result = self.run_installer(env={"OPENDUMPER_FORCE": "1", "FIXTURE_MARKER": str(marker)})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(marker.exists(), "FORCE must not execute the existing binary either")
        self.assert_target_version("0.1.0")

    def test_modified_same_version_is_not_treated_as_installed(self):
        self.existing_binary("0.0.9")
        # Metadata claims the same version but a different content hash.
        self.write_metadata("0.0.9", "f" * 64)
        self.setup_release()
        result = self.run_installer()
        self.assertEqual(result.returncode, 7, result.stderr)
        self.assertIn("refusing to overwrite", result.stderr)

    def test_corrupt_metadata_is_not_trusted(self):
        self.existing_binary("0.0.9")
        self.install_dir.mkdir(parents=True, exist_ok=True)
        self.metadata_path().write_text(
            "schema=1\nversion=0.0.9\nsha256=not-a-hash\nasset=x\n", encoding="utf-8"
        )
        self.setup_release()
        result = self.run_installer()
        self.assertEqual(result.returncode, 7, result.stderr)

    def test_missing_metadata_for_a_different_version_needs_force(self):
        self.existing_binary("0.0.9")
        self.setup_release()
        result = self.run_installer()
        self.assertEqual(result.returncode, 7, result.stderr)
        self.assertIn("OPENDUMPER_FORCE=1", result.stderr)

    def test_genuine_binary_is_recognised_without_metadata(self):
        self.existing_binary("0.1.0")
        # Make the existing content exactly the release binary.
        archive_binary = self.compile_binary("0.1.0")
        self.target.write_bytes(archive_binary)
        self.target.chmod(0o755)
        self.setup_release()
        result = self.run_installer()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("already installed", result.stdout)

    def test_metadata_is_written_and_matches_the_binary(self):
        self.setup_release()
        result = self.run_installer()
        self.assertEqual(result.returncode, 0, result.stderr)
        metadata = self.metadata_path().read_text(encoding="utf-8")
        self.assertIn("schema=1\n", metadata)
        self.assertIn("version=0.1.0\n", metadata)
        digest = hashlib.sha256(self.target.read_bytes()).hexdigest()
        self.assertIn(f"sha256={digest}\n", metadata)

    # --- CR-02: locking ---------------------------------------------------

    def test_lock_blocks_a_concurrent_install_and_recovers(self):
        self.setup_release()
        self.install_dir.mkdir(parents=True)
        lock_path = self.install_dir / ".opendumper.lock"
        with open(lock_path, "w", encoding="utf-8") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            blocked = self.run_installer()
            self.assertEqual(blocked.returncode, 10, blocked.stderr)
            self.assertIn("another opendumper installation is running", blocked.stderr)
            self.assertFalse(self.target.exists())
        recovered = self.run_installer()
        self.assertEqual(recovered.returncode, 0, recovered.stderr)
        self.assert_target_version("0.1.0")

    def test_lock_blocks_concurrent_update_and_downgrade(self):
        self.existing_binary("0.1.0")
        self.write_metadata("0.1.0")
        self.setup_release(version="0.0.9")
        self.install_dir.mkdir(parents=True, exist_ok=True)
        lock_path = self.install_dir / ".opendumper.lock"
        with open(lock_path, "w", encoding="utf-8") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            blocked = self.run_installer(env={"OPENDUMPER_VERSION": "0.0.9"})
            self.assertEqual(blocked.returncode, 10, blocked.stderr)
        done = self.run_installer(env={"OPENDUMPER_VERSION": "0.0.9"})
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assert_target_version("0.0.9")

    # --- CR-04: signals ---------------------------------------------------

    def hanging_binary(self, version="0.1.0"):
        return (
            "#!/bin/sh\n"
            'case "$0" in */opendumper) touch "$FIXTURE_MARKER"; while [ -e "$FIXTURE_WAIT" ]; do sleep 0.1; done ;; esac\n'
            'case "${1:-}" in\n'
            f'  --version) echo "opendumper {version}" ;;\n'
            "  --help) exit 0 ;;\n"
            "esac\n"
        )

    def popen_installer(self, env):
        self.config.write_text(json.dumps(self.responses), encoding="utf-8")
        return subprocess.Popen(
            ["sh", str(INSTALLER)],
            cwd=self.tmp,
            env=self.env(**env),
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            start_new_session=True,
        )

    def wait_for(self, path):
        for _ in range(200):
            if path.exists():
                return
            time.sleep(0.02)
        self.fail(f"{path} was not created in time")

    def test_signal_after_first_install_removes_the_unverified_binary(self):
        marker = self.tmp / "post-replace"
        wait_file = self.tmp / "post-replace-wait"
        wait_file.touch()
        self.setup_release(script=self.hanging_binary())
        process = self.popen_installer(
            {"FIXTURE_MARKER": str(marker), "FIXTURE_WAIT": str(wait_file)}
        )
        self.addCleanup(lambda: process.poll() is None and os.killpg(process.pid, signal.SIGKILL))
        self.wait_for(marker)
        os.killpg(process.pid, signal.SIGTERM)
        wait_file.unlink()
        process.wait(timeout=30)
        self.assertEqual(process.returncode, 143)
        self.assertFalse(self.target.exists())
        self.assert_no_staging_left()

    def test_signals_during_update_restore_the_previous_binary(self):
        for signum in (signal.SIGINT, signal.SIGHUP, signal.SIGTERM):
            with self.subTest(signal=signum):
                shutil.rmtree(self.install_dir, ignore_errors=True)
                self.existing_binary("0.0.9")
                self.write_metadata("0.0.9")
                before = self.target.read_bytes()
                marker = self.tmp / f"post-replace-{signum}"
                wait_file = self.tmp / f"post-replace-wait-{signum}"
                wait_file.touch()
                self.setup_release(script=self.hanging_binary())
                process = self.popen_installer(
                    {"FIXTURE_MARKER": str(marker), "FIXTURE_WAIT": str(wait_file)}
                )
                self.addCleanup(
                    lambda p=process: p.poll() is None and os.killpg(p.pid, signal.SIGKILL)
                )
                self.wait_for(marker)
                os.killpg(process.pid, signum)
                wait_file.unlink()
                process.wait(timeout=30)
                self.assertEqual(process.returncode, 128 + signum)
                self.assertEqual(self.target.read_bytes(), before)
                self.assert_no_staging_left()

    # --- CR-05: bounded binary execution ----------------------------------

    def add_short_timeout_shim(self):
        real = shutil.which("timeout")
        (self.shim / "timeout").write_text(
            "#!/bin/sh\n"
            '[ "$1" = "-k" ] && { shift; shift; }\n'
            "shift\n"
            f'exec "{real}" -k 1 1 "$@"\n',
            encoding="utf-8",
        )
        (self.shim / "timeout").chmod(0o755)

    def test_version_check_hang_is_bounded(self):
        self.add_short_timeout_shim()
        self.setup_release(script="#!/bin/sh\nsleep 60\n")
        result = self.run_installer()
        self.assertEqual(result.returncode, 9, result.stderr)
        self.assertIn("timed out", result.stderr)

    def test_help_check_hang_is_bounded(self):
        self.add_short_timeout_shim()
        self.setup_release(
            script=(
                "#!/bin/sh\n"
                'case "${1:-}" in\n'
                '  --version) echo "opendumper 0.1.0" ;;\n'
                "  --help) sleep 60 ;;\n"
                "esac\n"
            )
        )
        result = self.run_installer()
        self.assertEqual(result.returncode, 9, result.stderr)
        self.assertIn("timed out", result.stderr)

    # --- CR-07: required tools --------------------------------------------

    def test_missing_required_tool_is_reported(self):
        (self.tools / "head").unlink()
        result = self.run_installer()
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("required tool 'head'", result.stderr)

    # --- CR-08: PATH guidance is safe to copy -----------------------------

    def test_path_guidance_is_safe_for_special_characters(self):
        marker = self.tmp / "path-guidance-executed"
        weird = self.tmp / f"weird'$(touch {marker})`id`\\dir"
        self.setup_release()
        result = self.run_installer(env={"OPENDUMPER_INSTALL_DIR": str(weird)})
        self.assertEqual(result.returncode, 0, result.stderr)
        line = next(line for line in result.stderr.splitlines() if "export PATH=" in line)
        word = line.split("export PATH=", 1)[1].rsplit(":$PATH", 1)[0]
        evaluated = subprocess.check_output(["sh", "-c", f"printf '%s' {word}"], text=True)
        self.assertEqual(evaluated, str(weird))
        self.assertFalse(marker.exists(), "the quoted guidance must not expand command substitutions")

    # --- CR-02 / CR-06: rollback failure ----------------------------------

    def test_failed_restore_reports_the_backup_path_and_keeps_it(self):
        self.existing_binary("0.0.9")
        self.write_metadata("0.0.9")
        old = self.target.read_bytes()
        real_mv = shutil.which("mv")
        (self.shim / "mv").write_text(
            "#!/bin/sh\n"
            'for arg in "$@"; do\n'
            "  case $arg in *.opendumper.backup.*) exit 1 ;; esac\n"
            "done\n"
            f'exec "{real_mv}" "$@"\n',
            encoding="utf-8",
        )
        (self.shim / "mv").chmod(0o755)
        script = (
            "#!/bin/sh\n"
            'case "$0" in */opendumper) exit 1 ;; esac\n'
            'case "${1:-}" in --version) echo "opendumper 0.1.0" ;; --help) exit 0 ;; esac\n'
        )
        self.setup_release(script=script)
        result = self.run_installer()
        self.assertEqual(result.returncode, 9, result.stderr)
        self.assertIn("could not restore", result.stderr)
        backups = [path for path in self.install_dir.glob(".opendumper.backup.*")]
        self.assertEqual(len(backups), 1)
        self.assertEqual(backups[0].read_bytes(), old)


    # --- archive edge cases (PAX, duplicates, redirects) ------------------

    def test_pax_path_override_is_rejected(self):
        import tarfile as _tarfile
        top = f"opendumper-0.1.0-{TARGET_TRIPLE}"
        path = self.tmp / "pax.tar.gz"
        with _tarfile.open(path, "w:gz", format=_tarfile.PAX_FORMAT) as archive:
            data = b"#!/bin/sh\nexit 0\n"
            info = _tarfile.TarInfo(f"{top}/bin/opendumper")
            info.size = len(data)
            info.mode = 0o755
            info.pax_headers = {"path": "../evil"}
            archive.addfile(info, io.BytesIO(data))
        self.setup_release()
        release = self.release_urls("0.1.0")
        sums = self.tmp / "SHA256SUMS-pax"
        sums.write_text(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {release['asset_name']}\n")
        self.responses[release["sums"]] = {"status": 200, "file": str(sums)}
        self.responses[release["asset"]] = {"status": 200, "file": str(path)}
        result = self.run_installer()
        self.assertEqual(result.returncode, 8, result.stderr)
        self.assertFalse((self.tmp / "evil").exists())

    def test_duplicate_archive_entries_are_rejected(self):
        import tarfile as _tarfile
        top = f"opendumper-0.1.0-{TARGET_TRIPLE}"
        path = self.tmp / "duplicate.tar.gz"
        with _tarfile.open(path, "w:gz") as archive:
            for _ in range(2):
                data = b"#!/bin/sh\nexit 0\n"
                info = _tarfile.TarInfo(f"{top}/bin/opendumper")
                info.size = len(data)
                info.mode = 0o755
                archive.addfile(info, io.BytesIO(data))
        self.setup_release()
        release = self.release_urls("0.1.0")
        sums = self.tmp / "SHA256SUMS-duplicate"
        sums.write_text(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {release['asset_name']}\n")
        self.responses[release["sums"]] = {"status": 200, "file": str(sums)}
        self.responses[release["asset"]] = {"status": 200, "file": str(path)}
        result = self.run_installer()
        self.assertEqual(result.returncode, 8, result.stderr)
        self.assertIn("duplicate entries", result.stderr)

    def test_pinned_release_redirected_elsewhere_is_rejected(self):
        path = f"/releases/tag/v0.1.0"
        self.responses[f"{RELEASE_BASE}{path}"] = {
            "status": 200,
            "effective": f"{RELEASE_BASE}/tag/v9.9.9",
        }
        result = self.run_installer(env={"OPENDUMPER_VERSION": "0.1.0"})
        self.assertEqual(result.returncode, 5, result.stderr)


if __name__ == "__main__":
    unittest.main()
