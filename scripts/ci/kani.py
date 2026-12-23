"""Kani の証明 (crates/*/src/**/proofs.rs) とゲストの C の証明 (guest/crt/proofs/*.c、Kani に同梱の CBMC) を全て確かめる。

- crate ごとに、証明を一度にコンパイルし、続けて JOBS 個並べて解く。変えた所の証明だけなら、解く間に次の crate をコンパイルする。証明ごとに呼ぶと、そのたびに crate 全体を
  コンパイルし直す (sake では一つ約 10 秒。証明が 200 を超えると、解く時間よりコンパイルの時間が長くなっていた)。
- どの証明を走らせたかは cargo kani の記録 (--export-json) から読み、ソースにある証明と過不足なく同じで、全て成功した
  ことを確かめる。画面の文は読まない。
- `kani.py BASE` は、BASE からの変更を通る証明だけを解く (affected.py)。どの証明がどの関数を通るかの表 (KANI_MAP) は、毎朝の
  run が `kani.py map OUT` で、証明ごとに作った検査の対象から作る。C の証明は、取り込む C のファイルのどれかを変えたときだけ解く。
- `kani.py build` は、証明を解かずに crate ごとに一つの証明をコンパイルする。main の run がその途中結果を残し、PR は依存と変えていない
  crate を作り直さない (手元で 35 秒が 12 秒になる)。
- 証明が PER_JOB 個を超えれば、いくつかの runner に分けて解く: affected.py jobs が組の一覧を出し、それぞれの組は KANI_SHARE (`番目/数`) の
  証明だけを解く。
- 証明の検証条件と範囲は docs/proofs.tsv。範囲の書かれていない証明があれば、走らせる前に落とす。
"""

import concurrent.futures
import json
import os
from pathlib import Path
import re
import resource
import subprocess
import sys
import tempfile
import time

import affected

ROOT = Path(__file__).resolve().parents[2]
LEDGER = "docs/proofs.tsv"
# 一つの証明の時間の上限 (秒)。超えた証明は失敗にする。
LIMIT = 300
# 同時に解く証明の数。CI の runner は 4 CPU・16 GB で、重い証明が重なると合わせて 10 GB ほど使う。一つで 4 GB を超える証明は
# 同じ表を何度も引かない式に直す (日本語の一バイトの写しは、写し方ごとに表を引いて 6.9 GB 使っていた)。
JOBS = 4
# 一つの証明を解く cbmc のアドレス空間の上限 (バイト)。超えた証明は、runner ごと落とさずに自分の名前で失敗する。
ROOM = 6 << 30
# コンパイラのアドレス空間の上限。解く前に一つだけで動く。sake の 1,500 個の証明を一度に作ると 9 GB (一つだけでも 4.5 GB) 使う。
COMPILER_ROOM = 12 << 30
# 一つの runner で解く証明の数の目安。sake の証明は一つで平均 2 秒 (4 つを並べて 1,500 個で 12 分)、コンパイルが約 5 分なので、全てを
# 一つで解くとジョブの上限 (30 分) に収まらない。
PER_JOB = 600
# 変えた所の証明がこの数までなら、crate を重ねて解く。全ての証明を作るコンパイラ (9 GB) と、重い証明 (合わせて 10 GB) は同時には動かせない。
TOGETHER = 100
# cargo kani が、コンパイルを終えて (target の錠を放して) 証明を解き始めたときに書く語。
SOLVING = "Checking harness "
PROOF = "#[kani::proof]"
C_PROOF = "/* cbmc::proof */"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def rust_proofs(root):
    """crate の名前 -> 証明の完全な名前 (`win::gdi32::proofs::gdi_rop2_bit`) の一覧。"""
    found = {}
    for path in sorted(root.glob("crates/*/src/**/proofs.rs")):
        parts = path.relative_to(root).parts
        module = "::".join([*parts[3:-1], "proofs"])
        names = []
        wanted = False
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.strip() == PROOF:
                require(not wanted, f"{path}: {PROOF} の後に証明の関数が無い")
                wanted = True
            elif wanted and (match := re.match(r"fn ([a-z0-9_]+)\(\)", line)):
                names.append(f"{module}::{match[1]}")
                wanted = False
        require(names and not wanted, f"{path}: 証明の関数が見つからない")
        found.setdefault(parts[1], []).extend(names)
    require(found, "Rust の証明が一つも見つからない")
    return found


