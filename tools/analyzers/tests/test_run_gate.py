#!/usr/bin/env python3
"""Wrapper-level regression tests for tools/analyzers/run.sh.

These tests use fake analyzer executables, stamps and a temporary lock. They
never fetch or build the real analyzers and never touch the network, media or
the repository's analyzer work directory.
"""

from __future__ import annotations

import hashlib
import json
import os
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
RUN = REPO / "tools" / "analyzers" / "run.sh"

TOOLS = [
    ("architecture-analyzer-rs", "arch", "cargo-architecture"),
    ("documentation-analyzer-rs", "doc", "documentation-analyzer-cli"),
    ("knowledge-base-rs", "kb", "knowledge-base"),
    ("quality-scope-analyzer-rs", "qs", "quality-scope-cli"),
]

FAKE = """#!/bin/sh
name="$(basename "$0")"
case "$name" in
  arch) cat "$FAKE_ARCH_JSON"; exit "${FAKE_ARCH_EXIT:-0}" ;;
  doc)  cat "$FAKE_DOC_JSON";  exit "${FAKE_DOC_EXIT:-0}" ;;
  kb)   cat "$FAKE_KB_JSON";   exit "${FAKE_KB_EXIT:-0}" ;;
  qs)   cat "$FAKE_QS_JSON";   exit "${FAKE_QS_EXIT:-0}" ;;
esac
exit 1
"""


def git(*args: str) -> str:
    return subprocess.check_output(["git", "-C", str(REPO), *args], text=True).strip()


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def worktree_only_documentation() -> dict:
    return {
        "schemaVersion": 1,
        "verification": {
            "outcome": "worktree-only",
            "checks": [
                {"id": "worktree", "required": True, "state": "executed", "result": "pass", "reason": None},
                {"id": "base-diff", "required": True, "state": "skipped", "result": "not-evaluated", "reason": "no base"},
                {"id": "trusted-contract", "required": False, "state": "not-applicable", "result": "not-evaluated", "reason": "no base"},
            ],
        },
    }


def documentation_report(base: str) -> dict:
    return {
        "schemaVersion": 1,
        "verification": {
            "outcome": "pass",
            "checks": [
                {"id": "worktree", "required": True, "state": "executed", "result": "pass", "reason": None},
                {"id": "base-diff", "required": True, "state": "executed", "result": "pass", "reason": None},
                {"id": "trusted-contract", "required": True, "state": "executed", "result": "pass", "reason": None},
            ],
            "base": {"requested": True, "resolvedSha": base, "contractAtBase": "present"},
            "trustedContract": {
                "source": "caller-supplied",
                "correspondence": "not-verified",
                "path": "/tmp/trusted-documentation.contract.json",
            },
        },
    }


class GateHarness:
    def __init__(self, scenario: dict):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        self.reports = self.root / "reports"
        self.base = git("rev-parse", "origin/main")
        self.head = git("rev-parse", "HEAD")
        self.scenario = scenario
        self.payloads: dict[str, Path] = {}
        self._write_fakes()
        self._write_lock()
        self._write_payloads()

    def close(self) -> None:
        self.temp.cleanup()

    def _write_fakes(self) -> None:
        for _, binary, _ in TOOLS:
            path = self.bin / binary
            path.write_text(FAKE)
            path.chmod(path.stat().st_mode | stat.S_IXUSR)

    def _write_lock(self) -> None:
        source = "1" * 40
        lines = [
            "# test lock",
        ]
        for name, binary, package in TOOLS:
            lines.append(
                f"{name}\thttps://github.com/mao2009/{name}\t{source}\t{binary}\t{package}\tsupported\tyes\tMIT"
            )
        self.lock = self.root / "analyzers.lock"
        self.lock.write_text("\n".join(lines) + "\n")
        for name, binary, _ in TOOLS:
            executable = self.bin / binary
            stamp = self.bin / f"{name}.stamp"
            stamp.write_text(
                "schema_version=1\n"
                f"tool={name}\n"
                f"binary={binary}\n"
                f"source_sha={source}\n"
                f"binary_sha256={sha256(executable)}\n"
                "attempt=test\n"
            )

    def _payloads_for(self) -> dict[str, object]:
        base = self.base
        head = self.head
        payloads: dict[str, object] = {
            "arch": [],
            "doc": documentation_report(base),
            "kb": {"outcome": "passed", "passed": True, "diagnostics": [], "error_kinds": []},
            "qs": {
                "schema_version": 1,
                "summary": {
                    "state": "PASS",
                    "exit_code": 0,
                    "counts": {"errors": 0, "warnings": 0, "infos": 0},
                },
                "head": {"resolved": head},
            },
        }
        for key, value in self.scenario.get("payloads", {}).items():
            payloads[key] = value(base, head) if callable(value) else value
        return payloads

    def _write_payloads(self) -> None:
        for key, payload in self._payloads_for().items():
            path = self.root / f"{key}.json"
            path.write_text(json.dumps(payload))
            self.payloads[key] = path

    def run(self, base_unavailable: bool = False) -> subprocess.CompletedProcess:
        env = {
            **os.environ,
            "ANALYZERS_LOCK": str(self.lock),
            "ANALYZERS_WORK_DIR": str(self.root),
            "FAKE_ARCH_JSON": str(self.payloads["arch"]),
            "FAKE_DOC_JSON": str(self.payloads["doc"]),
            "FAKE_KB_JSON": str(self.payloads["kb"]),
            "FAKE_QS_JSON": str(self.payloads["qs"]),
        }
        for key, value in self.scenario.get("exits", {}).items():
            env[f"FAKE_{key.upper()}_EXIT"] = str(value)
        args = [str(RUN), "--all", "--format", "json", "--report-dir", str(self.reports)]
        if base_unavailable:
            args += ["--base-unavailable", "test:no-base"]
        else:
            args += ["--base", self.base]
        return subprocess.run(args, cwd=REPO, env=env, capture_output=True, text=True, check=False)

    def statuses(self) -> dict[str, str]:
        summary = self.reports / "summary.tsv"
        result: dict[str, str] = {}
        for line in summary.read_text().splitlines():
            fields = line.split("\t")
            if len(fields) >= 3:
                result[fields[0]] = fields[2]
        return result


