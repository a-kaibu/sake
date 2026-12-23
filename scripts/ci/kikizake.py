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
# スイート、gdi.c 以外のモジュール (空白で区切る)、採用するケース名の正規表現、固定件数
SUITES = {
    # 16/24/32 ビットと 8 ビットの間の変換は色表の環境差があり、別途照合する。
    "pixel": ("", r"pixel-\d+|dibits-(?!(?:8-(?:16|16565|24|32)|(?:16|16565|24|32)-8)$)\d+-\d+", 48),
    "lines": ("gdiline", r".+", 673),
    "region": ("gdirgn", r"(?:combine|draw|query|clip|selclip)-.+", 421),
    "stretch": ("", r"scale-[xy]", 2),
    "d3d8draw": ("d3d9 d3d9draw d3d8draw", r".+", 2108),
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


# 一つの実行ファイルに入れるケースの数。ケースは互いに独立なので、分けて並べて動かす (一つの組が他の全ての組より長い)。
CHUNK = 64


def chunks(names, body, expected):
    """選んだケースと記録を、CHUNK 件ずつの (ケースの入力, 記録) に分ける。"""
    inputs, answers = (re.split(rb"(?m)(?=^case )", data)[1:] for data in (body, expected))
    if not len(names) == len(inputs) == len(answers):
        raise ValueError(f"ケースと記録の数が合わない ({len(names)} / {len(inputs)} / {len(answers)})")
    return [(b"".join(inputs[at:at + CHUNK]), b"".join(answers[at:at + CHUNK])) for at in range(0, len(names), CHUNK)]


def prepare(repo, suite, module, pattern, count):
    """組を分けた一つずつの照合 (呼ぶと、違いの行の一覧を返す)。"""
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
    exit_code = int(source(repo, f"{golden}/exit"))
    modules = ["gdi", *module.split()]
    sources = [m + ".c" for m in modules]
    files = {name: source(repo, "runner/" + name) for name in ("main.c", "core.h", "gdi.h", *sources)}
    parts = chunks(names, body, expected)
    return [lambda at=at, part=part: compare(OUT / suite / str(at), suite, modules, files, part[0], header + part[1] + b"done\n", exit_code)
            for at, part in enumerate(parts)]


def compare(work, suite, modules, files, body, expected, exit_code):
    work.mkdir(parents=True, exist_ok=True)
    sources = [m + ".c" for m in modules]
    for name in files:
        (work / name).write_bytes(files[name])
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
    subprocess.run([
        *compiler, "-O2", "-mno-sse", "-Dmain=kz_main", '-DKIKIZAKE_CASES="cases.h"',
        f'-DKIKIZAKE_SUITE="{suite}"', "main.c", *sources, "start.c",
        "-nostdlib", "-Wl,--entry,_start", crt, "-lgdi32", "-luser32", "-lkernel32",
        "-o", "runner.exe",
    ], cwd=work, check=True)
    sake = ROOT / "target/release" / ("sake.exe" if os.name == "nt" else "sake")
    run = subprocess.run([sake, "run", "runner.exe", "--steps", "2000000000"],
                         cwd=work, stdout=subprocess.PIPE, timeout=600)
    actual = run.stdout.replace(b"\r\n", b"\n")
    (work / "actual.txt").write_bytes(actual)
    (work / "expected.txt").write_bytes(expected)
    if actual != expected or run.returncode != exit_code:
        found = [f"{work}: 出力または終了コードが不一致 ({run.returncode} / {exit_code})"]
        return found + list(islice(difflib.unified_diff(expected.decode().splitlines(), actual.decode().splitlines(), lineterm=""), 36))
    return []


if __name__ == "__main__":
    repo = Path(sys.argv[1]).resolve()
    failed = False
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        started = [(suite, config[2], [pool.submit(part) for part in prepare(repo, suite, *config)]) for suite, config in SUITES.items()]
        for suite, count, parts in started:
            wrong = [line for part in parts for line in part.result()]
            print("\n".join(wrong) if wrong else f"{suite}-32: {count} 件一致", flush=True)
            failed = failed or bool(wrong)
    sys.exit(1 if failed else 0)
