#!/usr/bin/env python3
"""Disposable native observation; do not make this a permanent guest or golden."""

import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile
import time


PINS = {
    "guest/frame.c": "6af95e4565342dfba9c019039aa3cde876c6120e",
    "guest/frame.golden": "182c1083174ee64a1cc9ab6833765292b3419e73",
    "guest/out.h": "b363f6d64b7abcfc1010a14a825b525519d7fb41",
    "guest/user.h": "99abd939e9631f3ac72796becb2ff2d5e4f0288e",
    "guest/win.h": "b6a5f28dc02f962e320f30084bcbc387b6e5de03",
    "guest/kernel32.def": "7fec3c7c1361e5e2f49c5bbbbdf525e5cbbd9ca4",
    "guest/user32.def": "2e23b5146a67708c2b7ce26234e9b9baacfe9756",
    "scripts/ci/windowinfo_observe.c": "7d49b1bd6384dc941f0bf953506e2d0bdc75006e",
}
BRANCH = "dot/sake-windowinfo-4db864a3"
EXPECTED = {
    "kernel32.dll": {
        "ExitProcess", "GetLastError", "GetModuleHandleA", "GetProcAddress",
        "GetStdHandle", "SetLastError", "WriteFile",
    },
    "user32.dll": {
        "AdjustWindowRect", "AdjustWindowRectEx", "ClientToScreen", "CreateWindowExA",
        "DefWindowProcA", "DestroyWindow", "GetClientRect", "GetSystemMetrics",
        "GetWindowLongA", "GetWindowRect", "RegisterClassA", "ScreenToClient",
    },
}
ANCHOR = b"destroy.placed: begin\r\n"
FIXED = ("scope", "ret", "error", "cb", "payload.changed", "guard.ok")
DETAILS = (
    "window.left", "window.top", "window.right", "window.bottom",
    "client.left", "client.top", "client.right", "client.bottom",
    "style", "ex_style", "status", "border_x", "border_y", "atom.class", "creator",
)
ROW = re.compile(rb"winfo\.([a-z._]+)=0x([0-9a-f]{8})\r\n")


class Blocked(Exception):
    pass


def check(ok, code):
    if not ok:
        raise Blocked(code)


def git_blob(data):
    return hashlib.sha1(b"blob " + str(len(data)).encode() + b"\0" + data).hexdigest()


def split_frame(golden):
    check(git_blob(golden) == PINS["guest/frame.golden"], "frame_pin")
    check(golden.count(ANCHOR) == 1, "frame_anchor")
    pre, tail = golden.split(ANCHOR)
    return pre, ANCHOR + tail


def observe(golden, stdout, stderr, code):
    check(not stderr and code == 42 and len(stdout) <= 8192, "native_exit_or_output")
    pre, tail = split_frame(golden)
    check(len(stdout) > len(pre) + len(tail) and stdout.startswith(pre)
          and stdout.endswith(tail), "frame_baseline")
    raw = stdout[len(pre):-len(tail)]
    rows = list(ROW.finditer(raw))
    check(b"".join(m.group() for m in rows) == raw, "row_format")
    records = iter((m[1].decode("ascii"), int(m[2], 16)) for m in rows)

    def take(name):
        actual, value = next(records, ("", -1))
        check(actual == name, "row_order")
        return value

    check(take("ready") == 1, "not_ready")
    check(take("module") == 1, "no_user32")
    resolved, resolve_error = take("resolved"), take("resolve.error")
    check(resolved == 1, "not_resolved")

    def scope(number):
        fields = {key: take(key) for key in FIXED}
        check(fields["scope"] == number and fields["cb"] == 60
              and fields["guard.ok"] == 1 and fields["payload.changed"] <= 56, "scope_bounds")
        if fields["ret"]:
            fields.update((key, take(key)) for key in DETAILS)
        return fields

    live, null = scope(1), scope(2)
    check(take("complete") == 2 and next(records, None) is None, "completion")
    check(live["ret"] != 0 and live["payload.changed"] > 0, "live_return")
    # These are independently observed getters in the byte-matched hidden frame.
    # The client rectangle is in screen coordinates, unlike GetClientRect alone.
    check([live[k] for k in DETAILS[:8]] == [100, 50, 740, 530, 108, 81, 732, 522]
          and live["style"] == 0x04CA0000 and live["ex_style"] == 0x100
          and live["atom.class"] == 1, "frame_relative_contract")
    check(null["ret"] == 0, "null_return")

    return {
        "scopes": 2, "frame_bytes_equal": 1, "guards_ok": 1,
        "resolve_error": resolve_error,
        "live_ret": live["ret"], "live_error": live["error"],
        "live_payload_changed": live["payload.changed"], "status": live["status"],
        "border_x": live["border_x"], "border_y": live["border_y"], "creator": live["creator"],
        "null_ret": null["ret"], "null_error": null["error"],
        "null_payload_changed": null["payload.changed"],
    }


