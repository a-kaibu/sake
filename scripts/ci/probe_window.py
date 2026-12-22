"""測るゲストを clang で作って Windows で動かし、出力を圧縮して書く。"""
import base64, os, pathlib, subprocess, zlib
B = pathlib.Path(r"C:\Program Files\LLVM\bin")
O = pathlib.Path("target/probe"); O.mkdir(parents=True, exist_ok=True)
run = lambda *a: subprocess.run([str(x) for x in a], check=True)
libs = []
for d in ("kernel32", "user32"):
    run(B / "llvm-dlltool", "-m", "i386", "-k", "-d", f"guest/{d}.def", "-l", O / f"{d}.lib"); libs.append(O / f"{d}.lib")
for name in pathlib.Path("scripts/ci/probe_window.txt").read_text().split():
    run(B / "clang", "--target=i686-pc-windows-msvc", "-march=i686", "-mno-sse", "-Os", "-ffreestanding", "-fno-builtin", "-fno-stack-protector", "-mno-stack-arg-probe", "-c", f"guest/{name}.c", "-o", O / f"{name}.obj")
    res = []
    if pathlib.Path(f"guest/{name}.rc").exists():
        run(B / "llvm-rc", "/fo", O / f"{name}.res", f"guest/{name}.rc"); res = [O / f"{name}.res"]
    run(B / "lld-link", "/nologo", "/machine:x86", "/subsystem:console", "/entry:entry", "/nodefaultlib", "/fixed:no", "/dynamicbase", "/Brepro", "/SAFESEH:NO", f"/out:{O / name}.exe", O / f"{name}.obj", *res, *libs)
    p = subprocess.run([str(O / f"{name}.exe")], capture_output=True, timeout=120)
    print(f"PROBE {name} exit={p.returncode} bytes={len(p.stdout)}")
    text = base64.b64encode(zlib.compress(p.stdout, 9)).decode()
    for i in range(0, len(text), 4000):
        print(f"DATA {name} {text[i:i + 4000]}")
for c in "abcdefghijklmnopqr":
    p = subprocess.run([str(O / "accelrisk.exe"), c], capture_output=True, timeout=120)
    print("PROBE risk", c, hex(p.returncode & 0xffffffff), p.stdout.decode().split())