class GateTests(unittest.TestCase):
    def run_case(self, scenario: dict, base_unavailable: bool = False):
        harness = GateHarness(scenario)
        self.addCleanup(harness.close)
        result = harness.run(base_unavailable=base_unavailable)
        return harness, result

    def test_all_analyzers_succeed(self) -> None:
        harness, result = self.run_case({})
        self.assertEqual(result.returncode, 0, result.stderr)
        statuses = harness.statuses()
        self.assertEqual(set(statuses), {name for name, _, _ in TOOLS})
        self.assertTrue(all(status == "PASS" for status in statuses.values()), statuses)

    def test_new_unresolved_fails_the_gate(self) -> None:
        # This is the CA-001 regression: the old exit-code capture reported PASS.
        new_item = {
            "rule_id": "AA-RS-008",
            "package": "pkg",
            "module": "pkg::new",
            "file": "src/new.rs",
            "message": "new unresolved",
            "precision": "UNRESOLVED",
        }
        harness, result = self.run_case({"payloads": {"arch": [new_item]}})
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(harness.statuses()["architecture-analyzer-rs"], "INCOMPLETE_SCOPE")

    def test_malformed_architecture_report_is_an_error(self) -> None:
        harness, result = self.run_case({"payloads": {"arch": ["garbage"]}})
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertEqual(harness.statuses()["architecture-analyzer-rs"], "ERROR")

    def test_analyzer_process_failure_is_not_success(self) -> None:
        harness, result = self.run_case({"exits": {"arch": 1}})
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(harness.statuses()["architecture-analyzer-rs"], "VIOLATION")

    def test_missing_quality_scope_head_is_an_error(self) -> None:
        harness, result = self.run_case(
            {
                "payloads": {
                    "qs": {
                        "schema_version": 1,
                        "summary": {
                            "state": "PASS",
                            "exit_code": 0,
                            "counts": {"errors": 0, "warnings": 0, "infos": 0},
                        },
                    }
                }
            }
        )
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertEqual(harness.statuses()["quality-scope-analyzer-rs"], "ERROR")

    def test_mismatched_quality_scope_head_is_an_error(self) -> None:
        harness, result = self.run_case(
            {
                "payloads": {
                    "qs": lambda _base, _head: {
                        "schema_version": 1,
                        "summary": {
                            "state": "PASS",
                            "exit_code": 0,
                            "counts": {"errors": 0, "warnings": 0, "infos": 0},
                        },
                        "head": {"resolved": "0" * 40},
                    }
                }
            }
        )
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertEqual(harness.statuses()["quality-scope-analyzer-rs"], "ERROR")

    def test_no_target_is_not_a_pass(self) -> None:
        harness, result = self.run_case(
            {"payloads": {"doc": worktree_only_documentation()}},
            base_unavailable=True,
        )
        self.assertEqual(result.returncode, 4, result.stderr)
        self.assertEqual(harness.statuses()["quality-scope-analyzer-rs"], "NO_TARGET")

    def test_partial_success_is_not_overall_success(self) -> None:
        harness, result = self.run_case(
            {
                "exits": {"kb": 1},
                "payloads": {
                    "kb": {
                        "outcome": "knowledge_violation",
                        "passed": False,
                        "diagnostics": [],
                        "error_kinds": [],
                    }
                },
            }
        )
        self.assertNotEqual(result.returncode, 0)
        statuses = harness.statuses()
        self.assertEqual(statuses["knowledge-base-rs"], "VIOLATION")
        self.assertEqual(statuses["quality-scope-analyzer-rs"], "PASS")


if __name__ == "__main__":
    unittest.main()
