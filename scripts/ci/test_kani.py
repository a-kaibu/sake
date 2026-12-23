"""scripts/ci/kani.py の自己試験。Kani を動かさずに、証明の欠落・失敗・食い違いを拒むことと、crate ごとに一度だけ呼ぶことを確かめる。"""

import copy
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

import affected
import kani

NAMES = ["proofs::first", "win::gdi32::proofs::second", "win::gdi32::proofs::third"]


def report(names):
    count = len(names)
    return {"verification_results": {
        "summary": {"total_harnesses": count, "executed": count, "successful": count, "failed": 0, "status": "completed"},
        "results": [{"harness_id": name, "status": "Success", "duration_ms": 1500} for name in reversed(names)],
    }}


class Output(unittest.TestCase):
    def test_a_failed_check_survives_thousands_of_successful_ones(self):
        passed = "\n".join(f"[f.assertion.{at}] line {at} 表の中: SUCCESS" for at in range(2000))
        failed = "[call_body.assertion.2] line 383 初めに合う catch: FAILURE"
        self.assertIn(failed, kani.failures(f"{failed}\n{passed}\nVERIFICATION FAILED"))


class Room(unittest.TestCase):
    def test_a_process_over_the_room_fails_by_itself(self):
        def grown(size):
            return subprocess.run([sys.executable, "-c", f"import mmap; mmap.mmap(-1, {size})"], stderr=subprocess.DEVNULL, preexec_fn=kani.bounded, check=False).returncode
        self.assertEqual(grown(1 << 20), 0)
        self.assertNotEqual(grown(kani.ROOM), 0)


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

    def test_the_wide_library_is_solved_with_wide_pointers(self):
        proofs = kani.ROOT / "guest/crt/proofs"
        self.assertEqual(kani.c_width(proofs / "kernelbase.c"), ("--i386-linux",))
        self.assertIn("--LLP64", kani.c_width(proofs / "kernelbase64.c"))
        self.assertIn("#define _WIN64 1\n", (proofs / "kernelbase64.c").read_text(encoding="utf-8"))

    def test_a_broken_ledger_fails(self):
        self.assertEqual(kani.read_ledger("# 説明\nfirst\t2\t全て\n"), {"first": ("2", "全て")})
        for text in ("first\t2\n", "first\t0\t全て\n", "first\t2\t \n", "first\t2\t全て\nfirst\t2\t全て\n"):
            with self.subTest(text), self.assertRaises(ValueError):
                kani.read_ledger(text)