def validate_pe(pe, report, expected=EXPECTED):
    check(len(pe) > 512 and pe[:2] == b"MZ", "image_header")
    header, = struct.unpack_from("<I", pe, 0x3c)
    check(0x40 <= header <= len(pe) - 26 and pe[header:header + 6] == b"PE\0\0\x4c\x01"
          and pe[header + 24:header + 26] == b"\x0b\x01", "image_abi")
    report = "\n".join(report.decode("ascii", errors="replace").splitlines())
    tables = re.findall(r"^Import \{\n(.*?)^}", report, re.MULTILINE | re.DOTALL)
    check(len(tables) == len(expected) and "\nDelayImport {" not in report, "import_table")
    seen = {}
    for body in tables:
        names = re.findall(r"^  Name: ([^\n]+)$", body, re.MULTILINE)
        symbols = re.findall(r"^  Symbol: ([A-Za-z][A-Za-z0-9_]*) \([0-9]+\)$", body, re.MULTILINE)
        check(len(names) == 1 and names[0].lower() not in seen, "import_library")
        check(len(symbols) == len(set(symbols))
              and len(symbols) == len(re.findall(r"^  Symbol:", body, re.MULTILINE)), "import_symbols")
        seen[names[0].lower()] = set(symbols)
    check(seen == expected, "import_roster")


def invoke(step, argv, seconds):
    try:
        return subprocess.run(argv, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, timeout=seconds, check=False)
    except (OSError, subprocess.TimeoutExpired):
        raise Blocked(step) from None


def tool(step, argv):
    proc = invoke(step, argv, 15)
    check(not proc.returncode and not proc.stderr, step)
    return proc.stdout


def native():
    check(os.name == "nt" and os.environ.get("GITHUB_ACTIONS") == "true"
          and os.environ.get("GITHUB_EVENT_NAME") == "pull_request"
          and os.environ.get("GITHUB_HEAD_REF") == BRANCH
          and bool(os.environ.get("RUNNER_TEMP")) and bool(os.environ.get("SAKE_LLVM_BIN")),
          "hosted_windows_only")
    golden = Path("guest/frame.golden").read_bytes()
    for name, pin in PINS.items():
        raw = Path(name).read_bytes()
        # Source paths can be CRLF on a Windows checkout. Golden remains raw.
        if not name.endswith(".golden"):
            raw = raw.replace(b"\r\n", b"\n")
        check(git_blob(raw) == pin, "source_pin")
    check(all(Path("target", n).read_bytes() == golden for n in
              ("windows-frame.txt", "sake-frame.txt")), "same_job_frame_baselines")
    llvm = Path(os.environ["SAKE_LLVM_BIN"])
    version = re.search(rb"\bclang version (\d+)\.(\d+)\.(\d+)",
                        tool("clang_version", [llvm / "clang.exe", "--version"]))
    check(version is not None, "clang_version")
    start = time.monotonic()
    with tempfile.TemporaryDirectory(prefix="sake-windowinfo-", dir=os.environ["RUNNER_TEMP"]) as tmp:
        dest = Path(tmp)
        libs = []
        for name in ("kernel32", "user32"):
            library = dest / (name + ".lib")
            tool("import_build", [llvm / "llvm-dlltool.exe", "-m", "i386", "-k", "-d",
                                 Path("guest") / (name + ".def"), "-l", library])
            libs.append(library)
        obj, exe = dest / "probe.obj", dest / "probe.exe"
        tool("compile", [llvm / "clang.exe", "--target=i686-pc-windows-msvc", "-Os",
                         "-ffreestanding", "-fno-builtin", "-fno-stack-protector", "-mno-stack-arg-probe",
                         "-Wall", "-Wextra", "-Werror", "-I", "guest", "-c",
                         "scripts/ci/windowinfo_observe.c", "-o", obj])
        tool("link", [llvm / "lld-link.exe", "/nologo", "/machine:x86", "/subsystem:console",
                      "/entry:entry", "/nodefaultlib", "/fixed:no", "/dynamicbase", "/Brepro",
                      "/out:" + str(exe), obj, *libs])
        validate_pe(exe.read_bytes(), tool("inspect", [llvm / "llvm-readobj.exe", "--coff-imports", exe]))
        before = time.monotonic()
        p = invoke("native_timeout_or_spawn", [exe], 12)
        after = time.monotonic()
        record = observe(golden, p.stdout, p.stderr, p.returncode)
        record["format"] = 1
        record["baseline_controls"] = 2
        record["prep_ms"] = round(1000 * (before - start))
        record["native_ms"] = round(1000 * (after - before))
        record["compiler"] = [int(n) for n in version.groups()]
        print("sake_windowinfo=" + json.dumps(record, sort_keys=True, separators=(",", ":")))


