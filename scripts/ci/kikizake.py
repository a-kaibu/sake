"""固定した kikizake の x86 ゲストを sake で実行し、Windows の出力とケース単位で照合する。

各スイートの台帳は docs/kikizake-cases.toml。既定は supported —— 一致しないケースは
失敗。unsupported に載るケースは不一致を許すが、一致するようになったら昇格が必要
(そのままでは失敗)。件数は固定 —— 固定リビジョンの更新で増えたケースは評価を要求する。
"""

import difflib
from itertools import islice
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "target/kikizake"
REV = (ROOT / "docs/kikizake.rev").read_text().strip()
# スイート名だけの母集団 —— 範囲・件数・未対応の記録は台帳にある。
SUITES = ["pixel", "lines", "region", "stretch", "xform", "path"]


def ledger():
    data = tomllib.loads((ROOT / "docs/kikizake-cases.toml").read_text("utf-8"))
    suites = {}
    for name, entry in data["suite"].items():
        unsupported = entry.get("unsupported", {})
        if len(set(unsupported)) != len(unsupported):
            raise ValueError(f"{name}: 重複した未対応の記録")
        embed = entry.get("embed", "full")
        if embed not in ("full", "selected"):
            raise ValueError(f"{name}: 埋め込みの指定が不正: {embed}")
        suites[name] = (entry.get("module", ""), entry["scope"], int(entry["count"]), unsupported, embed)
    if set(suites) != set(SUITES):
        raise ValueError(f"台帳とスイートの母集団が異なる: {set(suites) ^ set(SUITES)}")
    return suites


def source(repo, path):
    # 作業ツリーの編集や改行設定を混ぜない。
    return subprocess.check_output(["git", "-C", repo, "show", f"{REV}:{path}"])


def blocks(data):
    result = {}
    for block in re.split(rb"(?m)(?=^case )", data.replace(b"\r\n", b"\n"))[1:]:
        name = block.split(b"\n", 1)[0][5:].decode("ascii")
        if name in result:
            raise ValueError(f"重複したケース: {name}")
        result[name] = block
    return result


def select(data, pattern, count):
    chosen = {name: block for name, block in blocks(data).items() if re.fullmatch(pattern, name)}
    if len(chosen) != count:
        raise ValueError(f"ケースの欠落または重複 ({len(chosen)} / {count})")
    return chosen


def compare_cases(expected, actual, unsupported):
    """ケース単位で照合し、(不一致の一覧, 昇格できる一覧, 記録どおりの不一致の数) を返す。
    expected にあるケースだけを見る —— 範囲外のケースの出力は記録の再現に使うだけ。"""
    failures, promotions, unsupported_failing = [], [], 0
    for name in sorted(expected):
        same = name in expected and name in actual and expected[name] == actual[name]
        if name in unsupported:
            if same:
                promotions.append(name)
            else:
                unsupported_failing += 1
        elif not same:
            failures.append(name)
    return failures, promotions, unsupported_failing


def compare(repo, suite, module, pattern, count, unsupported, embed):
    work = OUT / suite
    work.mkdir(parents=True, exist_ok=True)
    cases = source(repo, f"cases/{suite}.txt")
    golden = f"golden/{suite}-32"
    answer = source(repo, f"{golden}/stdout.txt").replace(b"\r\n", b"\n")
    header = f"kikizake {suite}\n".encode()
    if not answer.startswith(header) or not answer.endswith(b"done\n"):
        raise ValueError(f"{suite}: 不完全な実機の記録")
    chosen = select(cases, pattern, count)
    recorded = select(answer.removesuffix(b"done\n"), pattern, count)
    if sorted(chosen) != sorted(recorded):
        raise ValueError(f"{suite}: 入力と記録のケースが異なる")
    for name in unsupported:
        if name not in chosen:
            raise ValueError(f"{suite}: 範囲に無いケースの未対応の記録: {name}")
    # 埋め込みは原則ファイル全体のバイト列そのまま —— kikizake の build.sh と同じ。
    # 記録も全件の実行で取られたので、範囲外のケースも状態の引き継ぎに影響する
    # (行番号を出すケースはファイルの行数でずれる —— 絞り込みでは合わない)。
    # ただし範囲外のケースが unsupported で実行を止めるなら全体を埋め込めない ——
    # 台帳の embed = "selected" は選んだケースだけを埋め込む (状態の引き継ぎが
    # 無いスイートに限る —— あるなら対応できないので退けなければならない)。
    if embed == "full":
        body = cases
    else:
        body = b"".join(chosen[name] for name in chosen)
    exit_code = int(source(repo, f"{golden}/exit"))
    modules = ["gdi", *module.split()] if module else ["gdi"]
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
    subprocess.run([
        *compiler, "-O2", "-mno-sse", "-Dmain=kz_main", '-DKIKIZAKE_CASES="cases.h"',
        f'-DKIKIZAKE_SUITE="{suite}"', "main.c", *sources, "start.c",
        "-nostdlib", "-Wl,--entry,_start", crt, "-lgdi32", "-luser32", "-lkernel32",
        "-o", "runner.exe",
    ], cwd=work, check=True)
    sake = ROOT / "target/release" / ("sake.exe" if os.name == "nt" else "sake")
    run = subprocess.run([sake, "run", "runner.exe", "--steps", "2000000000"],
                         cwd=work, stdout=subprocess.PIPE, timeout=1800)
    actual = run.stdout.replace(b"\r\n", b"\n")
    (work / "actual.txt").write_bytes(actual)
    # 期待される出力をケース単位に分解する —— 並びは入力のケースの順。
    expected_cases = {name: recorded[name] for name in chosen}
    expected = header + b"".join(expected_cases.values()) + b"done\n"
    (work / "expected.txt").write_bytes(expected)
    actual_cases = blocks(actual.removesuffix(b"done\n")) if actual.startswith(header) else {}
    failures, promotions, unsupported_failing = compare_cases(expected_cases, actual_cases, unsupported)
    incomplete = not actual.endswith(b"done\n") or run.returncode != exit_code
    if failures or promotions or incomplete:
        exp_lines = expected.decode(errors="replace").splitlines()
        act_lines = actual.decode(errors="replace").splitlines()
        for line in islice(difflib.unified_diff(exp_lines, act_lines, lineterm=""), 36):
            print(line)
        for name in sorted(set(failures) | set(promotions))[:8]:
            print(f"  {'昇格できる' if name in promotions else '不一致'}: {name}")
        raise SystemExit(
            f"{suite}: 不一致 {len(failures)} 件・昇格できる未対応 {len(promotions)} 件"
            f"{'・記録が不完全' if incomplete else ''} (終了コード {run.returncode} / {exit_code})")
    print(f"{suite}-32: {count} 件一致 (うち未対応の不一致 {unsupported_failing} 件は台帳の記録どおり)", flush=True)


if __name__ == "__main__":
    repo = Path(sys.argv[1]).resolve()
    config = ledger()
    for suite in SUITES:
        compare(repo, suite, *config[suite])
