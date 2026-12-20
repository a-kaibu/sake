"""Verify exact Kani 0.68.0 harness receipts without relying on console text."""

import json
import sys


def verify(report, names):
    expected = set(names)
    if not expected or len(expected) != len(names):
        raise ValueError("expected exact, distinct harness names")
    verification = report["verification_results"]
    summary = verification["summary"]
    counts = {
        "total_harnesses": len(expected),
        "executed": len(expected),
        "successful": len(expected),
        "failed": 0,
    }
    if summary["status"] != "completed" or any(
        type(summary[key]) is not int or summary[key] != value
        for key, value in counts.items()
    ):
        raise ValueError("Kani did not successfully complete the exact batch")
    seen = set()
    for result in verification["results"]:
        name = result["harness_id"]
        if name in seen or name not in expected or result["status"] != "Success":
            raise ValueError("Kani recorded a duplicate, extra or failing harness")
        seen.add(name)
    if seen != expected:
        raise ValueError("Kani did not record every requested harness")


def main():
    path, *names = sys.argv[1:]
    try:
        with open(path, encoding="utf-8") as receipt:
            verify(json.load(receipt), names)
    except (OSError, KeyError, TypeError, ValueError) as error:
        sys.exit(f"invalid Kani receipt: {error}")


if __name__ == "__main__":
    main()
