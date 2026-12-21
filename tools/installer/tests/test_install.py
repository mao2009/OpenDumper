#!/usr/bin/env python3
"""Offline tests for the OpenDumper installer (install.sh).

The installer is executed as a black box with:
  - a fake `curl` on PATH that serves fixture responses from a JSON config,
  - a `bin` directory containing only the host tools the installer needs,
  - a temporary HOME, install directory and TMPDIR.

No network access is required. Run with:
    python3 -m unittest discover -s tools/installer/tests -p 'test_*.py'
"""

import hashlib
import io
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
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
    "--retry", "--retry-delay",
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

    def compile_binary(self, version):
        if shutil.which("cc") is None:
            self.skipTest("cc is required to build the ELF fixture")
        source = self.tmp / f"fixture-{version}.c"
        output = self.tmp / f"fixture-{version}"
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
        data = self.compile_binary(version)
        self.install_dir.mkdir(parents=True, exist_ok=True)
        self.target.write_bytes(data)
        self.target.chmod(0o755)
        return self.target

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
        leftovers = list(self.install_dir.glob(".opendumper.*")) if self.install_dir.exists() else []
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

    def test_rerun_same_version_is_idempotent_and_skips_download(self):
        self.setup_release()
        first = self.run_installer()
        self.assertEqual(first.returncode, 0, first.stderr)
        self.log.unlink()
        second = self.run_installer()
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertIn("already installed", second.stdout)
        self.assertNotIn(self.release_urls("0.1.0")["asset"], self.requested_urls())

    def test_updates_an_existing_installation(self):
        self.existing_binary("0.0.9")
        self.setup_release(version="0.1.0")
        result = self.run_installer()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assert_target_version("0.1.0")
        self.assertIn("replacing existing installation", result.stderr)
        self.assert_no_staging_left()

    def test_explicit_downgrade(self):
        self.existing_binary("0.1.0")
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
        self.assertIn(f'export PATH="{self.install_dir}:$PATH"', result.stderr)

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
        before = self.target.read_bytes()
        self.setup_release(script=binary_script("0.1.0", version_ok=False))
        result = self.run_installer()
        self.assertEqual(result.returncode, 9, result.stderr)
        self.assertEqual(self.target.read_bytes(), before)
        self.assert_no_staging_left()

    def test_failed_help_verification_keeps_the_existing_binary(self):
        self.existing_binary("0.0.9")
        before = self.target.read_bytes()
        self.setup_release(script=binary_script("0.1.0", help_ok=False))
        result = self.run_installer()
        self.assertEqual(result.returncode, 9, result.stderr)
        self.assertEqual(self.target.read_bytes(), before)
        self.assert_no_staging_left()

    def test_post_install_verification_failure_restores_the_existing_binary(self):
        self.existing_binary("0.0.9")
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


if __name__ == "__main__":
    unittest.main()
