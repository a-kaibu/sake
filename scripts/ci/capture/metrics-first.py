"""Run the same i386 PE in three fresh Windows processes. Report only fixed fields."""

import hashlib
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile


MODES = ((0, "no-w"), (1, "one-w"), (3, "three-w"))
FIELDS = (
    ("caption_first.pixels", 4095),
    ("caption_first.last_error", 65535),
    ("caption_repeat.pixels", 4095),
    ("caption_repeat.last_error", 65535),
    ("size_first.pixels", 4095),
    ("size_first.last_error", 65535),
    ("size_repeat.pixels", 4095),
    ("size_repeat.last_error", 65535),
)


class CaptureError(Exception):
    """A fixed message safe for the capture log."""


def quiet(command, failure, timeout):
    result = subprocess.run(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                            stdin=subprocess.DEVNULL, timeout=timeout, check=False)
    if result.returncode:
        raise CaptureError(failure)


def build(directory):
    lib = directory / "libsake_guestbuild.rlib"
    builder = directory / ("builder.exe" if os.name == "nt" else "builder")
    try:
        quiet(["rustup", "show", "active-toolchain"], "pinned Rust toolchain not active", 30)
    except CaptureError:
        quiet(["rustup", "toolchain", "install", "--profile", "minimal"],
              "pinned Rust toolchain unavailable", 240)
    quiet(["rustc", "--edition=2024", "--crate-type", "rlib", "--crate-name", "sake_guestbuild",
           "crates/sake-guestbuild/src/lib.rs", "-o", lib], "stock guest builder failed", 45)
    quiet(["rustc", "--edition=2024", "scripts/ci/capture/metrics-first-build.rs",
           "--extern", f"sake_guestbuild={lib}", "-o", builder], "capture build adapter failed", 45)
    quiet([builder, directory], "i386 guest build failed", 60)
    return directory / "metrics_first_capture.exe"


def verify_pe(contents):
    if len(contents) < 64 or contents[:2] != b"MZ":
        raise CaptureError("fixture is not PE")
    at = struct.unpack_from("<I", contents, 0x3c)[0]
    if not 64 <= at <= len(contents) - 26:
        raise CaptureError("invalid PE header offset")
    if (contents[at:at + 4] != b"PE\x00\x00"
            or struct.unpack_from("<H", contents, at + 4)[0] != 0x14c
            or struct.unpack_from("<H", contents, at + 24)[0] != 0x10b):
        raise CaptureError("fixture is not PE32 i386")


def parse(stdout, mode):
    fields = (("prelude", 3),) + FIELDS
    rows = stdout.split(b"\r\n")
    if len(rows) != len(fields) + 1 or rows[-1]:
        raise CaptureError("unexpected line count or endings")
    numbers = []
    for row, (key, maximum) in zip(rows[:-1], fields, strict=True):
        match = re.fullmatch(re.escape(key.encode("ascii")) + rb"=0x([0-9a-f]{8})", row)
        if not match:
            raise CaptureError("unexpected capture syntax")
        number = int(match[1], 16)
        if number > maximum:
            raise CaptureError("out-of-scope capture value")
        numbers.append(number)
    if numbers[0] != mode:
        raise CaptureError("unexpected prelude count")
    return numbers[1:]


def observe(fixture, mode, directory):
    output = directory / "stdout.bin"
    error = directory / "stderr.bin"
    # No tokens or runner metadata are passed to the observed guest.
    guest_env = {"SystemRoot": os.environ["SystemRoot"]}
    with output.open("wb") as stdout, error.open("wb") as stderr:
        ran = subprocess.run([fixture, str(mode)], cwd=directory, env=guest_env,
                             stdout=stdout, stderr=stderr, stdin=subprocess.DEVNULL,
                             timeout=15, check=False)
    code = ran.returncode & 0xffffffff
    if code != 42 or output.stat().st_size > 384 or error.stat().st_size != 0:
        return code, None
    return code, parse(output.read_bytes(), mode)


def main():
    if os.name != "nt":
        raise SystemExit("native Windows runner required")
    try:
        with tempfile.TemporaryDirectory(prefix="sake-metrics-first-", dir=os.environ["RUNNER_TEMP"]) as temp:
            directory = Path(temp)
            fixture = build(directory)
            if fixture.stat().st_size > 131072:
                raise CaptureError("fixture exceeds size bound")
            contents = fixture.read_bytes()
            verify_pe(contents)
            print(f"fixture_sha256={hashlib.sha256(contents).hexdigest()}", flush=True)
            complete = True
            for mode, scope in MODES:
                code, numbers = observe(fixture, mode, directory)
                print(f"scope={scope} exit={code}", flush=True)
                if numbers is None:
                    complete = False
                    continue
                for (name, _), number in zip(FIELDS, numbers, strict=True):
                    print(f"scope={scope} {name}={number}", flush=True)
            if not complete:
                raise CaptureError("capture did not complete every scope")
    except (OSError, KeyError, ValueError, subprocess.TimeoutExpired):
        raise SystemExit("capture setup or subprocess failed") from None
    except CaptureError as error:
        raise SystemExit(str(error)) from None


if __name__ == "__main__":
    main()
