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
base = None
for v in ("3.10", "4.0", "4.10", "5.0", "5.01", "5.02", "5.10", "6.0", "6.1", "6.2", "10.0"):
    for s in ("console", "windows"):
        e = build("framever400", v, s); t = out(e) if e else b"nobuild"
        if v == "4.0" and s == "console": emit("v400", t)
        if v == "6.0" and s == "console": emit("v600", t)
        print("HASH", v, s, len(t), zlib.crc32(t))
report = []; same = 0
for g in tomllib.loads((G / "guests.toml").read_text("utf8"))["guest"]:
    n = g["name"]
    if not g.get("golden") or not (G / f"{n}.c").exists() or n.startswith("framever"): continue
    if "user" not in (G / f"{n}.c").read_text("utf8") : continue
    a, b = build(n, "6.0"), build(n, "4.0")
    if not a or not b: report.append(f"## {n}: nobuild\n"); continue
    x, y = out(a), out(b)
    if x == y: same += 1; continue
    if out(a) != x: report.append(f"## {n}: unstable\n"); continue
    report.append(f"## {n}\n" + "".join(difflib.unified_diff(x.decode("latin1").splitlines(True), y.decode("latin1").splitlines(True), n=0)))
report.append(f"same={same}\n")
emit("report", "".join(report).encode("latin1", "replace"))
