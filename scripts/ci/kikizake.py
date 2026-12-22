"""固定した kikizake の x86 ゲストを sake で実行し、Windows の出力と照合する。"""

from concurrent.futures import ThreadPoolExecutor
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
# スイート、gdi.c 以外のモジュール (空白で区切る)、採用するケース名の正規表現、除く入力の行の正規表現、固定件数
SUITES = {
    # 16/24/32 ビットと 8 ビットの間の変換は色表の環境差があり、別途照合する。
    "pixel": ("", r"pixel-\d+|dibits-(?!(?:8-(?:16|16565|24|32)|(?:16|16565|24|32)-8)$)\d+-\d+", None, 48),
    "lines": ("gdiline", r".+", None, 673),
    "region": ("gdirgn", r"(?:combine|draw|query|clip|selclip)-.+", None, 421),
    "stretch": ("", r"scale-[xy]", None, 2),
    # CMYK は色のプロファイル (スキャナー・印刷の表) を引く別の規則で、wdecode はファイルを読む物。
    "wic": ("wic", r".+", rb"\bcmyk\b", 798),
    "wictransform": ("wicimage", r".+", rb"\bcmyk\b|\bwdecode\b", 389),
    # 16 ビットの成分の面積の平均だけは、単精度の形式で答える。全ての画素を一度に書く bigread-whole は、書き出しだけで
    # 180 億命令かかるので、crates/sake-image の large_pictures_match_the_records が同じ画素を確かめる。
    "wicscale": ("wicimage", r"(?!bigread-whole-).+", rb"\bcmyk\b|\bwbits (?:gray16|rgba64) [^\n]*\nwscale \d+ \d+ fant\b", 2828),
    "wicpalette": ("wicimage", r".+", rb"\bcmyk\b", 38),
    "d3d8draw": ("d3d9 d3d9draw d3d8draw", r".+", None, 2108),
}


def source(repo, path):
    # 作業ツリーの編集や改行設定を混ぜない。
    return subprocess.check_output(["git", "-C", repo, "show", f"{REV}:{path}"])


def select(data, pattern, count, omitted=frozenset()):
    blocks = re.split(rb"(?m)(?=^case )", data.replace(b"\r\n", b"\n"))[1:]
    selected = []
    for block in blocks:
        name = block.split(b"\n", 1)[0][5:].decode("ascii")
        if name not in omitted and re.fullmatch(pattern, name):
            selected.append((name, block))
    names = [name for name, _ in selected]
    if len(names) != count or len(set(names)) != count:
        raise ValueError(f"ケースの欠落または重複 ({len(names)} / {count})")
    return names, b"".join(block for _, block in selected)


def without(data, omit):
    """除く入力の行を持つケースの名前。"""
    blocks = re.split(rb"(?m)(?=^case )", data.replace(b"\r\n", b"\n"))[1:]
    return {block.split(b"\n", 1)[0][5:].decode("ascii") for block in blocks if omit and re.search(omit, block)}


def compare(repo, suite, module, pattern, omit, count):
    work = OUT / suite
    work.mkdir(parents=True, exist_ok=True)
    cases = source(repo, f"cases/{suite}.txt")
    golden = f"golden/{suite}-32"
    answer = source(repo, f"{golden}/stdout.txt").replace(b"\r\n", b"\n")
    header = f"kikizake {suite}\n".encode()
    if not answer.startswith(header) or not answer.endswith(b"done\n"):
        raise ValueError(f"{suite}: 不完全な実機の記録")
    omitted = without(cases, omit)
    names, body = select(cases, pattern, count, omitted)
    recorded, expected = select(answer.removesuffix(b"done\n"), pattern, count, omitted)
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
    # 記録は初めの一回の初期化だけを使い、一つのスレッドで動く。どちらの初期化でも WIC の答えは同じ。
    subprocess.run([
        *compiler, "-O2", "-DCoInitializeEx(reserved,kind)=CoInitialize(reserved)", "-mno-sse", "-Dmain=kz_main", '-DKIKIZAKE_CASES="cases.h"',
        f'-DKIKIZAKE_SUITE="{suite}"', "main.c", *sources, "start.c",
        "-nostdlib", "-Wl,--entry,_start", crt, "-lgdi32", "-luser32", "-lkernel32", "-lole32", "-luuid",
        "-o", "runner.exe",
    ], cwd=work, check=True)
    sake = ROOT / "target/release" / ("sake.exe" if os.name == "nt" else "sake")
    run = subprocess.run([sake, "run", "runner.exe", "--steps", "2000000000"],
                         cwd=work, stdout=subprocess.PIPE, timeout=600)
    actual = run.stdout.replace(b"\r\n", b"\n")
    (work / "actual.txt").write_bytes(actual)
    (work / "expected.txt").write_bytes(expected)
    if actual != expected or run.returncode != exit_code:
        for line in islice(difflib.unified_diff(expected.decode().splitlines(), actual.decode().splitlines(), lineterm=""), 36):
            print(line)
        raise SystemExit(f"{suite}: 出力または終了コードが不一致 ({run.returncode} / {exit_code})")
    print(f"{suite}-32: {count} 件一致", flush=True)


if __name__ == "__main__":
    repo = Path(sys.argv[1]).resolve()
    # スイートは別の置き場で動く別のプロセスなので、並べて走らせる。
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        for done in [pool.submit(compare, repo, suite, *config) for suite, config in SUITES.items()]:
            done.result()
