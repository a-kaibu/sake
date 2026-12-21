"""scripts/ci/kani.py の自己試験。Kani を動かさずに、証明の欠落・失敗・食い違いを拒むことと、crate ごとに一度だけ呼ぶことを確かめる。"""

import copy
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

import kani

NAMES = ["proofs::first", "win::gdi32::proofs::second", "win::gdi32::proofs::third"]


def report(names):
    count = len(names)
    return {"verification_results": {
        "summary": {"total_harnesses": count, "executed": count, "successful": count, "failed": 0, "status": "completed"},
        "results": [{"harness_id": name, "status": "Success", "duration_ms": 1500} for name in reversed(names)],
    }}


class Receipt(unittest.TestCase):
    def test_the_exact_set_passes_in_any_order(self):
        self.assertEqual(kani.verified(report(NAMES), NAMES), dict.fromkeys(NAMES, 1.5))

    def test_missing_extra_repeated_failed_and_incomplete_runs_fail(self):
        def edit(change):
            made = copy.deepcopy(report(NAMES))
            change(made["verification_results"])
            return made
        broken = {
            "missing": edit(lambda run: run["results"].pop()),
            "repeated": edit(lambda run: run["results"].append(run["results"][0])),
            "extra": report([*NAMES, "proofs::other"]),
            "renamed": edit(lambda run: run["results"][0].update(harness_id="proofs::other")),
            "failure": edit(lambda run: run["results"][0].update(status="Failure")),
            "timeout": edit(lambda run: run["results"][0].update(status="Timeout")),
            "stopped": edit(lambda run: run["summary"].update(status="completed_with_fail_fast")),
            "uncounted": edit(lambda run: run["summary"].update(successful=2)),
            "bool": edit(lambda run: run["summary"].update(failed=False)),
        }
        for name, row in broken.items():
            with self.subTest(name), self.assertRaises(ValueError):
                kani.verified(row, NAMES)


class Sources(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.write("crates/a/src/proofs.rs", "#[kani::proof]\n#[kani::unwind(1)]\nfn first() {}\n")
        self.write("crates/a/src/win/gdi32/proofs.rs", "#[kani::proof]\nfn second() {}\nfn helper() {}\n#[kani::proof]\nfn third() {}\n")
        self.write("guest/crt/proofs/k.c", "/* cbmc::proof */\nvoid in_c(void) {\n}\n")

    def write(self, path, text):
        (self.root / path).parent.mkdir(parents=True, exist_ok=True)
        (self.root / path).write_text(text, encoding="utf-8")

    def test_every_proof_is_found_with_its_full_name(self):
        self.assertEqual(kani.rust_proofs(self.root), {"a": NAMES})
        self.assertEqual(list(kani.c_proofs(self.root)), ["in_c"])

    def test_marks_without_a_proof_fail(self):
        for text in ("#[kani::proof]\n", "#[kani::proof]\n#[kani::proof]\nfn one() {}\n", "fn none() {}\n"):
            with self.subTest(text), self.assertRaises(ValueError):
                self.write("crates/a/src/proofs.rs", text)
                kani.rust_proofs(self.root)
        for text in ("/* cbmc::proof */\n", "/* cbmc::proof */\nvoid f(int x) {\n", "void f(void) {\n",
                     "/* cbmc::proof */\nvoid f(void) {\n/* cbmc::proof */\nvoid f(void) {\n"):
            with self.subTest(text), self.assertRaises(ValueError):
                self.write("guest/crt/proofs/k.c", text)
                kani.c_proofs(self.root)

    def test_a_broken_ledger_fails(self):
        self.assertEqual(kani.read_ledger("# 説明\nfirst\t2\t全て\n"), {"first": ("2", "全て")})
        for text in ("first\t2\n", "first\t0\t全て\n", "first\t2\t \n", "first\t2\t全て\nfirst\t2\t全て\n"):
            with self.subTest(text), self.assertRaises(ValueError):
                kani.read_ledger(text)


@unittest.skipUnless(sys.platform.startswith("linux"), "偽の cargo と cbmc は Linux で動かす")
class Driver(Sources):
    def drive(self, ledger, dropped="", cbmc="VERIFICATION SUCCESSFUL"):
        """偽の cargo・cbmc で kani.py を動かし、結果と cargo の呼び出しを返す。"""
        self.write("docs/proofs.tsv", ledger)
        (self.root / "scripts/ci").mkdir(parents=True, exist_ok=True)
        shutil.copyfile(kani.__file__, self.root / "scripts/ci/kani.py")
        self.write("bin/cargo", f"#!{sys.executable}\nimport json, os, sys\nargs = sys.argv[1:]\n"
                   "open(os.environ['SPY'], 'a').write(' '.join(args[:3]) + '\\n')\n"
                   f"names = [n for n in {NAMES!r} if n != {dropped!r}]\ncount = len(names)\n"
                   "json.dump({'verification_results': {'summary': {'total_harnesses': count, 'executed': count, 'successful': count, 'failed': 0,"
                   " 'status': 'completed'}, 'results': [{'harness_id': n, 'status': 'Success', 'duration_ms': 1} for n in names]}},"
                   " open(args[args.index('--export-json') + 1], 'w'))\n")
        self.write("home/kani-0/bin/cbmc", f"#!/bin/sh\necho '{cbmc}'\n")
        for tool in ("bin/cargo", "home/kani-0/bin/cbmc"):
            (self.root / tool).chmod(0o755)
        spy = self.root / "calls"
        spy.write_text("", encoding="utf-8")
        env = dict(os.environ, PATH=f"{self.root / 'bin'}{os.pathsep}{os.environ['PATH']}", KANI_HOME=str(self.root / "home"), SPY=str(spy))
        done = subprocess.run([sys.executable, "-B", str(self.root / "scripts/ci/kani.py")], env=env, text=True, capture_output=True, timeout=30, check=False)
        return done, spy.read_text(encoding="utf-8").splitlines()

    LEDGER = "first\t1\t全て\nsecond\t1\t全て\nthird\t1\t全て\nin_c\t4\t全て\n"

    def test_one_call_per_crate_runs_every_proof(self):
        done, calls = self.drive(self.LEDGER)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(calls, ["kani -p a"])
        self.assertIn("4 個の証明が成功した", done.stdout)

    def test_a_dropped_proof_a_failed_c_proof_and_an_unlisted_proof_fail(self):
        for title, given in {"dropped": {"ledger": self.LEDGER, "dropped": NAMES[1]},
                             "c": {"ledger": self.LEDGER, "cbmc": "VERIFICATION FAILED"},
                             "unlisted": {"ledger": self.LEDGER.replace("third", "other")}}.items():
            with self.subTest(title):
                done, _ = self.drive(**given)
                self.assertNotEqual(done.returncode, 0)
                self.assertIn("FAILED", done.stderr)


if __name__ == "__main__":
    unittest.main()