def c_proofs(root):
    """C の証明の名前 -> ファイル。"""
    found = {}
    for path in sorted(root.glob("guest/crt/proofs/*.c")):
        lines = path.read_text(encoding="utf-8").splitlines()
        marks = [at for at, line in enumerate(lines) if line == C_PROOF]
        require(marks, f"{path}: {C_PROOF} が無い")
        for at in marks:
            match = re.fullmatch(r"void ([a-z0-9_]+)\(void\) \{", "".join(lines[at + 1:at + 2]))
            require(match, f"{path}:{at + 2}: {C_PROOF} の次の行が証明の関数でない")
            require(match[1] not in found, f"C の証明の名前が重複: {match[1]}")
            found[match[1]] = path
    require(found, "C の証明が一つも見つからない")
    return found


def included(path):
    """C のファイル `path` と、そこから辿って取り込む全てのファイル。"""
    found, left = set(), [path.resolve()]
    while left:
        path = left.pop()
        if path not in found:
            found.add(path)
            left += [(path.parent / name).resolve() for name in re.findall(r'^\s*#\s*include\s+"([^"]+)"', path.read_text(encoding="utf-8"), re.M)]
    return found


def concerned(root, files, c):
    """C の証明 `c` のうち、変えたファイル `files` (リポジトリからの道) を取り込むもの。確かめ方を変えたら全て。"""
    if "scripts/ci/kani.py" in files:
        return c
    changed = {(root / name).resolve() for name in files}
    touched = {path for path in set(c.values()) if included(path) & changed}
    return {name: path for name, path in c.items() if path in touched}


def read_ledger(text):
    """証明の名前 -> (展開の上限, 範囲)。"""
    rows = {}
    for line in text.splitlines():
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        require(len(fields) == 3, f"{LEDGER} は証明・展開の上限・範囲の三欄: {line}")
        name, bound, scope = fields
        require(name not in rows, f"{LEDGER} の証明が重複: {name}")
        require(re.fullmatch(r"[1-9][0-9]*", bound) and scope.strip(), f"{LEDGER} の展開の上限か範囲が不正: {name}")
        rows[name] = (bound, scope)
    return rows


def same(actual, expected, title):
    """二つの一覧が重複なく同じ。"""
    require(len(actual) == len(set(actual)), f"{title}: 重複がある")
    missing, extra = sorted(set(expected) - set(actual)), sorted(set(actual) - set(expected))
    require(not missing and not extra, f"{title}: 不足 {missing}、余分 {extra}")


def verified(report, names):
    """cargo kani の記録が、`names` の全ての証明の成功だけを含むことを確かめ、証明 -> 秒 を返す。"""
    results = report["verification_results"]["results"]
    failed = sorted(row["harness_id"] for row in results if row["status"] != "Success")
    require(not failed, f"失敗した証明 (上限 {LIMIT} 秒・{ROOM >> 30} GB。検査が一つも失敗していなければメモリ不足): {failed}")
    same([row["harness_id"] for row in results], names, "走った証明とソースの証明")
    summary = report["verification_results"]["summary"]
    require(summary["status"] == "completed", f"cargo kani が最後まで走らなかった: {summary['status']}")
    for key, value in (("total_harnesses", len(names)), ("executed", len(names)), ("successful", len(names)), ("failed", 0)):
        require(type(summary[key]) is int and summary[key] == value, f"cargo kani の数え ({key}) が {summary[key]}、証明は {len(names)}")
    return {row["harness_id"]: int(row["duration_ms"]) / 1000 for row in results}


def harnesses(root):
    """全ての Rust の証明 (`crate 証明の完全な名前`)。"""
    return [f"{package} {name}" for package, names in rust_proofs(root).items() for name in names]


def write_table(out):
    """どの証明がどの関数を通るかの表を書く。証明ごとの検査の対象 (goto) に残った関数が、その証明の通りうる全て。"""
    sources, reached = affected.Sources(ROOT), {}
    for package in rust_proofs(ROOT):
        with tempfile.TemporaryDirectory(dir=ROOT / "target") as scratch:
            subprocess.run([*command(package), "--only-codegen", "--target-dir", scratch], cwd=ROOT, stdout=subprocess.DEVNULL, check=True)
            built = {"_" + path.name.split("__", 1)[1].removesuffix(".out"): path for path in Path(scratch).rglob("*__*.out") if not path.name.endswith(".symtab.out")}
            with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
                for mangled, shown in zip(built, pool.map(goto_functions, built.values()), strict=True):
                    _, modules, function = affected.function_of(mangled)
                    reached[f"{package} {'::'.join([*modules, function])}"] = {key for name in shown if (key := sources.key(name))}
    same(list(reached), harnesses(ROOT), "表の証明とソースの証明")
    affected.write_map(out, reached, affected.git("rev-parse", "HEAD").strip())
    print(f"{len(reached)} 個の証明の表を {out} に書いた")


