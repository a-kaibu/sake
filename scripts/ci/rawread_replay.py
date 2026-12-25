#!/usr/bin/env python3
"""Compare the four ordered _read cases without retaining raw streams."""
import argparse
from pathlib import Path
import subprocess
import sys
import tempfile

CASES = (("b", 12), ("t", 11), ("w", 5), ("c", 5))


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("guest", type=Path)
    args.add_argument("--host", type=Path, help="test-only Sake real-host helper; omit only on native Windows")
    ns = args.parse_args()
    if ns.host is None and sys.platform != "win32":
        print("rawread: native replay requires Windows", file=sys.stderr)
        return 1
    golden = Path(__file__).resolve().parents[2] / "guest" / "rawread.golden"
    try:
        guest = ns.guest.resolve(strict=True)
        host = ns.host.resolve(strict=True) if ns.host is not None else None
        rows = golden.read_bytes().splitlines(keepends=True)
        if len(rows) != sum(count for _, count in CASES):
            print("rawread: unexpected comparison record size", file=sys.stderr)
            return 1
        offset = 0
        for mode, count in CASES:
            part = rows[offset:offset + count]
            offset += count
            if part[0] != ("rawread.case=0x%08x\r\n" % ord(mode)).encode("ascii") or part[-1] != b"rawread: complete\r\n":
                print("rawread: invalid comparison record for mode " + mode, file=sys.stderr)
                return 1
            cmd = [guest, mode] if host is None else [host, mode, guest]
            flags = subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0
            with tempfile.TemporaryDirectory(prefix="sake-rawread-") as scratch:
                result = subprocess.run(cmd, cwd=scratch, shell=False, stdin=subprocess.DEVNULL,
                                        stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                        creationflags=flags, timeout=4, check=False)
            if result.returncode != 42 or result.stderr or result.stdout != b"".join(part):
                print("rawread: output or exit differs in mode " + mode, file=sys.stderr)
                return 1
    except (OSError, subprocess.TimeoutExpired):
        print("rawread: cannot run the comparison or a case timed out", file=sys.stderr)
        return 1
    print("ok        " + ("Windows native" if host is None else "sake real host") + " rawread (b/t/w/c)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