@unittest.skipUnless(sys.platform.startswith("linux"), "偽の cargo と cbmc は Linux で動かす")
class Driver(Sources):
    def drive(self, ledger, *base, dropped="", cbmc="VERIFICATION SUCCESSFUL", spied="", after=""):
        """偽の cargo・cbmc で kani.py を動かし、結果と cargo の呼び出しを返す。"""
        self.write("docs/proofs.tsv", ledger)
        (self.root / "scripts/ci").mkdir(parents=True, exist_ok=True)
        for module in (kani, affected):
            shutil.copyfile(module.__file__, self.root / "scripts/ci" / Path(module.__file__).name)
        self.write("bin/cargo", f"#!{sys.executable}\nimport json, os, sys\nargs = sys.argv[1:]\n"
                   "picked = [name for at, name in enumerate(args) if args[at - 1] == '--harness']\n"
                   f"assert not set({spied.split()!r}) & set(os.environ)\n"
                   "open(os.environ['SPY'], 'a').write(' '.join(args[:3] + picked + ['build'] * ('--only-codegen' in args)) + '\\n')\n"
                   f"names = [n for n in picked or {NAMES!r} if n != {dropped!r}]\ncount = len(names)\n"
                   "if '--only-codegen' in args: sys.exit()\n"
                   "print('Thread 0: Checking harness x...', flush=True)\n"
                   # `after` の crate は、`a` のコンパイルが始まるまで解き終わらない。
                   f"import time\nuntil = time.monotonic() + 10\nwhile args[2] == {after!r} and 'kani -p a' not in open(os.environ['SPY']).read():\n"
                   "    assert time.monotonic() < until\n    time.sleep(0.01)\n"
                   "json.dump({'verification_results': {'summary': {'total_harnesses': count, 'executed': count, 'successful': count, 'failed': 0,"
                   " 'status': 'completed'}, 'results': [{'harness_id': n, 'status': 'Success', 'duration_ms': 1} for n in names]}},"
                   " open(args[args.index('--export-json') + 1], 'w'))\n")
        self.write("home/kani-0/bin/cbmc", f"#!/bin/sh\necho '{cbmc}'\n")
        for tool in ("bin/cargo", "home/kani-0/bin/cbmc"):
            (self.root / tool).chmod(0o755)
        spy = self.root / "calls"
        spy.write_text("", encoding="utf-8")
        env = dict(os.environ, PATH=f"{self.root / 'bin'}{os.pathsep}{os.environ['PATH']}", KANI_HOME=str(self.root / "home"), SPY=str(spy))
        done = subprocess.run([sys.executable, "-B", str(self.root / "scripts/ci/kani.py"), *base], env=env, text=True, capture_output=True, timeout=30, check=False)
        return done, spy.read_text(encoding="utf-8").splitlines()

    LEDGER = "first\t1\t全て\nsecond\t1\t全て\nthird\t1\t全て\nin_c\t4\t全て\n"

    def test_each_crate_is_compiled_once_and_solved_once(self):
        done, calls = self.drive(self.LEDGER)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(calls, ["kani -p a build", "kani -p a"])
        self.assertIn("4 個の証明が成功した", done.stdout)

    def test_the_shares_solve_every_proof_once(self):
        solved = []
        for share in ("0/2", "1/2"):
            with mock.patch.dict(os.environ, KANI_SHARE=share):
                done, calls = self.drive(self.LEDGER)
            self.assertEqual(done.returncode, 0, done.stderr)
            solved += [word for call in calls if not call.endswith(" build") for word in call.split()[3:]]
            solved += ["in_c"] * ("ok        in_c " in done.stdout)
        self.assertEqual(sorted(solved), sorted([*NAMES, "in_c"]))
        with mock.patch.dict(os.environ, KANI_SHARE="2/2"):
            self.assertNotEqual(self.drive(self.LEDGER)[0].returncode, 0)
        self.assertEqual([kani.shares(count) for count in (0, 600, 601)], [["0/1"], ["0/1"], ["0/2", "1/2"]])

    def test_the_build_compiles_one_proof_of_each_crate_and_solves_nothing(self):
        self.write("crates/b/src/proofs.rs", "#[kani::proof]\nfn fourth() {}\n")
        done, calls = self.drive(self.LEDGER, "build")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(calls, [f"kani -p a {NAMES[0]} build", "kani -p b proofs::fourth build"])
        self.assertEqual(done.stdout, "")

    def test_the_compiler_does_not_get_the_settings_of_other_builds(self):
        with mock.patch.dict(os.environ, CARGO_INCREMENTAL="1", RUSTC_WRAPPER="/x"):
            done, _ = self.drive(self.LEDGER, "build", spied="CARGO_INCREMENTAL RUSTC_WRAPPER")
        self.assertEqual(done.returncode, 0, done.stderr)

    def test_a_change_runs_only_the_proofs_that_reach_it_in_one_call(self):
        def git(*args):
            subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.com", *args], cwd=self.root, check=True, capture_output=True)
        git("init", "-q")
        self.write("crates/a/src/lib.rs", "fn f() {\n    1;\n}\n\nfn g() {\n    1;\n}\n")
        git("add", ".")
        git("commit", "-qm", "前")
        self.write("crates/a/src/lib.rs", "fn f() {\n    2;\n}\n\nfn g() {\n    1;\n}\n")
        git("commit", "-qam", "後")
        f, g = "crates/a/src/lib.rs|f", "crates/a/src/lib.rs|g"
        affected.write_map(self.root / affected.KANI_MAP, {f"a {NAMES[0]}": {f}, f"a {NAMES[1]}": {f, g}, f"a {NAMES[2]}": {g}}, "x")
        done, calls = self.drive(self.LEDGER, "HEAD^")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(calls, [f"kani -p a {NAMES[0]} {NAMES[1]} build", f"kani -p a {NAMES[0]} {NAMES[1]}"])
        self.assertIn("2 個の証明が成功した", done.stdout)
        # 表に無い証明 (表を作った後に足したもの) は、いつも解く。
        affected.write_map(self.root / affected.KANI_MAP, {f"a {NAMES[0]}": {g}, f"a {NAMES[1]}": {g}}, "x")
        _, calls = self.drive(self.LEDGER, "HEAD^")
        self.assertEqual(calls, [f"kani -p a {NAMES[2]} build", f"kani -p a {NAMES[2]}"])
        (self.root / affected.KANI_MAP).unlink()
        done, calls = self.drive(self.LEDGER, "HEAD^")
        self.assertEqual(calls, ["kani -p a build", "kani -p a"])

    def test_the_large_crate_is_compiled_while_the_small_one_is_solved(self):
        def git(*args):
            subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.com", *args], cwd=self.root, check=True, capture_output=True)
        git("init", "-q")
        for name, text in {"a": "fn f() {}\n" * 100, "b": "fn f() {}\n"}.items():
            self.write(f"crates/{name}/src/lib.rs", text)
        self.write("crates/b/src/proofs.rs", "#[kani::proof]\nfn fourth() {}\n#[kani::proof]\nfn fifth() {}\n")
        git("add", ".")
        git("commit", "-qm", "前")
        for name in ("a", "b"):
            self.write(f"crates/{name}/src/lib.rs", f"fn f() {{\n    {name};\n}}\n" * 100 if name == "a" else "fn f() { 1; }\n")
        git("commit", "-qam", "後")
        # 表にあって変更を通らない証明は解かない。残りは表に無いので解く。
        affected.write_map(self.root / affected.KANI_MAP, dict.fromkeys((f"a {NAMES[1]}", f"a {NAMES[2]}", "b proofs::fifth"), {"crates/a/src/lib.rs|far"}), "x")
        ledger = self.LEDGER + "fourth\t1\t全て\nfifth\t1\t全て\n"
        done, calls = self.drive(ledger, "HEAD^", after="b")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(calls, ["kani -p b proofs::fourth build", "kani -p b proofs::fourth", f"kani -p a {NAMES[0]} build", f"kani -p a {NAMES[0]}"])
        self.assertIn("2 個の証明が成功した", done.stdout)

    def test_a_c_proof_runs_only_when_a_file_it_includes_changed(self):
        self.write("guest/crt/proofs/one.c", '#include "../deep/a.c"\n/* cbmc::proof */\nvoid one(void) {\n')
        self.write("guest/crt/proofs/two.c", "/* cbmc::proof */\nvoid two(void) {\n")
        self.write("guest/crt/deep/a.c", '#  include "b.h"\n')
        self.write("guest/crt/deep/b.h", "")
        c = {"one": self.root / "guest/crt/proofs/one.c", "two": self.root / "guest/crt/proofs/two.c"}
        for files, names in ((["guest/crt/deep/b.h"], {"one"}), (["guest/crt/proofs/two.c"], {"two"}), (["guest/crt/deep/c.c", "README.md"], set()),
                             (["guest/crt/deep/a.c", "guest/crt/proofs/two.c"], {"one", "two"}), (["scripts/ci/kani.py"], {"one", "two"})):
            with self.subTest(files):
                self.assertEqual(set(kani.concerned(self.root, files, c)), names)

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
