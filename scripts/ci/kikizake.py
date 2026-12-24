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
# スイート、runner のモジュール、採用するケース名の正規表現、固定件数、(あれば) 除く入力の行の正規表現
SUITES = {
    # 16/24/32 ビットと 8 ビットの間の変換は色表の環境差があり、別途照合する。
    "pixel": (("gdi",), r"pixel-\d+|dibits-(?!(?:8-(?:16|16565|24|32)|(?:16|16565|24|32)-8)$)\d+-\d+", 48),
    # 破線の枠と曲線、6.5 画素以上のペン、破線の太いペンは sake が拒む (Gdi32Case の DashedPenFrame・DashedPen・PenWiderThan6_5・DashedWidePen)。
    "lines": (("gdi", "gdiline"), r"(?!dash-(?:(?:rect|poly|ellipse|bezier)(?:-after-line)?|line-after-rect|bezierto-cont)$|broad-(?:7|8|12)$|geodash-).+", 676),
    "region": (("gdi", "gdirgn"), r"(?:combine|draw|query|clip|selclip)-.+", 421),
    "stretch": (("gdi",), r"scale-[xy]", 2),
    # DirectDraw の面・クリッパ・色表・DC・Lock・Flip・8 ビットの転送の、全てのケース。
    "ddraw": (("ddraw",), r".+", 354),
    "ddclip": (("ddraw",), r".+", 251),
    "ddpal": (("ddraw",), r".+", 98),
    "dddc": (("ddraw",), r".+", 48),
    "ddlock": (("ddraw",), r".+", 101),
    "ddflip": (("ddraw",), r".+", 68),
    "dd8": (("ddraw",), r".+", 67),
    "d3d8draw": (("gdi", "d3d9", "d3d9draw", "d3d8draw"), r".+", 2257),
    # 除くのは、テクスチャ・リスト・配列・評価器・選択・字形の API を使うものと、書いていない面の値や、決まりの無い
    # GL_NEVER の画素が記録に出るもの (accum-undefined-*・gap-copy-0・edge-blend-alpha-buffer・depth-0)。
    "opengl": (("gdi", "opengl"), r"(?!tex-|array-more|wgl-dib-font|gap-(?:select|list|array|wgl|eval|forms|copy)|selection|feedback|list-more"
               r"|attrib-more-(?:current|list)|raster-more-offset-(?:line|wide)-cut|accum-undefined|depth-0$|edge-blend-alpha-buffer).+", 1146),
    "wic": (("gdi", "wic"), r".+", 864),
    # wdecode はファイルを読む物。
    "wictransform": (("gdi", "wicimage"), r".+", 411, rb"\bwdecode\b"),
    # 16 ビットの成分の面積の平均だけは、単精度の形式で答える。全ての画素を一度に書く bigread-whole は、書き出しだけで
    # 180 億命令かかるので、crates/sake-image の large_pictures_match_the_records が同じ画素を確かめる。
    "wicscale": (("gdi", "wicimage"), r"(?!bigread-whole-).+", 2833, rb"\bwbits (?:gray16|rgba64) [^\n]*\nwscale \d+ \d+ fant\b"),
    "wicpalette": (("gdi", "wicimage"), r".+", 38),
}

# ビデオメモリの面の行の幅は表示のドライバーが決める (kikizake の DDRAW.VID: 計測機は 4 か 8 の倍数、RTX 2080 Ti の
# Windows は 128 の倍数)。sake は 128 の倍数の方 (guest/ddver.golden) に合わせるので、記述とその直後の Lock のこの欄だけを比べない。
VIDEO_DESC = re.compile(rb"(?m)^(desc [0-9a-f]{8} \d+ \d+ )\d+( [0-9a-f]{4}[4-7c-f][0-9a-f]{3} .*)(\nlock )?(?(3)\d+)")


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


def comparable(output):
    """表示のドライバーで変わる欄を除いた出力。"""
    return VIDEO_DESC.sub(lambda row: row[1] + b"driver" + row[2] + (row[3] + b"driver" if row[3] else b""), output)


# 一つの実行ファイルに入れるケースの数。ケースは互いに独立なので、分けて並べて動かす (一つの組が他の全ての組より長い)。
CHUNK = 64


def chunks(names, body, expected):
    """選んだケースと記録を、CHUNK 件ずつの (ケースの入力, 記録) に分ける。"""
    inputs, answers = (re.split(rb"(?m)(?=^case )", data)[1:] for data in (body, expected))
    if not len(names) == len(inputs) == len(answers):
        raise ValueError(f"ケースと記録の数が合わない ({len(names)} / {len(inputs)} / {len(answers)})")
    return [(b"".join(inputs[at:at + CHUNK]), b"".join(answers[at:at + CHUNK])) for at in range(0, len(names), CHUNK)]


def prepare(repo, suite, modules, pattern, count, omit=None):
    """組を分けた一つずつの照合 (呼ぶと、違いの行の一覧を返す)。"""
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
    exit_code = int(source(repo, f"{golden}/exit"))
    sources = [m + ".c" for m in modules]
    headers = ["core.h", "gdi.h"] if "gdi" in modules else ["core.h"]
    files = {name: source(repo, "runner/" + name) for name in ("main.c", *headers, *sources)}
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
    # 記録は初めの一回の初期化だけを使い、一つのスレッドで動く。どちらの初期化でも WIC の答えは同じ。
    subprocess.run([
        *compiler, "-O2", "-DCoInitializeEx(reserved,kind)=CoInitialize(reserved)", "-mno-sse", "-Dmain=kz_main", '-DKIKIZAKE_CASES="cases.h"',
        f'-DKIKIZAKE_SUITE="{suite}"', "main.c", *sources, "start.c",
        "-nostdlib", "-Wl,--entry,_start", crt, "-lgdi32", "-luser32", "-lkernel32", "-lole32", "-luuid",
        "-o", "runner.exe",
    ], cwd=work, check=True)
    sake = ROOT / "target/release" / ("sake.exe" if os.name == "nt" else "sake")
    # 翻訳した実行 (参照実行器より数倍速く、同じ出力になることは sake-trials cross が確かめる)。
    ran = subprocess.run([sake, "prof", "run", "runner.exe", "-o", "run.sakeprof", "--engine", "optimizing", "--no-guest", "--steps", "20000000000"],
                         cwd=work, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=600)
    actual = ran.stdout.replace(b"\r\n", b"\n")
    (work / "actual.txt").write_bytes(actual)
    (work / "expected.txt").write_bytes(expected)
    actual, expected = comparable(actual), comparable(expected)
    if actual == expected and ran.returncode == exit_code:
        return []
    lines = difflib.unified_diff(expected.decode().splitlines(), actual.decode().splitlines(), lineterm="")
    return [ran.stderr.decode(errors="replace")[-4000:], *islice(lines, 36), f"{work}: 出力または終了コードが不一致 ({ran.returncode} / {exit_code})"]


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
