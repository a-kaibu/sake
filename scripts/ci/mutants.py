"""変異試験 (cargo-mutants) の三つの使い方と、生き残った変異の台帳 docs/mutants-missed.txt。

- guards SHARD COUNT: docs/guards.toml の約束ごとに、守る関数 (functions) の全ての変異を当て、約束の試験の
  binary (tests の名前の binary の部分) が全て捕まえることを確かめる (週次)。
- pr BASE: PR ごとの最小の変異試験。BASE からの差分の行の変異が PR_LIMIT 件以下なら一つのジョブで全て当て、超えれば
  夜間 (nightly.yml) に回す (こた 2026-12-20: PR ごとの変異試験は最低限、残りは夜間バッチ)。
- plan BASE: BASE からの差分の行の変異の数から、diff の shard の数を決めて GitHub Actions の出力の形で書く (夜間)。
- diff BASE SHARD COUNT: BASE からの差分の行の変異だけを当てる (夜間の一つの shard)。
- rotate SHARD COUNT: ワークスペースの全ての変異を ROTATION 個に分け、週ごとに COUNT 個ずつ回して当てる (週次)。

生き残った変異は、台帳に載るものだけを許す (台帳は減る一方: 新しい生き残りは失敗、台帳にあるのに捕まった
変異も「台帳から消す」として失敗)。台帳の一行は `ファイル<TAB>変異` (cargo-mutants の名前から行と桁を除いたもの)
で、同じ関数の同じ変異が二つあれば二行書く。
"""

from collections import Counter
import datetime
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time
import tomllib

ROOT = Path(__file__).resolve().parents[2]
LEDGER = ROOT / "docs/mutants-missed.txt"
GUARDS = ROOT / "docs/guards.toml"
TESTS = ROOT / "docs/tests.txt"
# 週次の回転で全ての変異を分ける数。COUNT 個ずつ回すので ROTATION / COUNT 週で一周する。
ROTATION = 128
OUT = ROOT / "mutants.out"
# PR ごとに一つのジョブで当てる差分の変異の上限。超える PR の変異は夜間に回す (PR の CI の枠を一つより多く使わない)。
PR_LIMIT = 10
# 差分の変異を一つの shard に何件まで載せるか。増分ビルド (変異ごとに約 30 秒) と変異用の nextest の表
# (一つ落ちれば止める) で一件は 1 分前後なので、30 件で 30〜45 分。
DIFF_PER_SHARD = 30
# 夜間の差分の変異の shard の上限。
DIFF_MAX_SHARDS = 16
# 一つの shard に載せてよい件数の上限 (nightly.yml の mutants diff の timeout-minutes に収まる数)。一晩の上限
# (DIFF_MAX_SHARDS * DIFF_SHARD_CAP 件) を超える差分は、この件数の shard に分け、日ごとに違う DIFF_MAX_SHARDS 個を当てる。
# 残りは全ての変異を 8 週で一周する週次 (rotate) が当てる。前は走らせる前に落としていて、起点が進まないので差分が増え続け、
# どの夜も一件も当てられなかった。
DIFF_SHARD_CAP = 80
# baseline を省いた (PR は同じ run の test のジョブが、夜間は main の CI が変異の無い木の試験を確かめる) ときの、一つの変異の試験の上限 (秒)。
# 一つの試験は .config/nextest.toml の mutants の表が 30 秒で止める。
DIFF_TEST_TIMEOUT = 480
# 変異試験の cargo と nextest の環境。Swatinem/rust-cache は CARGO_INCREMENTAL=0 を GITHUB_ENV に書き、ジョブの env の
# 指定より勝つ (変異ごとに sake を一から作り直して一件 260 秒かかっていた)。ここで子のプロセスに直接渡す。
# デバッグの情報は判定に使わない (全ての試験のリンクに載り、変異ごとの作り直しが 28 秒から 50 秒、target が 2.4 GB から 15 GB になる)。
MUTANTS_ENV = {"CARGO_INCREMENTAL": "1", "CARGO_PROFILE_TEST_DEBUG": "0", "NEXTEST_PROFILE": "mutants"}
# 変異の名前の一行 (`file:line:col: what`)。
NAME = re.compile(r"^(?P<file>[^:]+):\d+:\d+: (?P<what>.+)$")


def require(condition, reason):
    if not condition:
        raise SystemExit(reason)


def key(line):
    """cargo-mutants の変異の名前 (`file:line:col: what`) から行と桁を除く。"""
    found = NAME.match(line.strip())
    require(found is not None, f"変異の名前が読めない: {line!r}")
    return f"{found['file']}\t{found['what']}"