def goto_functions(path):
    """goto のファイルに残った関数の飾りの名前。"""
    shown = subprocess.run([str(bundled("goto-instrument")), "--list-goto-functions", str(path)], check=True, capture_output=True, text=True).stdout
    return set(re.findall(r"/\* (_R\w+) \*/", shown))


def bundled(tool):
    """Kani に同梱の CBMC の道具。"""
    kani = Path(os.environ.get("KANI_HOME", Path.home() / ".kani"))
    found = sorted(kani.glob(f"kani-*/bin/{tool}"))
    require(len(found) == 1, f"Kani に同梱の {tool} が一つに決まらない (cargo kani setup): {found}")
    return found[0]


def command(package):
    """crate の証明をコンパイルする cargo kani。assert ごとに届くかを調べる検査は切る: 証明の成否に関わらず、届くたびに反例の
    道筋を書き出す時間が、解く時間より長い。"""
    return ["cargo", "kani", "-p", package, "-Z", "stubbing", "-Z", "unstable-options", "--no-assertion-reach-checks"]


def only(names):
    """証明 `names` だけを選ぶ旗。"""
    return ["--exact", *(part for name in names for part in ("--harness", name))]


def bounded(room=ROOM):
    """子のプロセスのアドレス空間を `room` までにする。"""
    resource.setrlimit(resource.RLIMIT_AS, (room, room))


