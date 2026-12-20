#!/usr/bin/env python3
"""Offline tests for architecture_baseline.py."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import architecture_baseline as baseline  # noqa: E402


def diagnostic(rule: str = "AA-RS-008", file: str = "src/a.rs", precision: str = "UNRESOLVED") -> dict:
    return {
        "rule_id": rule,
        "package": "pkg",
        "module": "pkg::a",
        "file": file,
        "message": "incomplete",
        "precision": precision,
    }


class BaselineTests(unittest.TestCase):
    def test_counts_duplicate_fingerprints(self) -> None:
        counts = baseline.current_counts([diagnostic(), diagnostic()])
        self.assertEqual(sum(counts.values()), 2)

    def test_ignores_non_unresolved(self) -> None:
        counts = baseline.current_counts([diagnostic(precision="CONFIRMED")])
        self.assertEqual(counts, Counter())

    def test_new_occurrence_of_existing_fingerprint_is_detected(self) -> None:
        baseline_counts = Counter({baseline.fingerprint(diagnostic()): 1})
        current = Counter({baseline.fingerprint(diagnostic()): 2})
        new, stale = baseline.compare(baseline_counts, current)
        self.assertEqual(sum(new.values()), 1)
        self.assertEqual(stale, {})

    def test_stale_entry_is_reported(self) -> None:
        baseline_counts = Counter({baseline.fingerprint(diagnostic()): 2})
        current = Counter({baseline.fingerprint(diagnostic()): 1})
        new, stale = baseline.compare(baseline_counts, current)
        self.assertEqual(new, {})
        self.assertEqual(sum(stale.values()), 1)

    def test_equal_counts_are_clean(self) -> None:
        counts = Counter({baseline.fingerprint(diagnostic()): 1})
        new, stale = baseline.compare(counts, counts)
        self.assertEqual((new, stale), ({}, {}))

    def test_different_rule_or_file_is_a_different_fingerprint(self) -> None:
        self.assertNotEqual(
            baseline.fingerprint(diagnostic(rule="AA-RS-001")),
            baseline.fingerprint(diagnostic(rule="AA-RS-008")),
        )
        self.assertNotEqual(
            baseline.fingerprint(diagnostic(file="src/a.rs")),
            baseline.fingerprint(diagnostic(file="src/b.rs")),
        )

    def test_malformed_report_is_an_error(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            report = Path(directory) / "report.json"
            report.write_text('["garbage"]')
            with self.assertRaises(ValueError):
                baseline.load_report(str(report))

    def test_cli_fails_on_new_unresolved(self) -> None:
        script = Path(__file__).resolve().parent.parent / "architecture_baseline.py"
        with tempfile.TemporaryDirectory() as directory:
            report = Path(directory) / "report.json"
            baseline_path = Path(directory) / "baseline.json"
            report.write_text(json.dumps([diagnostic()]))
            baseline_path.write_text(
                json.dumps({"schema_version": 1, "architecture_unresolved": {}})
            )
            result = subprocess.run(
                [
                    sys.executable,
                    str(script),
                    "--report",
                    str(report),
                    "--baseline",
                    str(baseline_path),
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(result.returncode, 1, result.stderr)

    def test_cli_passes_when_baselined(self) -> None:
        script = Path(__file__).resolve().parent.parent / "architecture_baseline.py"
        with tempfile.TemporaryDirectory() as directory:
            report = Path(directory) / "report.json"
            baseline_path = Path(directory) / "baseline.json"
            report.write_text(json.dumps([diagnostic()]))
            baseline_path.write_text(
                json.dumps(
                    {
                        "schema_version": 1,
                        "architecture_unresolved": {baseline.fingerprint(diagnostic()): 1},
                    }
                )
            )
            result = subprocess.run(
                [
                    sys.executable,
                    str(script),
                    "--report",
                    str(report),
                    "--baseline",
                    str(baseline_path),
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)

    def test_baseline_loader_rejects_bad_schema(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "baseline.json"
            path.write_text('{"schema_version": 99, "architecture_unresolved": {}}')
            with self.assertRaises(ValueError):
                baseline.load_baseline(str(path))


if __name__ == "__main__":
    unittest.main()
