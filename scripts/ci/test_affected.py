"""scripts/ci/affected.py の自己試験。小さなリポジトリを作って変え、関わる検査を選び落とさないことを確かめる。"""

from pathlib import Path
import subprocess
import tempfile
import unittest

import affected

LIB = "crates/sake/src/lib.rs"
MENU = "crates/sake/src/win/menu.rs"
SOURCE = """use std::fmt;

const LIMIT: u32 = 4;

pub fn draw(x: u32) -> u32 {
    x + LIMIT
}

fn pick(x: u32) -> u32 {
    match x {
        0 => 1,
        _ => 2,
    }
}
"""
TESTS = """sake win::menu::tests::draws
sake::guests alpha::the_default_host_matches_windows
sake::guests beta::the_default_host_matches_windows
sake::menu menu::picks
sake-node::node node::alpha_on_node_matches_windows
"""
DRAW, PICK = f"{MENU}|draw", f"{MENU}|pick"
TABLE = {
    "sake win::menu::tests::draws": {DRAW},
    "sake::guests alpha::the_default_host_matches_windows": {DRAW, PICK, f"{LIB}|run"},
    "sake::guests beta::the_default_host_matches_windows": {f"{LIB}|run"},
    "sake::menu menu::picks": {PICK},
}
DRAWS, ALPHA, BETA, PICKS = TABLE
GUESTS = '[[guest]]\nname = "alpha"\ngolden = true\n\n[[guest]]\nname = "beta"\ngolden = true\n'
FILES = {
    LIB: "mod win;\n\nfn run() {\n    win::menu::draw(1);\n}\n",
    MENU: SOURCE,
    "crates/sake/tests/menu.rs": "mod menu {\n    #[test]\n    fn picks() {\n        go();\n    }\n}\n",
    "crates/sake-bench/src/lib.rs": "",
    "crates/sake/Cargo.toml": '[dependencies]\nkome.workspace = true\nsake-guestmem.workspace = true\n\n[dev-dependencies]\nsake-bench.workspace = true\n',
    "crates/sake-bench/Cargo.toml": "",
    "crates/sake-cpu/Cargo.toml": "",
    "crates/sake-cpu/src/lib.rs": "pub fn step() {\n    1;\n}\n",
    "crates/sake-guestmem/Cargo.toml": "[dependencies]\nsake-cpu.workspace = true\n",
    "crates/sake-guestmem/src/page/size.rs": "",
    "docs/tests.txt": TESTS,
    "guest/guests.toml": GUESTS,
    "guest/alpha.c": '#include "user.h"\n',
    "guest/beta.c": '#include "out.h"\n',
    "guest/user.h": '#include "out.h"\n',
    "guest/out.h": "",
    "README.md": "",
}


