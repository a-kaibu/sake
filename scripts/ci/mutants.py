"""変異試験 (cargo-mutants) の三つの使い方と、生き残った変異の台帳 docs/mutants-missed.txt。

- guards SHARD COUNT: docs/guards.toml の約束ごとに、守る関数 (functions) の全ての変異を当て、約束の試験の
  binary (tests の名前の binary の部分) が全て捕まえることを確かめる (週次)。
- diff BASE SHARD COUNT: BASE からの差分の行の変異だけを当てる (PR ごと)。
- rotate SHARD COUNT: ワークスペースの全ての変異を ROTATION 個に分け、週ごとに COUNT 個ずつ回して当てる (週次)。

生き残った変異は、台帳に載るものだけを許す (台帳は減る一方: 新しい生き残りは失敗、台帳にあるのに捕まった
変異も「台帳から消す」として失敗)。台帳の一行は `ファイル<TAB>変異` (cargo-mutants の名前から行と桁を除いたもの)
で、同じ関数の同じ変異が二つあれば二行書く。
"""

from collections import Counter
import datetime
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[2]
LEDGER = ROOT / "docs/mutants-missed.txt"
GUARDS = ROOT / "docs/guards.toml"
TESTS = ROOT / "docs/tests.txt"
# 週次の回転で全ての変異を分ける数。COUNT 個ずつ回すので ROTATION / COUNT 週で一周する。
ROTATION = 128
OUT = ROOT / "mutants.out"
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
    status = subprocess.run(["cargo", "mutants", "--no-shuffle", "-o", str(out), *args], cwd=ROOT).returncode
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
    for index, guard in enumerate(guard_list()):
        if index % count != shard:
            continue
        expression, packages = test_filter(guard["tests"])
        for spec in guard["functions"]:
            args = ["--no-config", "--test-tool", "nextest", *function_args(spec)]
            for package in packages:
                args += ["--test-package", package]
            missed, caught = mutants([*args, "--", "-E", expression], OUT / f"guard-{index}")
            found = sum(missed.values()) + sum(caught.values())
            if found == 0:
                print(f"守る関数に変異が一つも無い ({guard['replaces']}): {spec}")
                ok = False
            tested += found
            ok = judge(missed, caught, allowed, f"{guard['replaces']}: {spec}") and ok
    print(f"約束の関数の変異 {tested} 件")
    return ok


def run_diff(base, shard, count):
    diff = subprocess.run(["git", "diff", f"{base}...HEAD", "--", "crates/"], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    if not diff.strip():
        print("製品のコードの差分が無い")
        return True
    patch = OUT / "pr.diff"
    patch.parent.mkdir(parents=True, exist_ok=True)
    patch.write_text(diff, encoding="utf-8")
    missed, caught = mutants(["--in-diff", str(patch), "--shard", f"{shard}/{count}"], OUT / f"diff-{shard}")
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
    usage = "使い方: mutants.py guards SHARD COUNT | diff BASE SHARD COUNT | rotate SHARD COUNT | ledger | check"
    require(len(argv) >= 1, usage)
    if argv[0] == "ledger" and len(argv) == 1:
        ledger()
        print("台帳は正しい")
        return
    if argv[0] == "check" and len(argv) == 1:
        check()
        print("台帳と守る関数の書き方は正しい")
        return
    if argv[0] == "diff" and len(argv) == 4:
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
