"""Fail when RustSec reports a vulnerability or an unreviewed maintenance warning."""
import argparse
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def identity(entry):
    return entry["crate"], entry["version"], entry["advisory"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("audit", type=Path)
    args = parser.parse_args()
    audit = json.loads(args.audit.read_text(encoding="utf-8-sig"))
    reviewed = {
        identity(entry)
        for entry in json.loads((ROOT / "docs/dependencies/maintenance-review.json").read_text(encoding="utf-8"))
        if entry["assessment"].strip()
    }
    observed = {
        (entry["package"]["name"], entry["package"]["version"], entry["advisory"]["id"])
        for entry in audit["warnings"].get("unmaintained", [])
    }
    new = observed - reviewed
    for item in sorted(new):
        print("Unreviewed maintenance warning:", *item)
    if audit["vulnerabilities"]["count"] or new:
        raise SystemExit("Dependency assessment failed")
    print(f"{len(observed)} reviewed maintenance warnings, no known vulnerability reports")
