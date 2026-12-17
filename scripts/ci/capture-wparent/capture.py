"""Run the two approved ordinary USER32 scopes once on a genuine Windows host."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import platform
import struct
import subprocess
import sys
import tempfile
from threading import Thread
from time import monotonic

ROOT = Path(__file__).resolve().parent
SOURCE = "776e3d34ba7f8bde5ce9acfe6b89c0be372e1638c22500e84cc8c09420eb3b7b"
CHECKER = "0182b2d879ce85fe3163e0347f786413051487390a4e0a375a1a61db490fd7dc"
PE = "c889e6b6efc720c9c96ba38af145795f1ae06358319d620f88c4e98c74999fc8"
PE_SIZE = 4608
MAX_STDOUT = 65536
WINDOW_SECONDS = 5
DEF = {
    "kernel32": "GetCommandLineA@0 GetModuleHandleW@4 GetStdHandle@4 WriteFile@20 "
                "SetLastError@4 GetLastError@0 ExitProcess@4",
    "user32": "RegisterClassExW@4 CreateWindowExW@48 DefWindowProcW@16 DestroyWindow@4",
}


class Blocked(Exception):
    """Only fixed reason labels are logged, never tool/guest output."""


def expect(ok, label):
    if not ok:
        raise Blocked(label)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def load_checker():
    path = ROOT / "check.py"
    expect(sha(path.read_bytes()) == CHECKER, "checker-digest")
    spec = importlib.util.spec_from_file_location("wparent_checker", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    expect(module.MAX_BYTES == MAX_STDOUT, "checker-limit")
    return module


def build(directory, llvm):
    source = ROOT / "wparent.c"
    expect(sha(source.read_bytes()) == SOURCE, "source-digest")
    suffix = ".exe" if os.name == "nt" else ""

    def cmd(tool, arguments, label):
        program = llvm / f"{tool}{suffix}"
        expect(program.is_file(), f"missing-{tool}")
        done = subprocess.run(
            [str(program), *map(str, arguments)], cwd=directory,
            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            timeout=45, check=False,
        )
        expect(done.returncode == 0, label)
        return done.stdout

    version = cmd("clang", ["--version"], "clang-version")
    expect(b"clang version 19.1.7 " in version or b"clang version 19.1.7\r" in version
           or b"clang version 19.1.7\n" in version, "wrong-clang-version")
    linker = cmd("lld-link", ["--version"], "linker-version")
    expect(b"LLD 19.1.7" in linker, "wrong-linker-version")
    for dll, exports in DEF.items():
        # Exact LF .def bytes and options of the sealed Linux build.
        path = directory / f"{dll}.def"
        path.write_bytes(f"LIBRARY {dll}.dll\nEXPORTS\n".encode() + b"\n".join(
            symbol.encode() for symbol in exports.split()) + b"\n")
        cmd("llvm-dlltool", ["-m", "i386", "-k", "-d", path, "-l", directory / f"{dll}.lib"], "make-import-lib")
    obj = directory / "wparent.obj"
    cmd("clang", [
        "--target=i686-pc-windows-msvc", "-std=c11", "-Oz", "-ffreestanding",
        "-fno-builtin", "-fno-stack-protector", "-Wall", "-Wextra", "-Werror",
        "-c", source, "-o", obj,
    ], "compile-fixture")
    exe = directory / "wparent.exe"
    cmd("lld-link", [
        "/machine:x86", "/nodefaultlib", "/subsystem:console", "/entry:entry",
        "/manifest:no", "/timestamp:0", f"/out:{exe}", obj,
        directory / "kernel32.lib", directory / "user32.lib",
    ], "link-fixture")
    data = exe.read_bytes()
    expect(len(data) == PE_SIZE and sha(data) == PE, "pe-digest")
    off = struct.unpack_from("<I", data, 0x3C)[0]
    expect(data[off:off + 6] == b"PE\0\0\x4c\x01", "not-i386-pe")
    return exe


def bounded_capture(exe, mode, checker):
    folder = exe.parent
    # No inherited runner tokens, no terminal, no read/write capture files.
    env = {key: os.environ[key] for key in ("SYSTEMROOT", "SYSTEMDRIVE", "WINDIR") if key in os.environ}
    env.update(TMP=str(folder), TEMP=str(folder))
    deadline = monotonic() + WINDOW_SECONDS
    with subprocess.Popen(
        [str(exe), mode], cwd=folder, env=env, creationflags=subprocess.CREATE_NO_WINDOW,
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, bufsize=0,
    ) as process:
        stdout = bytearray()
        flags = []

        def drain(pipe, cap):
            try:
                while chunk := pipe.read(2048):
                    if cap == 0 or len(stdout) + len(chunk) > cap:
                        flags.append("stderr" if cap == 0 else "stdout-cap")
                        process.kill()
                        return
                    stdout.extend(chunk)
            except (OSError, ValueError):
                flags.append("pipe")

        readers = (
            Thread(target=drain, args=(process.stdout, MAX_STDOUT), daemon=True),
            Thread(target=drain, args=(process.stderr, 0), daemon=True),
        )
        for reader in readers:
            reader.start()
        try:
            code = process.wait(timeout=max(0, deadline - monotonic()))
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=2)
            raise Blocked("time-limit") from None
        for reader in readers:
            reader.join(timeout=max(0, deadline - monotonic()))
        expect(not any(reader.is_alive() for reader in readers), "pipe-time-limit")
        expect(not flags, flags[0] if flags else "pipe")
        expect(code == 42, "fixture-exit")
        try:
            return checker.capture(stdout, mode, readout=True)
        except (ValueError, TypeError):
            raise Blocked("capture-framing") from None


def main():
    expect(os.name == "nt" and platform.machine().upper() == "AMD64"
           and os.environ.get("RUNNER_OS") == "Windows" and os.environ.get("RUNNER_ARCH") == "X64",
           "not-native-windows-x64")
    windows = sys.getwindowsversion()
    expect((windows.major, windows.minor, windows.build) >= (10, 0, 26100), "not-server-2025-image")
    checker = load_checker()
    llvm = Path(os.environ["SAKE_CAPTURE_LLVM"]).resolve()
    observations = []
    with tempfile.TemporaryDirectory(prefix="sake-c889e6b6-", dir=os.environ["RUNNER_TEMP"]) as temp:
        exe = build(Path(temp), llvm)
        for mode in ("a", "d"):
            try:
                observations.append(bounded_capture(exe, mode, checker))
            except Blocked as failure:
                observations.append({"mode": mode, "inconclusive": str(failure)})
            except (OSError, subprocess.SubprocessError):
                observations.append({"mode": mode, "inconclusive": "guest-launch-or-pipe"})
    print("W_PARENT_OBSERVATION=" + json.dumps({
        "windows_build": f"{windows.major}.{windows.minor}.{windows.build}",
        "host": "windows-x64", "fixture": "i386", "pe_sha256": PE,
        "observations": observations,
    }, separators=(",", ":")), flush=True)
    return 0 if all("scope" in row for row in observations) else 3


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Blocked as failure:
        print("W_PARENT_BLOCKED=" + str(failure), flush=True)
        raise SystemExit(2) from None
    except (OSError, subprocess.SubprocessError, KeyError, ValueError, ImportError):
        print("W_PARENT_BLOCKED=preflight", flush=True)
        raise SystemExit(2) from None
