#!/usr/bin/env python3
"""Observe the four owned TextOutA cases on the existing Windows runner."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time


KERNEL = {"ExitProcess", "GetLastError", "GetStdHandle", "SetLastError", "WriteFile"}
GDI = {
    "CreateCompatibleDC", "CreateDIBSection", "DeleteDC", "DeleteObject", "GdiFlush",
    "GetCurrentObject", "GetCurrentPositionEx", "GetStockObject", "MoveToEx",
    "PatBlt", "SelectObject", "SetBkMode", "SetTextAlign", "TextOutA",
}
# These three normal exports are not in the repository's fixture import library.
# Append only to this probe's temporary .def, not the shared GDI fixture build.
EXTRA_GDI = b"GetCurrentObject@8\nSetTextAlign@8\nTextOutA@20\n"
SCOPES = (1, 2, 3, 4)


class Invalid(ValueError):
    pass


def imports(raw, scope):
    expected = {
        b"kernel32.dll": [n.encode("ascii") for n in KERNEL],
        b"gdi32.dll": [n.encode("ascii") for n in GDI],
    }
    if scope == 3:
        expected[b"gdi32.dll"].append(b"CreateFontA")
    if scope == 4:
        expected[b"gdi32.dll"].append(b"IntersectClipRect")
    blocks = re.findall(rb"(?m)^Import \{\r?\n([^{}]*)^\}\r?$", raw)
    if raw.count(b"Import {") != 2 or len(blocks) != 2 or not re.search(rb"(?m)^Format: COFF-i386\r?$", raw):
        raise Invalid("pe")
    for block in blocks:
        names = re.findall(rb"(?m)^  Name: ([A-Za-z0-9.]+)\r?$", block)
        seen = re.findall(rb"(?m)^  Symbol: ([A-Za-z0-9_]+) \([0-9]+\)\r?$", block)
        wanted = expected.pop(names[0].lower(), None) if len(names) == 1 else None
        if wanted is None or sorted(seen) != sorted(wanted) or block.count(b"Symbol:") != len(seen):
            raise Invalid("imports")


def receipt(result, scope):
    raw = result.stdout
    if result.stderr or not 0 < len(raw) < 4096 or not raw.endswith(b"\r\n"):
        raise Invalid("extent")
    if result.returncode == 70:
        failure = re.fullmatch(rb"fixture\.error=0x([0-9a-f]{8})", raw[:-2].rsplit(b"\r\n", 1)[-1])
        if failure and 1 <= int(failure[1], 16) <= 16:
            raise Invalid(f"fixture_{int(failure[1], 16)}")
    if result.returncode != 42:
        raise Invalid("exit")
    keys = ["probe", "scope", "control.pixels", "font.stock"]
    if scope == 3:
        keys += ["delete.ret", "delete.error", "deleted.select_null", "deleted.select_error"]
    if scope == 4:
        keys += ["clip.seed", "clip.ret"]
    keys += ["null.ret", "null.error", "ready", "text.ret", "text.error",
             "text.changed_pixels", "text.same_position", "text.same_font", "done"]
    lines = raw[:-2].split(b"\r\n")
    if len(lines) != len(keys):
        raise Invalid("rows")
    value = {}
    for key, line in zip(keys, lines):
        match = re.fullmatch(re.escape(key.encode("ascii")) + rb"=0x([0-9a-f]{8})", line)
        if not match:
            raise Invalid("field")
        value[key] = int(match[1], 16)
    setup = {"probe": 1, "scope": scope, "control.pixels": 2,
             "font.stock": 17 if scope == 2 else 13, "null.ret": 0, "ready": 1, "done": 1}
    if any(value[key] != number for key, number in setup.items()):
        raise Invalid("setup")
    if scope == 3 and (value["delete.ret"] == 0 or value["deleted.select_null"] != 1):
        raise Invalid("deleted_setup")
    if scope == 4 and (value["clip.seed"] not in (2, 3) or value["clip.ret"] != 1):
        raise Invalid("clip_setup")
    if (value["text.changed_pixels"] > 48 or value["text.same_position"] not in (0, 1)
            or value["text.same_font"] not in (0, 1)):
        raise Invalid("result")
    return value


def main():
    stage, scope = "setup", 0
    if sys.platform != "win32":
        print("SAKE_TEXTOUT_STOCK_ERROR stage=setup scope=0 reason=windows_required", file=sys.stderr)
        return 1
    start = time.monotonic()
    deadline = start + 48
    flags = subprocess.CREATE_NO_WINDOW

    def run(command, cwd, limit):
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise Invalid("budget")
        return subprocess.run(command, cwd=cwd, shell=False, stdin=subprocess.DEVNULL,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, creationflags=flags,
                              timeout=min(remaining, limit), check=False)

    def tool(name, args, cwd):
        result = run([llvm / (name + ".exe"), *args], cwd, 8)
        if result.returncode:
            raise Invalid("tool_exit")
        return result.stdout

    try:
        here = Path(__file__).resolve().parent
        guest = here.parents[1] / "guest"
        llvm = Path(os.environ["SAKE_LLVM_BIN"])
        if not llvm.is_absolute() or not all(
            (llvm / (name + ".exe")).is_file()
            for name in ("clang", "lld-link", "llvm-dlltool", "llvm-readobj")
        ):
            raise Invalid("llvm")
        outputs = []
        with tempfile.TemporaryDirectory(prefix="sake-textout-") as directory:
            temp = Path(directory)
            stage = "import_libraries"
            libs = []
            for dll in ("kernel32", "gdi32"):
                lib = temp / (dll + ".lib")
                definition = guest / (dll + ".def")
                if dll == "gdi32":
                    original = definition.read_bytes()
                    definition = temp / definition.name
                    definition.write_bytes(original.rstrip() + b"\n" + EXTRA_GDI)
                tool("llvm-dlltool", ["-m", "i386", "-k", "-d", definition, "-l", lib], temp)
                libs.append(lib)
            cases = []
            for scope in SCOPES:
                case = temp / str(scope)
                case.mkdir()
                obj, exe = case / "stock.obj", case / "stock.exe"
                stage = "compile"
                tool("clang", ["--target=i686-pc-windows-msvc", "-march=i686", "-mno-sse", "-Os",
                               "-ffreestanding", "-fno-builtin", "-fno-stack-protector",
                               "-mno-stack-arg-probe", "-Wall", "-Wextra", "-Werror",
                               f"-DSCOPE={scope}", "-I", guest, "-c", here / "textout_stock.c", "-o", obj], case)
                stage = "link"
                tool("lld-link", ["/nologo", "/machine:x86", "/subsystem:console", "/entry:entry",
                                  "/nodefaultlib", "/fixed:no", "/dynamicbase", "/Brepro",
                                  f"/out:{exe}", obj, *libs], case)
                stage = "verify_pe"
                imports(tool("llvm-readobj", ["--coff-imports", exe], case), scope)
                cases.append((scope, exe, hashlib.sha256(exe.read_bytes()).hexdigest()))
            built = time.monotonic()
            stage = "observe"
            for scope, exe, digest in cases:
                result = run([exe], exe.parent, 4)
                outputs.append({"pe_sha256": digest, **receipt(result, scope)})
            observed = time.monotonic()
            stage, scope = "cleanup", 0
    except (Invalid, OSError, KeyError, subprocess.TimeoutExpired) as error:
        reason = str(error) if isinstance(error, Invalid) else "timeout" if isinstance(error, subprocess.TimeoutExpired) else "environment"
        print(f"SAKE_TEXTOUT_STOCK_ERROR stage={stage} scope={scope} reason={reason}", file=sys.stderr)
        return 1
    for value in outputs:
        print("SAKE_TEXTOUT_STOCK " + json.dumps(value, separators=(",", ":")))
    print(f"SAKE_TEXTOUT_STOCK_COMPLETE cases=4 prep_ms={round(1000 * (built - start))} "
          f"observe_ms={round(1000 * (observed - built))}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
