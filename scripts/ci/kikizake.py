"""固定した kikizake の x86 ゲストを sake で実行し、Windows の出力と照合する。"""

import difflib
from itertools import islice
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "target/kikizake"
REV = (ROOT / "docs/kikizake.rev").read_text().strip()
# スイート、gdi.c 以外のモジュール (空白で区切る)、採用するケース名の正規表現、固定件数
SUITES = {
    # 16/24/32 ビットと 8 ビットの間の変換は色表の環境差があり、別途照合する。
    "pixel": ("", r"pixel-\d+|dibits-(?!(?:8-(?:16|16565|24|32)|(?:16|16565|24|32)-8)$)\d+-\d+", 48),
    "lines": ("gdiline", r".+", 673),
    "region": ("gdirgn", r"(?:combine|draw|query|clip|selclip)-.+", 421),
    "stretch": ("", r"scale-[xy]", 2),
    "d3d8draw": ("d3d9 d3d9draw d3d8draw", r".+", 2108),
    # accum-undefined-* は、書いていない蓄積の面の値 (記録の中でも一つの面ごとに違う) を読む。
    "opengl": ("opengl", r"(?:pf|choose|ctx|defaults|set|matrix|clear|read|transfer|pixel|bitmap|ci-types)-.+|errors(?:-queue)?|begin-string"
               r"|draw-(?!index).+|accum-(?!undefined).+|line-stipple-0|wgl-main-plane-palette|scissor-mask-3"
               r"|attrib-(?:\d+|more-(?:line-pushed-li|color|pixel).+)"
               r"|edge-(?:attrib(?:-overflow)?|begin-query|transfer-map|other-call|pf-range|accum|buffer|flush|pixels-errors|draw-.+|read-outside|dib-8|bitmap-.+)", 300),
}


def source(repo, path):
    # 作業ツリーの編集や改行設定を混ぜない。
    return subprocess.check_output(["git", "-C", repo, "show", f"{REV}:{path}"])


def select(data, pattern, count):
    blocks = re.split(rb"(?m)(?=^case )", data.replace(b"\r\n", b"\n"))[1:]
    selected = []
    for block in blocks:
        name = block.split(b"\n", 1)[0][5:].decode("ascii")
        if re.fullmatch(pattern, name):
            selected.append((name, block))
    names = [name for name, _ in selected]
    if len(names) != count or len(set(names)) != count:
        raise ValueError(f"ケースの欠落または重複 ({len(names)} / {count})")
    return names, b"".join(block for _, block in selected)


def compare(repo, suite, module, pattern, count):
    work = OUT / suite
    work.mkdir(parents=True, exist_ok=True)
    cases = source(repo, f"cases/{suite}.txt")
    golden = f"golden/{suite}-32"
    answer = source(repo, f"{golden}/stdout.txt").replace(b"\r\n", b"\n")
    header = f"kikizake {suite}\n".encode()
    if not answer.startswith(header) or not answer.endswith(b"done\n"):
        raise ValueError(f"{suite}: 不完全な実機の記録")
    names, body = select(cases, pattern, count)
    recorded, expected = select(answer.removesuffix(b"done\n"), pattern, count)
    if names != recorded:
        raise ValueError(f"{suite}: 入力と記録のケースが異なる")
    expected = header + expected + b"done\n"
    exit_code = int(source(repo, f"{golden}/exit"))
    modules = ["gdi", *module.split()]
    sources = [m + ".c" for m in modules]
    for name in ("main.c", "core.h", "gdi.h", *sources):
        (work / name).write_bytes(source(repo, "runner/" + name))
    (work / "apis.h").write_text("".join(f"API({m})\n" for m in modules))
    (work / "cases.h").write_text(
        "static const char kikizake_cases[] = {" + ",".join(map(str, body)) + ",0};"
    )
    # CRT の初期化を経由せず、引数なしで本物の runner の main に入る。
    (work / "start.c").write_text(
        # Ubuntu の MinGW は stdlib.h で strtod を __strtod へ振り替える。
        # CRT 起動をリンクしないので、Windows の strtod を明示的に呼ぶ。
        "__declspec(dllimport) double strtod(const char *, char **);\n"
        "double __strtod(const char *s, char **end) { return strtod(s, end); }\n"
        # snprintf (glTexParameteriv などの名前を作る) も __ms_vsnprintf へ振り替わる。CRT の
        # _vsnprintf と同じく、収まらないときは入るだけ書いて -1 を返す。
        "typedef __builtin_va_list args;\n"
        "__declspec(dllimport) int vsprintf(char *, const char *, args);\n"
        "int __ms_vsnprintf(char *to, unsigned size, const char *format, args a) {\n"
        "    static char whole[4096];\n"
        "    int n = vsprintf(whole, format, a);\n"
        "    for (int i = 0; i <= n && i < (int)size; i++) to[i] = whole[i];\n"
        "    return n <= (int)size ? n : -1;\n"
        "}\n"
        "extern int kz_main(int, char **);\n"
        "__declspec(dllimport) void __stdcall ExitProcess(unsigned);\n"
        "void start(void) { ExitProcess(kz_main(0, 0)); }\n"
    )
    compiler = ["i686-w64-mingw32-clang"]
    crt = "-lmsvcrt-os"
    if not shutil.which(compiler[0]):
        compiler = ["clang", "--target=i686-w64-windows-gnu",
                    "--sysroot=/usr/i686-w64-mingw32", "-fuse-ld=lld"]
        crt = "-lmsvcrt"
    subprocess.run([
        *compiler, "-O2", "-mno-sse", "-Dmain=kz_main", '-DKIKIZAKE_CASES="cases.h"',
        f'-DKIKIZAKE_SUITE="{suite}"', "main.c", *sources, "start.c",
        "-nostdlib", "-Wl,--entry,_start", crt, "-lgdi32", "-luser32", "-lkernel32",
        "-o", "runner.exe",
    ], cwd=work, check=True)
    sake = ROOT / "target/release" / ("sake.exe" if os.name == "nt" else "sake")
    # 翻訳した実行 (参照実行器より数倍速く、同じ出力になることは trials.sh が確かめる)。
    run = subprocess.run([sake, "prof", "run", "runner.exe", "-o", "run.sakeprof", "--engine", "optimizing", "--no-guest", "--steps", "20000000000"],
                         cwd=work, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=600)
    actual = run.stdout.replace(b"\r\n", b"\n")
    (work / "actual.txt").write_bytes(actual)
    (work / "expected.txt").write_bytes(expected)
    if actual != expected or run.returncode != exit_code:
        sys.stderr.write(run.stderr.decode(errors="replace")[-4000:])
        for line in islice(difflib.unified_diff(expected.decode().splitlines(), actual.decode().splitlines(), lineterm=""), 36):
            print(line)
        raise SystemExit(f"{suite}: 出力または終了コードが不一致 ({run.returncode} / {exit_code})")
    print(f"{suite}-32: {count} 件一致", flush=True)


if __name__ == "__main__":
    repo = Path(sys.argv[1]).resolve()
    for suite, config in SUITES.items():
        compare(repo, suite, *config)
