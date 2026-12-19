#!/usr/bin/env python3
"""audit/probes/*.c を sake のゲストと同じ道具と設定で <dir> へビルドする (棚卸しの一度きりの道具)。
使い方: python audit/build_probes.py <ゲストを作ったディレクトリ> """
import pathlib, subprocess, sys
out = pathlib.Path(sys.argv[1]); libs = out
# 検査ゲストは sake に無い関数 (FindFirstFileW など) も呼ぶので、import ライブラリは audit/probes の .def から作る。
for dll in ("kernel32", "user32"):
    subprocess.run(["llvm-dlltool", "-m", "i386", "-k", "-d", f"audit/probes/{dll}.def", "-l", str(out / f"probe-{dll}.lib")], check=True)
for c in sorted(pathlib.Path("audit/probes").glob("*.c")):
    obj = out / f"{c.stem}.obj"
    subprocess.run(["clang", "--target=i686-pc-windows-msvc", "-march=i686", "-mno-sse", "-Os", "-ffreestanding", "-fno-builtin",
                    "-fno-stack-protector", "-mno-stack-arg-probe", "-Iguest", "-c", str(c), "-o", str(obj)], check=True)
    subprocess.run(["lld-link", "/nologo", "/machine:x86", "/subsystem:console", "/entry:entry", "/nodefaultlib", "/fixed:no",
                    "/dynamicbase", "/Brepro", f"/out:{out / (c.stem + '.exe')}", str(obj), str(out / "probe-kernel32.lib"), str(out / "probe-user32.lib")], check=True)
    print("built", c.stem)
