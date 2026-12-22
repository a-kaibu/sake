"""Kani の証明 (crates/*/src/**/proofs.rs) とゲストの C の証明 (guest/crt/proofs/*.c、Kani に同梱の CBMC) を全て確かめる。

- crate ごとに cargo kani を一度だけ動かし、証明を JOBS 個並べて解く。証明ごとに呼ぶと、そのたびに crate 全体を
  コンパイルし直す (sake では一つ約 10 秒。証明が 200 を超えると、解く時間よりコンパイルの時間が長くなっていた)。
- assert へ届くかの検査 (--no-assertion-reach-checks で外す) は、届くたびに CBMC が道筋を書き出し、解く時間より長くかかる。
  結果は証明の成否に関わらず、画面に UNREACHABLE と出るだけなので、走らせない。
- どの証明を走らせたかは cargo kani の記録 (--export-json) から読み、ソースにある証明と過不足なく同じで、全て成功した
  ことを確かめる。画面の文は読まない。
- 証明の検証条件と範囲は docs/proofs.tsv。範囲の書かれていない証明があれば、走らせる前に落とす。
"""

import concurrent.futures
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
LEDGER = "docs/proofs.tsv"
# 一つの証明の時間の上限 (秒)。超えた証明は失敗にする。
LIMIT = 300
# 同時に解く証明の数。CI の runner は 4 CPU・16 GB で、重い証明が重なると合わせて 10 GB ほど使う。一つで 4 GB を超える証明は
# 同じ表を何度も引かない式に直す (日本語の一バイトの写しは、写し方ごとに表を引いて 6.9 GB 使っていた)。
JOBS = 4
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
    require(not failed, f"失敗した証明 (上限 {LIMIT} 秒): {failed}")
    same([row["harness_id"] for row in results], names, "走った証明とソースの証明")
    summary = report["verification_results"]["summary"]
    require(summary["status"] == "completed", f"cargo kani が最後まで走らなかった: {summary['status']}")
    for key, value in (("total_harnesses", len(names)), ("executed", len(names)), ("successful", len(names)), ("failed", 0)):
        require(type(summary[key]) is int and summary[key] == value, f"cargo kani の数え ({key}) が {summary[key]}、証明は {len(names)}")
    return {row["harness_id"]: int(row["duration_ms"]) / 1000 for row in results}


def run_rust(package, names):
    with tempfile.TemporaryDirectory() as scratch:
        receipt = Path(scratch) / "receipt.json"
        done = subprocess.run(
            ["cargo", "kani", "-p", package, "-Z", "stubbing", "-Z", "unstable-options", "--no-assertion-reach-checks", "--jobs", str(JOBS),
             "--output-format", "terse", "--harness-timeout", str(LIMIT), "--export-json", str(receipt)],
            cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=False)
        try:
            require(receipt.is_file(), f"cargo kani -p {package} が記録を残さなかった")
            times = verified(json.loads(receipt.read_text(encoding="utf-8")), names)
            require(done.returncode == 0, f"cargo kani -p {package} が {done.returncode} で終わった")
        except ValueError:
            print(done.stdout, file=sys.stderr)
            raise
        return times


def run_c(cbmc, name, path, bound):
    """C の証明を、展開しきったことも確かめて動かす (32 ビットの x86)。"""
    started = time.monotonic()
    done = subprocess.run(
        ["timeout", str(LIMIT), cbmc, str(path), "--i386-linux", "--function", name, "--unwind", bound, "--unwinding-assertions",
         "--bounds-check", "--pointer-check", "--signed-overflow-check", "--pointer-overflow-check", "--div-by-zero-check"],
        cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=False)
    require(done.returncode == 0 and "VERIFICATION SUCCESSFUL" in done.stdout.splitlines(),
            f"C の証明 {name} が失敗した (終了 {done.returncode}、上限 {LIMIT} 秒)\n{done.stdout[-6000:]}")
    return time.monotonic() - started


def main():
    rust, c = rust_proofs(ROOT), c_proofs(ROOT)
    ledger = read_ledger((ROOT / LEDGER).read_text(encoding="utf-8"))
    same([name.rsplit("::", 1)[1] for names in rust.values() for name in names] + list(c), ledger, f"ソースの証明と {LEDGER}")
    times = {}
    for package, names in sorted(rust.items()):
        started = time.monotonic()
        times.update(run_rust(package, names))
        print(f"{package}: {len(names)} 個の証明 {time.monotonic() - started:.0f} 秒 (コンパイルを含む)", flush=True)
    kani = Path(os.environ.get("KANI_HOME", Path.home() / ".kani"))
    found = sorted(kani.glob("kani-*/bin/cbmc"))
    require(len(found) == 1, f"Kani に同梱の cbmc が一つに決まらない (cargo kani setup): {found}")
    with concurrent.futures.ThreadPoolExecutor(JOBS) as pool:
        running = {name: pool.submit(run_c, str(found[0]), name, path, ledger[name][0]) for name, path in c.items()}
        times.update({name: job.result() for name, job in running.items()})
    for name, seconds in sorted(times.items(), key=lambda row: -row[1]):
        bound, scope = ledger[name.rsplit("::", 1)[-1]]
        print(f"ok        {name} ({seconds:.1f} 秒、展開の上限 {bound}、範囲: {scope})")
    print(f"{len(times)} 個の証明が成功した")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError) as error:
        sys.exit(f"FAILED    {error}")
