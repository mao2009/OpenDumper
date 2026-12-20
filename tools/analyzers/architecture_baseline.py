#!/usr/bin/env python3
"""Compare architecture-analyzer UNRESOLVED diagnostics with a reviewed baseline.

The baseline is a multiset of fingerprints, not a simple count: an existing
diagnostic that appears one more time is a new occurrence and fails. Stale
entries are reported so resolved diagnostics can be removed deliberately.

Usage:
  architecture_baseline.py --report target/analyzer-reports/architecture-analyzer-rs.out \
      --baseline tools/analyzers/architecture-baseline.json
  architecture_baseline.py ... --update   # explicit, reviewed baseline change
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from collections import Counter


def load_report(path: str) -> list[dict]:
    with open(path, encoding="utf-8") as handle:
        data = json.load(handle)
    if not isinstance(data, list):
        raise ValueError("architecture report must be a JSON array")
    for item in data:
        if not isinstance(item, dict):
            raise ValueError("architecture report contains a non-object entry")
        if "precision" not in item:
            raise ValueError("architecture report entry has no precision field")
    return data


def fingerprint(diagnostic: dict) -> str:
    fields = (
        diagnostic.get("rule_id", ""),
        diagnostic.get("package", ""),
        diagnostic.get("module", ""),
        diagnostic.get("file", ""),
        diagnostic.get("message", ""),
        diagnostic.get("precision", ""),
    )
    return "|".join(str(field) for field in fields)


def current_counts(diagnostics: list[dict]) -> Counter:
    return Counter(
        fingerprint(item) for item in diagnostics if item.get("precision") == "UNRESOLVED"
    )


def load_baseline(path: str) -> Counter:
    with open(path, encoding="utf-8") as handle:
        data = json.load(handle)
    if data.get("schema_version") != 1:
        raise ValueError("unsupported baseline schema_version")
    entries = data.get("architecture_unresolved")
    if not isinstance(entries, dict):
        raise ValueError("baseline has no architecture_unresolved object")
    baseline = Counter()
    for key, value in entries.items():
        if not isinstance(value, int) or value < 1:
            raise ValueError(f"invalid baseline count for {key!r}")
        baseline[key] = value
    return baseline


def compare(baseline: Counter, current: Counter) -> tuple[dict[str, int], dict[str, int]]:
    new = {key: value - baseline.get(key, 0) for key, value in current.items() if value > baseline.get(key, 0)}
    stale = {key: value - current.get(key, 0) for key, value in baseline.items() if current.get(key, 0) < value}
    return new, stale


def write_baseline(path: str, current: Counter) -> None:
    data = {
        "schema_version": 1,
        "architecture_unresolved": dict(sorted(current.items())),
    }
    temporary = f"{path}.tmp"
    with open(temporary, "w", encoding="utf-8") as handle:
        json.dump(data, handle, indent=2, sort_keys=True)
        handle.write("\n")
    os.replace(temporary, path)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", required=True)
    parser.add_argument("--baseline", required=True)
    parser.add_argument(
        "--update",
        action="store_true",
        help="replace the baseline with the current report (explicit, reviewable change)",
    )
    args = parser.parse_args()

    try:
        current = current_counts(load_report(args.report))
        if args.update:
            write_baseline(args.baseline, current)
            print(f"baseline updated: {args.baseline} ({sum(current.values())} entries)")
            return 0
        baseline = load_baseline(args.baseline)
    except (OSError, ValueError, json.JSONDecodeError) as error:
        print(f"BASELINE_ERROR: {error}", file=sys.stderr)
        return 2

    new, stale = compare(baseline, current)
    for key, count in sorted(new.items()):
        print(f"NEW: +{count} {key}")
    for key, count in sorted(stale.items()):
        print(f"STALE: -{count} {key}")
    if new:
        print(
            f"FAILED: {sum(new.values())} new UNRESOLVED diagnostic(s); "
            "review them and update the baseline explicitly only if justified",
            file=sys.stderr,
        )
        return 1
    print(f"OK: {sum(current.values())} UNRESOLVED diagnostic(s), all baselined")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