def ledger():
    rows = [row for row in LEDGER.read_text(encoding="utf-8").splitlines() if row and not row.startswith("#")]
    require(rows == sorted(rows), "docs/mutants-missed.txt は名前の順に並べる")
    for row in rows:
        file, sep, what = row.partition("\t")
        require(bool(sep and what) and (ROOT / file).is_file(), f"台帳の行が不正か、ファイルが無い: {row!r}")
    return Counter(rows)


def outcomes(out):
    def read(name):
        path = out / name
        return [key(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()] if path.exists() else []
    return Counter(read("missed.txt")), Counter(read("caught.txt")) + Counter(read("timeout.txt"))


def mutants(args, out):
    """cargo mutants を走らせる。0 (全て捕まった)・2 (生き残り)・3 (時間切れ) 以外は道具の失敗。"""
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    env = {**os.environ, **MUTANTS_ENV}
    status = subprocess.run(["cargo", "mutants", "--no-shuffle", "-o", str(out), *args], cwd=ROOT, env=env).returncode
    require(status in (0, 2, 3), f"cargo mutants が失敗した ({status})")
    return outcomes(out / "mutants.out")


def judge(missed, caught, allowed, title):
    """台帳と照らす。新しい生き残りと、台帳にあるのに捕まった変異を挙げ、どちらかがあれば失敗。"""
    fresh = missed - allowed
    stale = Counter({row: n for row, n in allowed.items() if row in caught and missed[row] < n})
    for row in sorted(fresh.elements()):
        print(f"生き残り ({title}): {row}")
    for row in sorted(stale):
        print(f"台帳にあるのに捕まった ({title}、台帳から消す): {row}")
    return not fresh and not stale


def guard_list():
    data = tomllib.loads(GUARDS.read_text(encoding="utf-8"))
    return data.get("guard", [])


def test_filter(tests):
    """約束の試験の binary を全て走らせる nextest の式と、その crate (試験を走らせる package)。"""
    binaries = sorted({test.partition(" ")[0] for test in tests})
    packages = sorted({binary.split("::")[0] for binary in binaries})
    expression = " | ".join(f"binary_id({binary})" for binary in binaries)
    return expression, packages


def mutation_package(spec):
    """関数を変異させる Cargo パッケージを、ファイルに最も近いマニフェストから得る。"""
    path = ROOT / spec.partition(" ")[0]
    for directory in path.parents:
        manifest = directory / "Cargo.toml"
        if manifest.is_file():
            package = tomllib.loads(manifest.read_text(encoding="utf-8")).get("package")
            if package:
                return package["name"]
        if directory == ROOT:
            break
    raise SystemExit(f"変異対象の Cargo パッケージが無い: {spec!r}")


def cross_package_baseline(expression, packages):
    """別パッケージの試験を、変異を当てる前に同じ nextest 条件で走らせる。"""
    args = ["cargo", "nextest", "run", *[f"--package={name}" for name in packages], "-E", expression]
    env = {**os.environ, **MUTANTS_ENV}
    subprocess.run([*args, "--no-run"], cwd=ROOT, env=env, check=True)
    start = time.monotonic()
    subprocess.run([*args, "--no-tests=fail"], cwd=ROOT, env=env, check=True)
    # cargo-mutants 27.1.0 と同じ既定値: 試験時刻の5倍、最低20秒。ビルドは先に済ませる。
    return max(20, math.ceil(5 * (time.monotonic() - start)))


def function_args(spec):
    """`ファイル 関数` を cargo-mutants の対象 (-f と -F) にする。関数は cargo-mutants の名前の書き方。"""
    file, sep, name = spec.partition(" ")
    require(bool(sep and name) and (ROOT / file).is_file(), f"守る関数の書き方が不正か、ファイルが無い: {spec!r}")
    owner, colons, function = name.rpartition("::")
    if colons and re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", owner):
        # cargo-mutants は型の引数と trait の実装を名前に書く (`Tier<'_>::exit`、
        # `<impl Backing for Memory<'_>>::protect_code`)。`型::関数` はそのどれにも当てる。
        escaped = rf"(<impl [^>]* for )?{re.escape(owner)}(<[^>]*>)?>?::{re.escape(function)}"
    else:
        escaped = re.escape(name)
    return ["-f", file, "-F", rf"(replace {escaped}( ->| with )| in {escaped}$)"]


# 守る関数の書き方と、それが当たる (True) か当たらない (False) cargo-mutants の変異の名前。
NAME_CASES = [
    ("crates/sake-cpu/src/exec.rs offset_of", "replace offset_of -> u32 with 0", True),
    ("crates/sake-cpu/src/exec.rs offset_of", "replace | with ^ in offset_of", True),
    ("crates/sake-cpu/src/exec.rs offset_of", "replace offset_of_reg -> u32 with 0", False),
    ("crates/sake-wasmi/src/lib.rs Wasmi::rebuild", "replace Wasmi::rebuild -> Result<(), Failure> with Ok(())", True),
    ("crates/sake-wasm/src/tier.rs Tier::exit", "replace == with != in Tier<'_>::exit", True),
    ("crates/sake-wasm/src/tier.rs Tier::exit", "replace == with != in Tier<'_>::exit_if", False),
    ("crates/sake/src/run/metered.rs Runtime::run_once", "replace Runtime<H, X>::run_once -> Executed with Default::default()", True),
    ("crates/sake/src/mem.rs Memory::protect_code", "replace <impl sake_guestmem::backing::Backing for Memory<'_>>::protect_code -> bool with true", True),
    ("crates/sake/src/mem.rs Memory::protect_code", "delete ! in <impl sake_guestmem::backing::Backing for Memory<'_>>::protect_code", True),
    ("crates/sake/src/mem.rs Memory::protect_code", "delete ! in <impl sake_guestmem::backing::Backing for Memory<'_>>::protect_code_twice", False),
]


def check():
    """台帳の形、守る関数の書き方が cargo-mutants の名前に当たること、全ての guard の関数が対象にできることを確かめる。"""
    ledger()
    for found, want in PR_CASES:
        require(pr_runs(found) == want, f"差分の変異 {found} 件を PR で当てるかが {want} でない")
    for found, want in SHARD_CASES:
        total, picked = diff_shards(found, 0)
        require((total, len(picked)) == want, f"差分の変異 {found} 件の shard の数と一晩に当てる数が {want} でない")
        for day in range(total):
            _, picked = diff_shards(found, day)
            require(len(set(picked)) == want[1] and all(0 <= shard < total for shard in picked), f"差分の変異 {found} 件の {day} 日目の shard が不正")
    total = diff_shards(6355, 0)[0]
    require({shard for day in range(total) for shard in diff_shards(6355, day)[1]} == set(range(total)), "日を重ねても当たらない shard がある")
    for spec, name, want in NAME_CASES:
        pattern = function_args(spec)[3]
        require(bool(re.search(pattern, name)) == want, f"{spec!r} の対象が {name!r} に{'当たらない' if want else '当たる'}")
    for guard in guard_list():
        for spec in guard["functions"]:
            function_args(spec)


def run_guards(shard, count):
    allowed = ledger()
    ok = True
    tested = 0
    baselines = {}
    for index, guard in enumerate(guard_list()):
        if index % count != shard:
            continue
        expression, packages = test_filter(guard["tests"])
        for spec in guard["functions"]:
            args = ["--no-config", "--test-tool", "nextest", *function_args(spec)]
            for package in packages:
                args += ["--test-package", package]
            # cargo-mutants 27.1.0 の baseline は --test-package ではなく、
            # 変異した crate だけを選ぶ。試験の crate が異なる場合だけ、上で baseline を検査する。
            if packages != [mutation_package(spec)]:
                selection = (expression, tuple(packages))
                if selection not in baselines:
                    baselines[selection] = cross_package_baseline(expression, packages)
                args += ["--baseline=skip", f"--timeout={baselines[selection]}"]
            missed, caught = mutants([*args, "--", "-E", expression], OUT / f"guard-{index}")
            found = sum(missed.values()) + sum(caught.values())
            if found == 0:
                print(f"守る関数に変異が一つも無い ({guard['replaces']}): {spec}")
                ok = False
            tested += found
            ok = judge(missed, caught, allowed, f"{guard['replaces']}: {spec}") and ok
    print(f"約束の関数の変異 {tested} 件")
    return ok


def diff_patch(base):
    """BASE からの製品のコードの差分を mutants.out/pr.diff に書く。差分が無ければ None。"""
    diff = subprocess.run(["git", "diff", f"{base}...HEAD", "--", "crates/"], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    if not diff.strip():
        return None
    patch = OUT / "pr.diff"
    patch.parent.mkdir(parents=True, exist_ok=True)
    patch.write_text(diff, encoding="utf-8")
    return patch


def diff_shards(found, day):
    """差分の変異の数から、分ける shard の数と、その日に当てる shard の番号を決める。一晩の上限までは全てを当てる。"""
    if found <= DIFF_MAX_SHARDS * DIFF_SHARD_CAP:
        total = min(DIFF_MAX_SHARDS, -(-found // DIFF_PER_SHARD))
        return total, list(range(total))
    total = -(-found // DIFF_SHARD_CAP)
    return total, sorted((day * DIFF_MAX_SHARDS + k) % total for k in range(DIFF_MAX_SHARDS))


# 変異の数と、分ける shard の数・一晩に当てる shard の数。
SHARD_CASES = [(0, (0, 0)), (1, (1, 1)), (30, (1, 1)), (31, (2, 2)), (480, (16, 16)), (481, (16, 16)), (1280, (16, 16)), (1281, (17, 16)), (6355, (80, 16))]


def listed(patch):
    """差分の行の変異の数 (cargo mutants --list)。差分が無ければ 0。"""
    if patch is None:
        return 0
    names = subprocess.run(["cargo", "mutants", "--list", "--in-diff", str(patch)], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    return sum(1 for line in names.splitlines() if line.strip())


def pr_runs(found):
    """PR のジョブで差分の変異を当てるか (PR_LIMIT 件以下)。超える分は夜間が当てる。"""
    return 0 < found <= PR_LIMIT


# 変異の数と、PR のジョブで当てるか。
PR_CASES = [(0, False), (1, True), (PR_LIMIT, True), (PR_LIMIT + 1, False)]


def run_pr(base):
    """PR ごとの最小の変異試験: 差分の変異が PR_LIMIT 件以下なら一つのジョブで全て当てる。"""
    patch = diff_patch(base)
    found = listed(patch)
    if not pr_runs(found):
        print(f"差分の変異 {found} 件。PR では当てない ({PR_LIMIT} 件を超える分は夜間の nightly.yml が main で当てる)")
        return True
    return run_diff(base, 0, 1)


def run_plan(base):
    """diff の shard の数を GitHub Actions の出力 (count と shards) の形で標準出力に書く。"""
    found = listed(diff_patch(base))
    count, picked = diff_shards(found, datetime.date.today().toordinal())
    print(f"count={count}")
    print(f"shards={json.dumps(picked)}")
    print(f"差分の変異 {found} 件を {count} 個の shard に分け、今夜は {len(picked)} 個を当てる (残りは週次の回転が当てる)", file=sys.stderr)
    return True


def run_diff(base, shard, count):
    patch = diff_patch(base)
    if patch is None:
        print("製品のコードの差分が無い")
        return True
    # 変異の無い木の試験は PR では同じ run の test のジョブが、夜間は main の CI が確かめるので、ここでは省く。
    args = ["--in-diff", str(patch), "--shard", f"{shard}/{count}", "--baseline", "skip", "--timeout", str(DIFF_TEST_TIMEOUT)]
    missed, caught = mutants(args, OUT / f"diff-{shard}")
    print(f"差分の変異 {sum(missed.values()) + sum(caught.values())} 件")
    return judge(missed, caught, ledger(), "差分")


def run_rotate(shard, count):
    """週の回転の一つの shard。結果は mutants.out/ に残し (週次の報告が読む)、missed.txt は台帳に無い生き残りだけ、
    stale.txt は台帳にあるのに捕まった変異にする。判定は報告がまとめるので、ここは失敗にしない。"""
    week = datetime.date.today().isocalendar().week
    slot = (week * count + shard) % ROTATION
    target = OUT.parent / "rotate"
    missed, caught = mutants(["--shard", f"{slot}/{ROTATION}"], target)
    allowed = ledger()
    fresh = missed - allowed
    stale = sorted(row for row, n in allowed.items() if row in caught and missed[row] < n)
    out = target / "mutants.out"
    (out / "missed.txt").write_text("".join(f"{row}\n" for row in sorted(fresh.elements())), encoding="utf-8")
    (out / "stale.txt").write_text("".join(f"{row}\n" for row in stale), encoding="utf-8")
    if OUT.exists():
        shutil.rmtree(OUT)
    shutil.move(str(out), str(OUT))
    shutil.rmtree(target)
    print(f"回転の shard {slot}/{ROTATION}: 変異 {sum(missed.values()) + sum(caught.values())} 件、新しい生き残り {sum(fresh.values())} 件、台帳から消す {len(stale)} 件")
    return True


def main(argv):
    usage = "使い方: mutants.py guards SHARD COUNT | pr BASE | plan BASE | diff BASE SHARD COUNT | rotate SHARD COUNT | ledger | check"
    require(len(argv) >= 1, usage)
    if argv[0] == "ledger" and len(argv) == 1:
        ledger()
        print("台帳は正しい")
        return
    if argv[0] == "check" and len(argv) == 1:
        check()
        print("台帳と守る関数の書き方は正しい")
        return
    if argv[0] == "pr" and len(argv) == 2:
        ok = run_pr(argv[1])
    elif argv[0] == "plan" and len(argv) == 2:
        ok = run_plan(argv[1])
    elif argv[0] == "diff" and len(argv) == 4:
        ok = run_diff(argv[1], int(argv[2]), int(argv[3]))
    elif argv[0] in ("guards", "rotate") and len(argv) == 3:
        shard, count = int(argv[1]), int(argv[2])
        require(0 <= shard < count, "shard の番号が範囲の外")
        ok = (run_guards if argv[0] == "guards" else run_rotate)(shard, count)
    else:
        raise SystemExit(usage)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main(sys.argv[1:])
