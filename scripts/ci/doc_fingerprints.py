"""Keep the stock doc gate and report selected Cargo units, not raw JSON."""

import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

WATCH = ("sake", "sake-guestbuild", "sake-testkit", "sake-crt", "sake-node", "sake-prof", "sake-bench")
TARGETS = {name.replace("-", "_"): name for name in WATCH}
KEY = r"[0-9a-f]{16}"
LIMIT = 16


def ids(paths, key):
    result = set()
    try:
        for path in paths:
            match = key(path)
            if re.fullmatch(KEY, match):
                result.add(match)
                if len(result) > LIMIT:
                    return None
    except OSError:
        return None
    return result


def snapshot(target):
    root = target / "debug"  # cargo test の native test profile
    result = {}
    for package in WATCH:
        leaf = f"lib-{package.replace('-', '_')}.json"
        old = ids((root / ".fingerprint").glob(f"{package}-*/{leaf}"),
                  lambda path: path.parent.name.removeprefix(package + "-"))
        new = ids((root / "build" / package).glob(f"*/fingerprint/{leaf}"),
                  lambda path: path.parent.parent.name)
        result[package] = sorted(old | new) if old is not None and new is not None and len(old | new) <= LIMIT else None
    return result


def report(stage, **fields):
    print("doc-fingerprint " + json.dumps({"stage": stage, **fields}, sort_keys=True), flush=True)


def artifact(record):
    target = record["target"]
    name = target["name"]
    if name not in TARGETS or not set(target["crate_types"]).intersection(("lib", "rlib", "cdylib")):
        return None
    pattern = re.compile(rf"lib{re.escape(name)}-({KEY})\.(?:rlib|rmeta|so)")
    keys = {found[1] for f in record["filenames"] if (found := pattern.fullmatch(Path(f).name))}
    profile = record["profile"]
    return {
        "package": TARGETS[name],
        "unit": next(iter(keys)) if len(keys) == 1 else None,
        "kind": target["kind"],
        "fresh": record["fresh"],
        "features": record["features"],
        "opt": profile["opt_level"],
        "debug": profile["debuginfo"],
        "test": profile["test"],
    }


def classify(row, before, after):
    prev, now, key = before[row["package"]], after[row["package"]], row["unit"]
    if row["fresh"]:
        return "fresh"
    if prev is None or not now or key not in now:
        return "unmatched"
    if key in prev:
        return "known-id-rebuilt"
    return "new-variant" if prev else "unseeded-id"


def observe(command, target):
    before = snapshot(target)
    report("after-nextest", units=before)
    observed = []
    truncated = False
    started = time.monotonic()
    build_s = None
    try:
        # Cargo renders normal diagnostics to inherited stderr; retain Rustdoc's
        # actual stdout and only replace machinery records with the small report.
        cargo = subprocess.Popen([*command, "--message-format=json-render-diagnostics"], stdout=subprocess.PIPE)
    except FileNotFoundError as error:
        print(error, file=sys.stderr)
        return 127
    except OSError as error:
        print(error, file=sys.stderr)
        return 126
    with cargo:
        for line in cargo.stdout:
            try:
                event = json.loads(line) if line.startswith(b"{") else None
            except ValueError:
                event = None
            reason = event.get("reason") if isinstance(event, dict) else None
            if reason == "compiler-artifact":
                try:
                    row = artifact(event)
                except (KeyError, TypeError, ValueError):
                    row = None
                if row:
                    if len(observed) < 2 * LIMIT:
                        observed.append(row)
                    else:
                        truncated = True
            elif reason == "build-finished":
                build_s = round(time.monotonic() - started, 3)
            elif reason == "compiler-message":
                message = event.get("message")
                rendered = message.get("rendered") if isinstance(message, dict) else None
                if isinstance(rendered, str) and rendered:
                    print(rendered, end="", file=sys.stderr, flush=True)
            elif reason != "build-script-executed":
                sys.stdout.buffer.write(line)
                sys.stdout.buffer.flush()
        status = cargo.wait()
    after = snapshot(target)
    for row in observed:
        report("doc-artifact", **row, disposition=classify(row, before, after))
    report("after-docs", units=after, build_s=build_s, elapsed_s=round(time.monotonic() - started, 3),
           status=status, truncated=truncated)
    return 128 - status if status < 0 else status


if __name__ == "__main__":
    target_dir = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
    if sys.argv[1:] == ["after-examples"]:
        report("after-examples", units=snapshot(target_dir))
    elif len(sys.argv) == 1:
        sys.exit(observe(["cargo", "test", "--workspace", "--locked", "--doc"], target_dir))
    else:
        sys.exit("usage: doc_fingerprints.py [after-examples]")