def shares(count, room=PER_JOB):
    """`count` 個の証明か試験を、`room` 個までの組に分けた一覧 (`番目/数`)。"""
    total = max(1, -(-count // room))
    return [f"{at}/{total}" for at in range(total)]


def shared(names, share):
    """証明か試験 `names` のうち組 `share` のもの。重いものは同じ部品に固まっているので、並びの順に一つずつ配る。"""
    at, total = map(int, share.split("/"))
    require(0 <= at < total, f"組は 番目/数: {share}")
    return sorted(names)[at::total]


def start_rust(package, names, every, jobs, pool):
    """crate の証明をコンパイルし、解き始めたら、結果 (証明 -> 秒) を待つ印を返す。

    cargo は解き始めるまで target の錠を持つので、次の crate の cargo は、この関数が返ってから呼ぶ。
    """
    # 一部の証明だけなら、その名前を一度の呼び出しに並べる (証明ごとに呼ぶと、そのたびに crate 全体をコンパイルし直す)。
    picked = [] if every else only(names)
    made = subprocess.run([*command(package), *picked, "--only-codegen"], cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=False,
                          preexec_fn=lambda: bounded(COMPILER_ROOM))
    require(made.returncode == 0, f"{package} の証明をコンパイルできない\n{made.stdout[-20000:]}")
    scratch = tempfile.TemporaryDirectory()
    receipt = Path(scratch.name) / "receipt.json"
    solving = subprocess.Popen(
        [*command(package), *picked, "--jobs", str(jobs),
         "--output-format", "terse", "--harness-timeout", str(LIMIT), "--export-json", str(receipt)],
        cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, preexec_fn=bounded)
    said = []
    for line in solving.stdout:
        said.append(line)
        if SOLVING in line:
            break

    def finish():
        with scratch:
            said.append(solving.stdout.read())
            code = solving.wait()
            try:
                require(receipt.is_file(), f"cargo kani -p {package} が記録を残さなかった")
                times = verified(json.loads(receipt.read_text(encoding="utf-8")), names)
                require(code == 0, f"cargo kani -p {package} が {code} で終わった")
            except ValueError:
                print("".join(said), file=sys.stderr)
                raise
            return times
    return pool.submit(finish)


def run_rust(chosen, together):
    """crate ごとに選んだ証明 `chosen` (crate -> (証明, 全てか)) を解く。

    `together` なら、ソースの小さい crate から順に解き始め、解く間に次の crate をコンパイルする。一番大きい crate (sake) のコンパイルは 45 秒から
    60 秒かかり、先に終わらせてから他を解くと、分けた crate の重い証明がその後に並んでいた (PR 460 で 264 秒)。
    """
    def size(package):
        return sum(path.stat().st_size for path in (ROOT / "crates" / package / "src").rglob("*.rs"))
    times, running = {}, []
    order = sorted(chosen, key=lambda package: (size(package), package))
    with concurrent.futures.ThreadPoolExecutor(max(1, len(order))) as pool:
        for package in order:
            names, every = chosen[package]
            started = time.monotonic()
            # 重ねて解く間は、最後の (一番大きい) crate だけが CPU の数まで並べる。
            result = start_rust(package, names, every, JOBS if not together or package == order[-1] else JOBS // 2, pool)
            print(f"{package}: {len(names)} 個の証明を {time.monotonic() - started:.0f} 秒でコンパイルした", flush=True)
            running.append(result)
            if not together:
                times.update(result.result())
        for result in running:
            times.update(result.result())
    return times


def build(proofs):
    """crate ごとに一つの証明だけをコンパイルする (依存と crate の途中結果を残すため)。"""
    for package, names in sorted(proofs.items()):
        subprocess.run([*command(package), *only(names[:1]), "--only-codegen"], cwd=ROOT, check=True)


def failures(output):
    """cbmc の出力のうち、成功した検査の行を除いた終わり (検査は千を超えるので、終わりだけを取ると失敗した検査が落ちる)。"""
    return "\n".join(line for line in output.splitlines() if line and not line.endswith(": SUCCESS"))[-6000:]


def c_width(path):
    """C の証明のファイルの、整数と番地の幅の引数。"""
    return ("--arch", "x86_64", "--os", "linux", "--LLP64") if path.stem.endswith("64") else ("--i386-linux",)


def run_c(cbmc, name, path, bound):
    """C の証明を、展開しきったことも確かめて動かす (32 ビットの x86。名前の終わりが 64.c のファイルは x86-64 の Windows の幅)。"""
    started = time.monotonic()
    done = subprocess.run(
        ["timeout", str(LIMIT), cbmc, str(path), *c_width(path), "--function", name, "--unwind", bound, "--unwinding-assertions",
         "--bounds-check", "--pointer-check", "--signed-overflow-check", "--pointer-overflow-check", "--div-by-zero-check"],
        cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=False)
    require(done.returncode == 0 and "VERIFICATION SUCCESSFUL" in done.stdout.splitlines(),
            f"C の証明 {name} が失敗した (終了 {done.returncode}、上限 {LIMIT} 秒)\n{failures(done.stdout)}")
    return time.monotonic() - started


def main(base, share):
    rust, c = rust_proofs(ROOT), c_proofs(ROOT)
    ledger = read_ledger((ROOT / LEDGER).read_text(encoding="utf-8"))
    same([name.rsplit("::", 1)[1] for names in rust.values() for name in names] + list(c), ledger, f"ソースの証明と {LEDGER}")
    change = affected.Change(base) if base else None
    wanted = affected.select_proofs(change, affected.read_map(ROOT / affected.KANI_MAP), harnesses(ROOT)) if change else None
    if change:
        c = concerned(ROOT, change.files, c)
    mine = set(shared(set(harnesses(ROOT)) if wanted is None else wanted, share))
    c = {name: c[name] for name in shared(c, share)}
    chosen = {}
    for package, every in rust.items():
        if names := [name for name in every if f"{package} {name}" in mine]:
            chosen[package] = (names, len(names) == len(every))
    times = run_rust(chosen, wanted is not None and len(mine) <= TOGETHER)
    with concurrent.futures.ThreadPoolExecutor(JOBS) as pool:
        running = {name: pool.submit(run_c, str(bundled("cbmc")), name, path, ledger[name][0]) for name, path in c.items()}
        times.update({name: job.result() for name, job in running.items()})
    for name, seconds in sorted(times.items(), key=lambda row: -row[1]):
        bound, scope = ledger[name.rsplit("::", 1)[-1]]
        print(f"ok        {name} ({seconds:.1f} 秒、展開の上限 {bound}、範囲: {scope})")
    print(f"{len(times)} 個の証明が成功した")


if __name__ == "__main__":
    # 途中結果を引き継ぐビルドの設定 (build_cache.py) のうち、Kani のコンパイラーが使わないもの。
    for name in ("CARGO_INCREMENTAL", "RUSTC_WRAPPER"):
        os.environ.pop(name, None)
    try:
        match sys.argv[1:]:
            case ["map", out]:
                write_table(out)
            case ["build"]:
                build(rust_proofs(ROOT))
            case [] | [_]:
                main("".join(sys.argv[1:]), os.environ.get("KANI_SHARE", "0/1"))
            case _:
                sys.exit("使い方: kani.py [BASE] | build | map OUT")
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        sys.exit(f"FAILED    {error}")