class Case(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.git("init", "-q")
        self.commit(FILES)

    def git(self, *args):
        subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.com", *args], cwd=self.root, check=True, capture_output=True)

    def commit(self, files):
        for path, text in files.items():
            file = self.root / path
            if text is None:
                file.unlink()
            else:
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_text(text, encoding="utf-8")
        self.git("add", "-A")
        self.git("commit", "-qm", "変更")

    def change(self, files):
        self.commit(files)
        return affected.Change("HEAD^", self.root)

    def picked(self, files, table=None):
        return affected.select_tests(self.change(files), TABLE if table is None else table)


class Tests(Case):
    def test_a_changed_function_selects_only_the_tests_that_reach_it(self):
        self.assertEqual(self.picked({MENU: SOURCE.replace("0 => 1", "0 => 3").replace("_ => 2", "_ => 4")}), {ALPHA, PICKS})

    def test_a_changed_constant_selects_everything_in_the_file(self):
        self.assertEqual(self.picked({MENU: SOURCE.replace("= 4", "= 5")}), {DRAWS, ALPHA, PICKS})

    def test_an_added_function_import_arm_or_comment_selects_nothing(self):
        for text in (SOURCE + "\nfn more() {\n    1;\n}\n", "use std::mem;\n" + SOURCE, SOURCE.replace("0 => 1,", "0 => 1,\n        1 => 5,"), "// 説明\n" + SOURCE):
            with self.subTest(text):
                self.assertEqual(self.picked({MENU: text}), set())
                self.git("reset", "-q", "--hard", "HEAD^")

    def test_a_removed_file_selects_what_reached_it(self):
        self.assertEqual(self.picked({MENU: None}), {DRAWS, ALPHA, PICKS})

    def test_a_file_no_test_is_known_to_reach_widens_to_its_directory(self):
        self.commit({"crates/sake/src/win/table.rs": "pub const TABLE: [u32; 1] = [1];\n"})
        self.assertEqual(self.picked({"crates/sake/src/win/table.rs": "pub const TABLE: [u32; 1] = [2];\n"}), {DRAWS, ALPHA, PICKS})

    def test_a_build_script_and_a_manifest_select_the_whole_crate(self):
        for path in ("crates/sake/build.rs", "crates/sake/build/table.rs", "crates/sake/Cargo.toml"):
            with self.subTest(path):
                self.assertEqual(self.picked({path: "x"}), set(TABLE))

    def test_new_and_unmeasured_tests_always_run(self):
        added = "sake::menu menu::draws_again"
        self.assertEqual(self.picked({"docs/tests.txt": TESTS + added + "\n"}), {added})
        self.assertEqual(self.picked({"README.md": "x"}), {added})
        self.assertEqual(self.picked({"README.md": "y"}, {**TABLE, added: set()}), set())

    def test_a_changed_test_runs(self):
        self.assertEqual(self.picked({"crates/sake/tests/menu.rs": FILES["crates/sake/tests/menu.rs"].replace("go", "come")}), {PICKS})

    def test_a_guest_selects_its_own_tests_and_a_header_those_of_its_users(self):
        for path in ("guest/beta.c", "guest/beta.golden", "scripts/ci/windows-2025/beta.diff"):
            with self.subTest(path):
                self.assertEqual(self.picked({path: '#include "out.h"\n// x\n'}), {BETA})
        self.assertIn(ALPHA, self.picked({"guest/user.h": '#include "out.h"\n// x\n'}))
        self.assertLessEqual({ALPHA, BETA}, self.picked({"guest/out.h": "x"}))
        self.assertEqual(self.picked({"guest/guests.toml": GUESTS.replace("golden = true\n", "golden = true\ngui = true\n", 1)}) & set(TABLE), {ALPHA})

    def test_a_linux_guest_selects_the_tests_that_run_linux_guests(self):
        linux = {f"{binary} runs" for binary in affected.LINUX_TESTS}
        listed = TESTS + "".join(f"{row}\n" for row in sorted(linux))
        for path in ("guest/linux/signal.c", "guest/linux/runtime.rs", "guest/linux/linux.h"):
            with self.subTest(path):
                change = self.change({"docs/tests.txt": listed, path: "x"})
                self.assertLessEqual(linux, affected.select_tests(change, {**TABLE, **{row: set() for row in linux}}))

    def test_the_translated_engine_selects_the_node_tests(self):
        self.assertIn("sake-node::node node::alpha_on_node_matches_windows", self.picked({"crates/sake-cpu/src/lib.rs": "pub fn step() {\n    2;\n}\n"}))

    def test_without_a_table_or_with_a_changed_tool_everything_runs(self):
        self.assertIsNone(affected.select_tests(self.change({"README.md": "x"}), None))
        for path in ("Cargo.lock", "rust-toolchain.toml", "scripts/ci/test.sh", "scripts/ci/affected.py"):
            with self.subTest(path):
                self.assertIsNone(self.picked({path: "x"}))

    def test_a_function_many_tests_reach_is_sampled_from_narrow_to_wide(self):
        table = {f"sake::guests g{at:03}::x": {DRAW, *(f"f{more}" for more in range(at))} for at in range(200)}
        chosen = affected.sample([set(table), {"sake::guests g007::x"}], table)
        self.assertEqual(len(chosen), affected.SAMPLE)
        self.assertIn("sake::guests g007::x", chosen)
        self.assertTrue(min(chosen) < "sake::guests g010" and max(chosen) > "sake::guests g190")

    def test_the_arguments_name_each_selected_test(self):
        out = self.root / "chosen"
        affected.write_tests(self.change({MENU: SOURCE + "/// ```\n"}), {DRAWS, PICKS}, out)
        read = {name: (out / name).read_text(encoding="utf-8").splitlines() for name in ("tests.txt", "targets", "filters", "documented")}
        self.assertEqual(read, {"tests.txt": [DRAWS, PICKS], "targets": ["--lib", "--test=menu"], "documented": ["--package=sake"], "filters": [
            "--filterset=binary_id(=sake) and (test(=win::menu::tests::draws))", "--filterset=binary_id(=sake::menu) and (test(=menu::picks))"]})
        affected.write_tests(affected.Change("HEAD", self.root), None, out)
        self.assertEqual((out / "targets").read_text(encoding="utf-8") + (out / "filters").read_text(encoding="utf-8"), "")
        self.assertEqual((out / "tests.txt").read_text(encoding="utf-8"), "".join(sorted(TESTS.splitlines(True))))


class Others(Case):
    def test_windows_runs_the_changed_guests_and_the_host_only_when_it_changed(self):
        self.assertEqual(affected.native_guests(self.change({"guest/beta.c": "x"})), ({"beta"}, False))
        self.assertEqual(affected.native_guests(self.change({"guest/user.h": "x"})), ({"alpha"}, False))
        self.assertEqual(affected.native_guests(self.change({MENU: "x"})), (set(), False))
        self.assertEqual(affected.native_guests(self.change({"crates/sake-host-native/src/lib.rs": "x"})), (None, True))
        self.assertEqual(affected.native_guests(self.change({"scripts/ci/windows.sh": "x"})), (None, True))

    def test_proofs_that_reach_the_change_and_new_proofs_run(self):
        table = {"sake a": {DRAW}, "sake b": {PICK}}
        change = self.change({MENU: SOURCE.replace("x + LIMIT", "x - LIMIT")})
        self.assertEqual(affected.select_proofs(change, table, ["sake a", "sake b", "sake c"]), {"sake a", "sake c"})
        self.assertIsNone(affected.select_proofs(change, None, ["sake a"]))
        self.assertIsNone(affected.select_proofs(self.change({"Cargo.lock": "x"}), table, ["sake a"]))

    def test_flux_checks_the_changed_sources(self):
        self.assertEqual(affected.flux_files(self.change({MENU: "x", "crates/sake/tests/menu.rs": "y", "crates/sake/src/proofs.rs": "z"})), [MENU])
        self.assertEqual(affected.flux_files(self.change({"README.md": "x"})), [])
        self.assertIsNone(affected.flux_files(self.change({"scripts/ci/flux.sh": "x"})))

    def test_flux_trusts_exactly_the_sources_it_does_not_check(self):
        change = self.change({MENU: "x"})
        flags = affected.flux_flags(change, affected.flux_files(change))
        self.assertEqual(flags, [f"-Finclude=glob:{MENU}", "-Finclude-trusted=glob:crates/sake/src/lib.rs", "-Finclude-trusted=glob:crates/sake/tests/**",
                                 "-Finclude-trusted=glob:crates/sake-bench/**", "-Finclude-trusted=glob:crates/sake-cpu/**", "-Finclude-trusted=glob:crates/sake-guestmem/**", "-Finclude-trusted=glob:target/**"])

    def test_every_job_has_an_answer(self):
        names = set(affected.jobs(None, None, None))
        for files, wanted in (({"README.md": "x"}, set()), ({MENU: "x"}, {"test", "trials", "kani", "flux"}),
                              ({"crates/sake-cpu/src/lib.rs": "x"}, {"test", "trials", "cross", "oracle", "bench", "kani", "flux"}),
                              ({"guest/alpha.c": "x"}, {"test", "windows"})):
            with self.subTest(files):
                change = self.change(files)
                table = {"sake a": {DRAW}, "sake b": {"crates/sake-cpu/src/lib.rs|step"}}
                found = affected.jobs(change, affected.select_tests(change, TABLE), affected.select_proofs(change, table, list(table)))
                self.assertEqual(set(found), names)
                self.assertEqual({name for name, on in found.items() if on}, wanted)

    def test_a_job_whose_steps_or_scripts_changed_runs(self):
        steps = "jobs:\n  bench:\n    steps:\n      - run: scripts/ci/apt.sh valgrind\n\n  flux:\n    steps:\n      - run: scripts/ci/flux.sh\n"
        ci = "on: push\n\n" + steps
        self.commit({affected.CI: ci, "scripts/ci/apt.sh": "a"})
        for files, wanted in (({affected.CI: ci.replace("push", "pull")}, set()), ({affected.CI: ci.replace("valgrind", "z3")}, {"bench"}), ({"scripts/ci/apt.sh": "b"}, {"bench"})):
            with self.subTest(files):
                change = self.change(files)
                self.assertEqual({name for name, on in affected.jobs(change, set(), set()).items() if on}, wanted)

    def test_the_linter_checks_again_only_what_a_rule_reads(self):
        rules = "crates/sake-lint/src/rules.rs"
        self.commit({rules: "pub static RULES: [Rule; 1] = [\n    a::RULE,\n];\n"})
        self.assertEqual(affected.lint_changed(self.change({rules: "pub static RULES: [Rule; 1] = [\n    a::RULE,\n    b::RULE,\n];\n", "docs/a.md": "x"})), ["docs/a.md"])
        self.assertEqual(affected.lint_changed(self.change({rules: "pub static RULES: [Rule; 1] = [\n    a::RULE,\n    Rule { id: 1 },\n];\n"})), [rules])


class Names(unittest.TestCase):
    def test_mangled_names_are_read(self):
        for mangled, want in {
            "_RNvNtNtNtCs4JPU56Ijs1Z_4sake3win7shlwapi4path6rename": ("sake", ("win", "shlwapi", "path"), "rename"),
            "_RNvMs_NtCs4JPU56Ijs1Z_4sake3runNtB4_6Runner4step": ("sake", ("run",), "step"),
            "_RNCNvNtCs4JPU56Ijs1Z_4sake3run4step0B5_": ("sake", ("run",), "step"),
            "_RINvNtCs4JPU56Ijs1Z_4sake3run4eachjEB4_": ("sake", ("run",), "each"),
            "main": None,
            "_RNv": None,
        }.items():
            with self.subTest(mangled):
                self.assertEqual(affected.function_of(mangled), want)

    def test_a_module_is_found_in_its_file(self):
        sources = affected.Sources()
        self.assertEqual(sources.key("_RNvNtNtNtCs4JPU56Ijs1Z_4sake3win7shlwapi4path6rename"), "crates/sake/src/win/shlwapi/path.rs|rename")
        self.assertIsNone(sources.key("_RNvNtCs4JPU56Ijs1Z_4core3mem4swap"))

    def test_a_table_is_read_back(self):
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "maps/tests.json.gz"
            self.assertIsNone(affected.read_map(path))
            affected.write_map(path, TABLE, "x")
            self.assertEqual(affected.read_map(path), TABLE)


if __name__ == "__main__":
    unittest.main()
