#!/usr/bin/env python3
"""型情報から計算した構造体の並び (build.sh の作る layouts.h) を、mingw-w64 のヘッダを clang に翻訳させた並びと照らす。

mingw-w64 のヘッダは win32metadata と別に書かれたものなので、同じ誤りを共に持たない。ヘッダに無い名前と、理由の分かっている
違いは headers-known.txt に並べる。そこに無い違いがあるか、並べたものが合うようになれば失敗する。
"""

import pathlib
import re
import subprocess
import sys

TARGETS = ("i686-w64-mingw32", "x86_64-w64-mingw32")
HEADERS = """winsock2 ws2tcpip mswsock windows windowsx commctrl commdlg shellapi shlobj shlwapi mmsystem mmreg msacm vfw
objbase oleauto imm usp10 psapi winhttp hidsdi xinput d3d9 ddraw dinput dsound wtsapi32 uxtheme winnetwk tlhelp32
wincrypt aclapi sddl olectl wbemcli evntrace evntcons wincred ntsecapi""".split()
# 照らし方が誤りを見つけることを、毎回この誤った行で確かめる。
WRONG = ["SIZE(POINT, 9, 9)", "AT(POINT, y, 5, 5)"]
KNOWN = pathlib.Path(__file__).with_name("headers-known.txt")


def differing(checks: list[str], target: str, work: pathlib.Path) -> dict[str, str]:
    """`target` のヘッダと合わない行と、その種類 (absent か differs)。"""
    head = ["#define WIN32_LEAN_AND_MEAN", "#define _WIN32_WINNT 0x0A00", "#define DIRECTINPUT_VERSION 0x800", "#include <stddef.h>"]
    head += [f"#include <{name}.h>" for name in HEADERS]
    head += [
        "#define BY(narrow, wide) (sizeof(void *) == 8 ? (wide) : (narrow))",
        "#define SIZE(type, narrow, wide) _Static_assert(sizeof(type) == BY(narrow, wide), \"layout\");",
        "#define AT(type, member, narrow, wide) _Static_assert(offsetof(type, member) == BY(narrow, wide), \"layout\");",
    ]
    source = work / f"{target}.c"
    source.write_text("\n".join(head + checks) + "\n", encoding="utf-8")
    command = ["clang", f"--target={target}", "-fsyntax-only", "-ferror-limit=0", "-w", f"-I/usr/{target}/include", str(source)]
    output = subprocess.run(command, capture_output=True, text=True, check=False).stderr
    found = {}
    for line in output.splitlines():
        match = re.match(rf"{re.escape(str(source))}:(\d+):\d+: error: (.*)", line)
        if match is None:
            if " error: " in line:
                raise SystemExit(f"ヘッダを翻訳できない: {line}")
            continue
        at = int(match[1]) - len(head) - 1
        if at < 0:
            raise SystemExit(f"ヘッダを翻訳できない: {line}")
        kind = "differs" if "static assertion failed" in match[2] else "absent"
        found[checks[at]] = "differs" if "differs" in (kind, found.get(checks[at])) else "absent"
    return found


def main() -> None:
    path = pathlib.Path(sys.argv[1])
    checks = path.read_text(encoding="utf-8").splitlines()
    missing = [target for target in TARGETS if not pathlib.Path(f"/usr/{target}/include/windows.h").is_file()]
    if missing:
        raise SystemExit(f"mingw-w64 のヘッダが無い ({', '.join(missing)}): apt-get install mingw-w64-i686-dev mingw-w64-x86-64-dev")
    lines = set()
    for target in TARGETS:
        found = differing(checks + WRONG, target, path.parent)
        if [found.pop(wrong, None) for wrong in WRONG] != ["differs"] * len(WRONG):
            raise SystemExit("誤った並びを見つけられない")
        for check, kind in found.items():
            name = re.match(r"\w+\((\w+)(?:, ([A-Za-z_]\w*))?", check)
            assert name is not None, check
            lines.add(f"{kind} {name[1]}" + (f".{name[2]}" if name[2] else ""))
    # 型ごと無ければ、欄の行は要らない。
    absent = {line for line in lines if "." not in line and line.startswith("absent ")}
    lines = {line for line in lines if "." not in line or f"absent {line.split()[1].split('.')[0]}" not in absent}
    known = {line for line in KNOWN.read_text(encoding="utf-8").splitlines() if line and not line.startswith("#")}
    known = {" ".join(line.split()[:2]) for line in known}
    for line in sorted(lines - known):
        print(f"新しい違い: {line}")
    for line in sorted(known - lines):
        print(f"もう違わない (headers-known.txt から消す): {line}")
    if lines != known:
        raise SystemExit(1)
    print(f"{len(checks)} 行のうち、違いと無い名前は {len(known)} 件 (全て headers-known.txt にある)")


main()