def self_test(golden):
    pre, tail = split_frame(golden)
    head = [("ready", 1), ("module", 1), ("resolved", 1), ("resolve.error", 1234)]
    live = list(zip(FIXED, (1, 1, 1234, 60, 56, 1))) + list(zip(DETAILS, (
        100, 50, 740, 530, 108, 81, 732, 522, 0x04CA0000, 0x100, 0, 8, 9, 1, 0x500,
    )))
    null = list(zip(FIXED, (2, 0, 1400, 60, 0, 1)))

    def out(rows):
        return pre + b"".join(f"winfo.{k}=0x{v:08x}\r\n".encode() for k, v in rows) + tail

    case = head + live + null + [("complete", 2)]
    good = out(case)
    check(observe(golden, good, b"", 42)["border_y"] == 9, "self_positive")
    check(observe(golden, good.replace(b"winfo.error=0x00000578", b"winfo.error=0x00000006"),
                  b"", 42)["null_error"] == 6, "self_does_not_assume_error")

    def reject(stdout, expected, stderr=b"", code=42):
        try:
            observe(golden, stdout, stderr, code)
        except Blocked as error:
            check(str(error) == expected, "self_wrong_rejection")
        else:
            raise Blocked("self_accepts_bad_output")

    reject(b"#" + good, "frame_baseline")
    reject(good[:-1], "frame_baseline")
    reject(out(case[:-1]), "row_order")
    reject(out(case + [("complete", 2)]), "completion")
    reject(out(head + null + live + [("complete", 2)]), "scope_bounds")
    reject(good.replace(b"winfo.guard.ok=0x00000001", b"winfo.guard.ok=0x00000000", 1), "scope_bounds")
    reject(good.replace(b"winfo.client.left=0x0000006c", b"winfo.client.left=0x0000006d"), "frame_relative_contract")
    reject(good.replace(b"winfo.cb=", b"winfo.unexpected9=", 1), "row_format")
    reject(good, "native_exit_or_output", stderr=b"not-expected")
    reject(good, "native_exit_or_output", code=125)
    print("windowinfo recorder self-test: 2 accepts, 10 rejects")


if __name__ == "__main__":
    try:
        if sys.argv[1:] == ["--self-test"]:
            self_test(Path("guest/frame.golden").read_bytes())
        else:
            check(not sys.argv[1:], "invalid_arguments")
            native()
    except Blocked as error:
        print("windowinfo observation blocked: " + str(error), file=sys.stderr)
        raise SystemExit(1) from None
    except (OSError, ValueError, struct.error):
        print("windowinfo observation blocked: unreadable_or_invalid_input", file=sys.stderr)
        raise SystemExit(1) from None
