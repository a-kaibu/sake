"""サブシステムの版だけを替えたゲストを Windows で動かし、違いを書く。"""
import base64, difflib, os, pathlib, subprocess, sys, tomllib, zlib
B = pathlib.Path(r"C:\Program Files\LLVM\bin"); G = pathlib.Path("guest").resolve()
O = pathlib.Path("target/probe").resolve(); O.mkdir(parents=True, exist_ok=True)
def run(*a): return subprocess.run([str(x) for x in a], capture_output=True, text=True, errors="replace")
libs = []
for d in sorted(G.glob("*.def")) + sorted((G / "crt").glob("msvcrt.def")):
    r = run(B / "llvm-dlltool", "-m", "i386", "-k", "-d", d, "-l", O / f"{d.stem}.lib")
    if r.returncode == 0: libs.append(O / f"{d.stem}.lib")
def build(name, version, sub="console"):
    obj = O / f"{name}.obj"
    if not obj.exists():
        r = run(B / "clang", "--target=i686-pc-windows-msvc", "-march=i686", "-mno-sse", "-Os", "-ffreestanding", "-fno-builtin", "-fno-stack-protector", "-mno-stack-arg-probe", "-c", G / f"{name}.c", "-o", obj)
        if r.returncode: return None
    res = []
    if (G / f"{name}.rc").exists():
        run(B / "llvm-rc", "/fo", O / f"{name}.res", G / f"{name}.rc"); res = [O / f"{name}.res"]
    d = O / f"v{version}{sub}"; d.mkdir(exist_ok=True); exe = d / f"{name}.exe"
    r = run(B / "lld-link", "/nologo", "/machine:x86", f"/subsystem:{sub},{version}", "/entry:entry", "/nodefaultlib", "/fixed:no", "/dynamicbase", "/Brepro", "/SAFESEH:NO", f"/out:{exe}", obj, *res, *libs)
    if r.returncode: print("LINK", name, r.stderr[:200].replace("\n", " ")); return None
    return exe
def out(exe):
    w = O / "work"; w.mkdir(exist_ok=True)
    try: p = subprocess.run([str(exe)], capture_output=True, timeout=20, cwd=w, stdin=subprocess.DEVNULL)
    except (subprocess.TimeoutExpired, OSError) as e: return f"{type(e).__name__}".encode()
    return p.stdout + f"exit={p.returncode}\n".encode()
def emit(tag, text):
    t = base64.b64encode(zlib.compress(text, 9)).decode(); print(f"PROBE {tag} exit=0 bytes={len(text)}")
    for i in range(0, len(t), 4000): print(f"DATA {tag} {t[i:i+4000]}")

H = pathlib.Path(__file__).resolve().parent
for n in ("frameinst.h", "frameinst.c"): (G / n).write_bytes((H / n).read_bytes())
for v in ("3.10", "4.0", "5.10", "6.0"):
    for n in ("framever400", "frameinst"):
        e = build(n, v); emit(f"{n}-{v}", out(e) if e else b"nobuild")
for v in ("3.10", "4.0"):
    for n in ("frame", "metrics", "spi", "menu", "dialog", "delphiapp", "fullwin", "movewin", "flatsb", "infoold"):
        if not (G / f"{n}.c").exists(): continue
        e = build(n, v); emit(f"{n}-{v}", out(e) if e else b"nobuild")
