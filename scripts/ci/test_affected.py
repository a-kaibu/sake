"""scripts/ci/affected.py の自己試験。小さなリポジトリを作って変え、関わる検査を選び落とさないことを確かめる。"""

from pathlib import Path
import re
import subprocess
import tempfile
from types import SimpleNamespace
import tomllib
import unittest
from unittest import mock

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

WORKSPACE = """[workspace]
resolver = "3"
members = ["crates/lint", "crates/sake"]

[workspace.dependencies]
sha2 = "1"

[profile.dev]
debug = 0

[profile.test.package.sake]
opt-level = 1
"""
LOCK = """version = 4

[[package]]
name = "sake"
version = "0.1.0"
dependencies = [
 "sha2",
]

[[package]]
name = "sha2"
version = "1.0.0"
source = "r"
checksum = "s"
dependencies = [
 "digest",
]
"""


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
                self.assertEqual(self.picked({path: "x = 1"}), set(TABLE))

    def test_a_test_added_by_the_change_runs(self):
        added = "sake::menu menu::draws_again"
        self.assertEqual(self.picked({"docs/tests.txt": TESTS + added + "\n"}), {added})

    def test_unmeasured_tests_run_beside_the_change_and_are_sampled_elsewhere(self):
        beside = {"sake win::menu::tests::later", "sake win::menu::proofs::tests::later"}
        far = {f"sake::guests later{at:03}::x" for at in range(100)}
        self.commit({"docs/tests.txt": TESTS + "".join(f"{row}\n" for row in sorted(beside | far))})
        self.assertEqual(self.picked({"README.md": "x"}), set())
        self.assertEqual(self.picked({"README.md": "y"}, {**TABLE, **dict.fromkeys(beside | far, set())}), set())
        chosen = self.picked({MENU: SOURCE + "\nfn more() {\n    1;\n}\n"})
        self.assertLessEqual(beside, chosen)
        self.assertEqual(len(chosen & far), affected.SAMPLE)

    def test_unmeasured_ones_of_crates_the_change_cannot_reach_do_not_run(self):
        crates = {"base": "", "far": "", "user": '[dependencies]\nbase = "1"\n', "built": '[build-dependencies]\nuser = "1"\n',
                  "there": '[target."cfg(windows)".dependencies]\nbase = "1"\n', "tested": '[dev-dependencies]\nuser = "1"\n', "over": '[dependencies]\ntested = "1"\n'}
        self.commit({f"crates/{name}/Cargo.toml": f'[package]\nname = "{name}"\n{uses}' for name, uses in crates.items()} | {"crates/base/src/lib.rs": "fn one() {}\n"})
        change = self.change({"crates/base/src/lib.rs": "fn one() { 1; }\n"})
        proofs = {f"{name} proofs::p" for name in crates}
        built = {f"{name} proofs::p" for name in ("base", "user", "built", "there")}
        self.assertEqual(affected.select_proofs(change, {}, proofs), built)
        # 試験は、その crate の dev-dependencies からも届く (その先の crate へは届かない)。
        self.assertEqual(affected.unmeasured(change, {}, proofs)[1] | affected.unmeasured(change, {}, proofs)[0], built | {"tested proofs::p"})
        # ゲストは多くの crate が埋め込む。
        change = self.change({"guest/alpha.c": "int main(void);\n"})
        self.assertEqual(affected.unmeasured(change, {}, proofs), (set(), proofs))

    def test_a_source_names_its_module(self):
        for path, name in ((LIB, "sake"), (MENU, "sake win::menu"), ("crates/sake/src/win/mod.rs", "sake win"), ("crates/sake-cli/src/main.rs", "sake-cli")):
            self.assertEqual(affected.module_of(path), name)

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

    def test_the_node_host_selects_the_node_tests(self):
        node = "sake-node::node node::alpha_on_node_matches_windows"
        # Wasm を動かす試験は、node.rs の他にもある (表の計測から外し、Node のホストの変更で全て走らせる)。
        others = {"sake-node::linux linux::runs", "sake-node::mac mac::runs"}
        listed = TESTS + "".join(f"{row}\n" for row in sorted(others))
        self.assertLessEqual({node, *others}, self.picked({"docs/tests.txt": listed, "node/run.mjs": "x"}))
        self.assertNotIn(node, self.picked({"crates/sake-cpu/src/lib.rs": "pub fn step() {\n    2;\n}\n"}))

    def test_without_a_table_or_with_another_toolchain_everything_runs(self):
        self.assertIsNone(affected.select_tests(self.change({"README.md": "x"}), None))
        self.assertIsNone(self.picked({"rust-toolchain.toml": "x"}))

    def test_a_setting_of_every_test_is_sampled_from_all(self):
        table = {f"sake::guests g{at:03}::x": {f"f{at}"} for at in range(100)}
        self.commit({"docs/tests.txt": TESTS + "".join(f"{row}\n" for row in table)})
        for path in ("Cargo.lock", ".config/nextest.toml", "scripts/ci/test.sh"):
            with self.subTest(path):
                self.assertEqual(len(self.picked({path: "x = 1"}, table) & set(table)), affected.SAMPLE)
        self.assertEqual(self.picked({"scripts/ci/affected.py": "x"}), set())

    def test_settings_that_only_add_do_not_select_everything(self):
        self.commit({"Cargo.toml": WORKSPACE, "Cargo.lock": LOCK})
        more = {"Cargo.toml": WORKSPACE.replace('"crates/sake"]', '"crates/sake", "crates/more"]').replace("[profile", 'md-5 = "1"\n\n[profile.test.package.more]\nopt-level = 2\n\n[profile', 1),
                "Cargo.lock": LOCK.replace(' "sha2",\n]', ' "md-5",\n "sha2",\n]') + '\n[[package]]\nname = "md-5"\nversion = "1.0.0"\nsource = "r"\n'}
        self.assertEqual(self.picked(more), set())
        for path, old, new in (("Cargo.toml", 'sha2 = "1"', 'sha2 = "2"'), ("Cargo.toml", "opt-level = 1", "opt-level = 3"), ("Cargo.toml", '"crates/sake", ', ""),
                               ("Cargo.toml", 'resolver = "3"', 'resolver = "2"'), ("Cargo.toml", 'debug = 0', 'debug = 1'), ("Cargo.toml", 'sha2 = "1"\n', ""),
                               ("Cargo.lock", 'version = "1.0.0"\nsource = "r"\nchecksum', 'version = "1.0.1"\nsource = "r"\nchecksum'), ("Cargo.lock", ' "digest",\n', ' "digest",\n "more",\n'), ("Cargo.lock", ' "sha2",\n', "")):
            with self.subTest(path=path, new=new):
                text = more[path]
                self.assertIn(old, text)
                self.assertEqual(self.picked({path: text.replace(old, new, 1)}), set(TABLE))
                self.git("reset", "-q", "--hard", "HEAD^")

    def test_a_function_many_tests_reach_is_sampled_from_narrow_to_wide(self):
        table = {f"sake::guests g{at:03}::x": {DRAW, *(f"f{more}" for more in range(at))} for at in range(200)}
        chosen = affected.sample([set(table), {"sake::guests g007::x"}], table)
        self.assertEqual(len(chosen), affected.SAMPLE)
        self.assertIn("sake::guests g007::x", chosen)
        self.assertTrue(min(chosen) < "sake::guests g010" and max(chosen) > "sake::guests g150")

    def test_a_wide_group_is_sampled_from_the_binaries_already_built(self):
        wide = {f"sake::{binary} t{at:03}": {DRAW} for binary in ("gdi", "trace") for at in range(50)}
        narrow = {"sake::trace own"}
        self.assertEqual({row.partition(" ")[0] for row in affected.sample([set(wide), narrow], wide)}, {"sake::trace"})
        few = {f"sake::gdi t{at:03}" for at in range(50)} | {"sake::trace t000"}
        self.assertEqual(len(affected.sample([few, narrow], wide) - narrow), affected.SAMPLE)

    def test_the_arguments_name_each_selected_test(self):
        out = self.root / "chosen"
        affected.write_tests(self.change({MENU: SOURCE + "/// ```\n"}), {DRAWS, PICKS}, out)
        read = lambda: {path.name: path.read_text(encoding="utf-8").splitlines() for path in out.iterdir()}
        shared = ["--features=sake-unit/linked", "--package=sake-mpeg1", "--package=sake-unit"]
        # sake の単体試験は sake-unit が走らせ、sake の `--lib` は作らない。
        self.assertEqual(read(), {"tests.txt": [DRAWS, PICKS], "documented": ["--package=sake", "--features=sake/unit"], "lib.packages": [], "lib.filters": [],
                                  "test.packages": sorted([*shared, "--package=sake", "--test=menu", "--test=unit"]), "test.filters": [
            "--filterset=binary_id(=sake-unit::unit) and (test(=win::menu::tests::draws))", "--filterset=binary_id(=sake::menu) and (test(=menu::picks))"]})
        affected.write_tests(affected.Change("HEAD", self.root), {"sake-cli::bin/sake linux::input::tests::waits", "sake-cpu alu::tests::adds"}, out)
        self.assertEqual(read()["test.packages"], sorted([*shared, "--bin=sake", "--package=sake-cli"]))
        self.assertEqual(read()["lib.packages"], sorted([*shared, "--lib", "--package=sake-cpu"]))
        self.assertEqual(read()["lib.filters"], ["--filterset=binary_id(=sake-cpu) and (test(=alu::tests::adds))"])
        affected.write_tests(affected.Change("HEAD", self.root), None, out)
        self.assertEqual({name: lines for name, lines in read().items() if "." in name and name != "tests.txt"},
                         {"lib.packages": [], "lib.filters": [], "test.packages": ["--exclude=sake-lint", "--workspace"], "test.filters": []})
        self.assertEqual((out / "tests.txt").read_text(encoding="utf-8"), "".join(sorted(TESTS.splitlines(True))))

    def test_a_long_choice_is_split_into_arguments_linux_accepts(self):
        self.assertEqual(affected.joined(["aa", "bb", "cc", "dddddddddd"], 8), ["aa or bb", "cc", "dddddddddd"])
        chosen = {f"sake::guests {'g' * 60}{at:04}::x" for at in range(4000)}
        affected.write_tests(affected.Change("HEAD", self.root), chosen, self.root / "chosen")
        filters = (self.root / "chosen/test.filters").read_text(encoding="utf-8").splitlines()
        self.assertGreater(len(filters), 1)
        self.assertLess(max(len(line.encode()) for line in filters), 128 * 1024)
        self.assertEqual({f"sake::guests {name}" for line in filters for name in re.findall(r"test\(=([^)]+)\)", line)}, chosen)

    def test_the_shares_cover_every_test_once_and_the_first_runs_the_doctests(self):
        out = self.root / "chosen"
        rows, docs = [], []
        for share in ("0/2", "1/2"):
            affected.write_tests(affected.Change("HEAD", self.root), None, out, share)
            rows.append((out / "tests.txt").read_text(encoding="utf-8").splitlines())
            docs.append((out / "documented").read_text(encoding="utf-8").splitlines())
            # 一つの組は、その組の試験だけを名前で選ぶ。
            self.assertTrue(all(f"test(={row.partition(' ')[2]})" in "".join((out / f"{group}.filters").read_text(encoding="utf-8") for group in ("lib", "test")) for row in rows[-1]))
        self.assertTrue(all(rows))
        self.assertEqual(sorted(rows[0] + rows[1]), sorted(TESTS.splitlines()))
        self.assertEqual(docs, [["--exclude=sake-lint", "--workspace"], []])


class Others(Case):
    def test_windows_runs_the_changed_guests_and_the_host_only_when_it_changed(self):
        self.assertEqual(affected.native_guests(self.change({"guest/beta.c": "x"})), ({"beta"}, set()))
        self.assertEqual(affected.native_guests(self.change({"guest/user.h": "x"})), ({"alpha"}, set()))
        self.assertEqual(affected.native_guests(self.change({MENU: "x"})), (set(), set()))
        self.assertEqual(affected.native_guests(self.change({"crates/sake-host-native/src/lib.rs": "x"})), (set(), {"alpha", "beta"}))
        self.assertEqual(affected.native_guests(self.change({"scripts/ci/windows.sh": "x"})), ({"alpha", "beta"}, set()))
        self.assertEqual(affected.native_guests(self.change({"scripts/ci/sake-windows.sh": "x"})), (set(), {"alpha", "beta"}))
        self.assertEqual(affected.native_guests(self.change({"scripts/ci/windows-guests.sh": "x"})), ({"alpha", "beta"}, {"alpha", "beta"}))
        self.assertEqual(affected.native_guests(self.change({"crates/sake-cli/src/main.rs": "x"})), (set(), set()))
        self.assertEqual(affected.native_guests(self.change({"Cargo.toml": "x = 1"})), (set(), set()))
        self.assertEqual(affected.native_guests(self.change({"rust-toolchain.toml": "x"})), (None, None))
        self.assertEqual(affected.native_guests(self.change({".gitattributes": "x"})), (None, None))
        with mock.patch.object(affected, "SLOW", frozenset({"alpha"})):
            # 時間のかかるゲストは標本に入れず、変えたときは動かす。
            self.assertEqual(affected.native_guests(self.change({"scripts/ci/windows.sh": "slow"})), ({"beta"}, set()))
            self.assertEqual(affected.native_guests(self.change({"guest/alpha.c": "slow"})), ({"alpha"}, set()))

    def test_every_slow_guest_is_still_listed(self):
        listed = tomllib.loads((affected.ROOT / affected.GUESTS).read_text(encoding="utf-8"))["guest"]
        self.assertLessEqual(affected.SLOW, {row["name"] for row in listed})

    def test_a_long_list_is_picked_evenly(self):
        self.assertEqual(affected.spread(["a", "b", "c", "d"], 2), {"a", "c"})
        self.assertEqual(affected.spread(["a"], 2), {"a"})
        self.assertEqual(affected.spread([]), set())

    def test_proofs_that_reach_the_change_and_proofs_beside_it_run(self):
        table = {"sake a": {DRAW}, "sake b": {PICK}}
        far = {f"sake win::other::proofs::p{at:03}" for at in range(100)}
        beside = "sake win::menu::proofs::c"
        change = self.change({MENU: SOURCE.replace("x + LIMIT", "x - LIMIT")})
        chosen = affected.select_proofs(change, table, ["sake a", "sake b", beside, *far])
        self.assertEqual(chosen - far, {"sake a", beside})
        self.assertEqual(len(chosen & far), affected.SAMPLE)
        self.assertIsNone(affected.select_proofs(change, None, ["sake a"]))
        self.assertEqual(affected.select_proofs(self.change({"Cargo.lock": "x = 1"}), table, ["sake a", "sake b"]), {"sake a", "sake b"})
        self.assertIsNone(affected.select_proofs(self.change({"rust-toolchain.toml": "x"}), table, ["sake a"]))

    def test_proofs_many_reach_are_sampled_and_new_ones_always_run(self):
        table = {f"sake p{at:03}": {DRAW} for at in range(100)}
        self.commit({"docs/proofs.tsv": "a\t1\tx\n"})
        change = self.change({MENU: SOURCE.replace("x + LIMIT", "x - LIMIT"), "docs/proofs.tsv": "a\t1\tx\nnew\t1\ty\n"})
        chosen = affected.select_proofs(change, table, [*table, "sake far::proofs::new"])
        self.assertIn("sake far::proofs::new", chosen)
        self.assertEqual(len(chosen & set(table)), affected.SAMPLE)

    def test_flux_checks_the_changed_sources(self):
        self.assertEqual(affected.flux_files(self.change({MENU: "x", "crates/sake/tests/menu.rs": "y", "crates/sake/src/proofs.rs": "z"})), [MENU])
        self.assertEqual(affected.flux_files(self.change({"crates/sake/build/fold.rs": "x", "crates/sake/build.rs": "y"})), ["crates/sake/build.rs", "crates/sake/build/fold.rs"])
        self.assertEqual(affected.flux_files(self.change({"README.md": "x"})), [])
        for script in ("scripts/ci/flux.sh", "scripts/ci/flux-tool.sh"):
            self.assertIsNone(affected.flux_files(self.change({script: "x"})))

    def test_flux_runs_only_for_the_crates_with_changed_sources(self):
        enabled = "[package]\nname = \"x\"\n[package.metadata.flux]\nenabled = true\n"
        self.commit({"crates/sake/Cargo.toml": enabled, "crates/sake-ssa/Cargo.toml": enabled, "crates/sake-bench/Cargo.toml": "[package]\nname = \"x\"\n"})
        for files, wanted in ((["crates/sake-ssa/src/pass.rs"], ["sake-ssa"]), ([MENU, "crates/sake/build.rs", "crates/sake-ssa/src/pass.rs"], ["sake", "sake-ssa"]),
                              (["crates/sake-bench/src/new.rs"], []), (["README.md"], [])):
            with self.subTest(files):
                change = self.change(dict.fromkeys(files, f"// {files}"))
                self.assertEqual(affected.flux_packages(change, affected.flux_files(change)), wanted)

    def test_flux_trusts_exactly_the_sources_it_does_not_check(self):
        change = self.change({MENU: "x"})
        flags = affected.flux_flags(change, affected.flux_files(change))
        self.assertEqual(flags, [f"-Finclude=glob:{MENU}", "-Finclude-trusted=glob:crates/sake/src/lib.rs", "-Finclude-trusted=glob:crates/sake/tests/**",
                                 "-Finclude-trusted=glob:crates/sake-bench/**", "-Finclude-trusted=glob:crates/sake-cpu/**", "-Finclude-trusted=glob:crates/sake-guestmem/**"])

    def test_flux_checks_everything_when_the_flags_do_not_fit(self):
        self.commit({"crates/sake/Cargo.toml": "[package]\nname = \"x\"\n[package.metadata.flux]\nenabled = true\n"})
        few = self.change({MENU: "x"})
        self.assertEqual(affected.flux_choice(few), "\n".join(["sake", " ".join(affected.flux_flags(few, [MENU]))]))
        self.assertEqual(affected.flux_choice(self.change({f"crates/sake/src/{'long' * 20}{n}.rs": "x" for n in range(1300)})), "ALL")

    def test_flux_checks_only_the_tables_whose_generator_changed(self):
        script, fold, emit = "crates/sake/build.rs", "crates/sake/build/fold.rs", "crates/sake/build/emit.rs"
        source = """#[path = "build/fold.rs"]
mod fold;

fn emit(out: &Path, name: &str) {
    write(out.join(name));
}

fn sorted(out: &Path) {
    let table = sort();
    write(out.join("sort_table.rs"), &table);
    write(out.join("rank_table.rs"), rank());
}

fn main() {
    let table = fold::generate();
    write(out.join("fold_table.rs"), &table);
    emit(&out, "menu_table.rs");
    sorted(&out);
    files.push("build.rs");
}
"""
        before = {script: source, fold: "use crate::emit::Lines;\n", emit: "x\n", "crates/sake-cpu/build.rs": 'fn main() {\n    write(out.join("list.rs"));\n}\n', MENU: SOURCE}
        self.commit(before)
        for files, tables in (
                ({MENU: "x"}, set()), ({"crates/sake/src/build.rs": "x"}, set()),
                ({fold: "y\n"}, {"fold_table.rs"}), ({"crates/sake/build/fold/wide.rs": "y\n"}, {"fold_table.rs"}),
                # fold が使うモジュール。
                ({emit: "y\n"}, {"fold_table.rs"}),
                ({script: source.replace("sort()", "sort(1)")}, {"sort_table.rs"}), ({script: source.replace("rank()", "rank(1)")}, {"rank_table.rs"}),
                ({script: source.replace("fold::generate()", "fold::generate(1)")}, {"fold_table.rs"}),
                ({script: source.replace("sorted(&out)", "sorted(&out, 1)")}, {"sort_table.rs", "rank_table.rs"}),
                # 全ての表の書き方を持つ関数は、呼ぶ行の表。
                ({script: source.replace("out.join(name)", "out.join(&name)")}, {"menu_table.rs"}),
                ({script: source.replace("mod fold;", "pub mod fold;")}, set()),
                ({"crates/sake-cpu/build.rs": 'fn main() {\n    write(out.join("list.rs"), 1);\n}\n'}, {"list.rs"})):
            with self.subTest(files):
                change = self.change(files)
                self.assertEqual(affected.generated(change), tables)
                flags = affected.flux_flags(change, affected.flux_files(change))
                self.assertEqual({flag for flag in flags if "target/" in flag}, {f"-Finclude=glob:target/**/{name}" for name in tables})
            self.commit({path: before.get(path) for path in files})

    def test_flux_shared_generator_value_selects_each_output(self):
        script = "crates/sake/build.rs"
        source = ('fn main() {\n    let shared = parse(1);\n'
                  '    write(out.join("first_table.rs"), &shared);\n'
                  '    write(out.join("second_table.rs"), &shared);\n}\n')
        self.commit({script: source})
        change = self.change({script: source.replace("parse(1)", "parse(2)")})
        self.assertEqual(affected.generated(change), {"first_table.rs", "second_table.rs"})

    def test_flux_follows_dependencies_in_each_nested_module(self):
        script = "crates/sake/build.rs"
        emit = "crates/sake/build/emit.rs"
        self.commit({script: 'fn main() {\n    let shared = fold::generate();\n'
                             '    write(out.join("first_table.rs"), &shared);\n}\n',
                     "crates/sake/build/fold/a.rs": "fn make() { emit::write(); }\n",
                     "crates/sake/build/fold/z.rs": "fn other() {}\n",
                     emit: "fn write() {}\n"})
        self.assertEqual(affected.generated(self.change({emit: "fn write() { update(); }\n"})), {"first_table.rs"})

    def test_flux_always_gets_a_set_of_sources(self):
        # -Finclude が一つも無いと、Flux は全てを検査する。
        change = self.change({"README.md": "x"})
        self.assertEqual([flag for flag in affected.flux_flags(change, affected.flux_files(change)) if flag.startswith("-Finclude=")], ["-Finclude=glob:target/none"])

    def test_every_generated_table_of_the_repository_has_a_generator(self):
        root = affected.ROOT
        script = "crates/sake/build.rs"
        used = {name for path in (root / "crates/sake/src").glob("**/*.rs") for name in re.findall(r'"OUT_DIR"\), "/(\w+\.rs)"', path.read_text(encoding="utf-8"))}
        change = SimpleNamespace(root=root, files=[script], hunks={script: [(0, 0, 1, len((root / script).read_text(encoding="utf-8").splitlines()))]}, new=lambda path: (root / path).read_text(encoding="utf-8"))
        self.assertEqual(affected.generated(change), used)
        modules = {path.relative_to(root).as_posix() for path in (root / "crates/sake/build").glob("*.rs")}
        for path in modules:
            with self.subTest(path):
                self.assertTrue(affected.generated(SimpleNamespace(root=root, files=[path], hunks={}, new=change.new)))

    def test_every_job_has_an_answer(self):
        names = set(affected.jobs(None, None, None))
        for files, wanted in (({"README.md": "x"}, set()), ({MENU: "x"}, {"test", "kani", "flux", "wasm"}),
                              ({"crates/sake-cpu/src/lib.rs": "x"}, {"oracle", "oracle-cpu", "kani", "flux", "wasm"}), ({"crates/sake-x64/src/new.rs": "x"}, {"oracle", "oracle-cpu", "flux", "wasm"}),
                              ({"crates/sake-win64/src/types/win32.tsv": "x"}, {"oracle", "oracle-types", "wasm"}), ({"checks/sst/build.sh": "x"}, {"oracle", "oracle-cpu"}), ({"checks/sail-x86/a.py": "x"}, set()),
                              ({"crates/sake-new/build.rs": "x"}, {"flux", "wasm"}), ({"crates/sake-lint/src/new.rs": "x"}, set()), ({"crates/sake/tests/menu.rs": "x"}, {"test"}), ({"Cargo.toml": "y"}, {"bench", "test", "kani", "wasm", "shipped"}), ({"rust-toolchain.toml": "x"}, {"bench", "test", "windows", "sake-windows", "oracle", "oracle-cpu", "oracle-types", "kani", "flux", "wasm", "shipped"}),
                              ({"docs/api-evidence.toml": "y"}, set()), ({"docs/trial-bench/a.tsv": "x"}, {"trials"}), ({"scripts/ci/trial_bench.py": "x"}, {"trials"}), ({"docs/trials.tsv": "x"}, {"trials", "cross", "stages"}), ({"docs/trial-scenes/ab/plan.txt": "x"}, {"stages"}), ({"docs/trial-stages.tsv": "x"}, {"stages"}), ({"docs/bench.json": "x"}, {"bench"}),
                              ({".cargo/mutants.toml": "x"}, set()),
                              ({"crates/sake-linux/tests/arm64.rs": "x"}, {"arm64"}), ({"guest/linux/cat.c": "x"}, {"arm64"}),
                              ({"guest/alpha.c": "x"}, {"test", "windows"}), ({"crates/sake-host-native/src/lib.rs": "x"}, {"sake-windows", "flux"})):
            with self.subTest(files):
                change = self.change(files)
                table = {"sake a": {DRAW}, "sake b": {"crates/sake-cpu/src/lib.rs|step"}}
                found = affected.jobs(change, affected.select_tests(change, TABLE), affected.select_proofs(change, table, list(table)))
                self.assertEqual(set(found), names)
                self.assertEqual({name for name, on in found.items() if on}, wanted)

    def test_trial_baseline_and_input_changes_enable_relevant_measurement(self):
        for path, required in (
            ("docs/trial-bench/0b719b12ff7d.tsv", {"trials"}),
            ("docs/trial-input/4907994dedc9.txt", {"trials", "cross"}),
            ("docs/kikizake.rev", {"kikizake"}),
        ):
            with self.subTest(path):
                found = affected.jobs(self.change({path: "x"}), set(), set())
                self.assertEqual({name for name, on in found.items() if on}, required)

    def test_a_pull_request_runs_only_the_trials_it_changes(self):
        rows = "# 体験版\naa11\t932\t100\nbb22\t932\t100\n"
        self.commit({"docs/trials.tsv": rows, "docs/trial-bench/cc33.tsv": "x\n"})
        for files, wanted in (({"docs/trial-bench/aa11.tsv": "x"}, {"aa11"}), ({"docs/trial-input/bb22.txt": "x"}, {"bb22"}),
                              ({"docs/trials.tsv": rows.replace("bb22\t932\t100", "bb22\t932\t200")}, {"bb22"}), ({"docs/trials.tsv": rows.replace("体験版", "一覧").replace("bb22\t932\t100", "bb22\t932\t200")}, {"SAMPLE"}),
                              ({"scripts/ci/trial_bench.py": "y"}, {"SAMPLE"}), ({"scripts/ci/trials.sh": "y", "docs/trial-bench/bb22.tsv": "y"}, {"SAMPLE", "bb22"}),
                              ({"docs/trial-bench/cc33.tsv": None}, set()), ({"scripts/ci/kikizake.py": "y"}, set()), ({"docs/kikizake.rev": "y"}, set()),
                              ({affected.CI: "name: CI\njobs:\n  trials:\n    name: trials\n"}, {"SAMPLE"})):
            with self.subTest(files):
                self.assertEqual(affected.trials(self.change(files)), wanted)

    def test_a_pull_request_judges_only_the_title_screens_it_changes(self):
        ledger = "# 段\naa11\tnone\nbb22\tnone\n"
        self.commit({"docs/trial-stages.tsv": ledger})
        for files, wanted in (({"docs/trial-scenes/aa11/plan.txt": "x"}, {"aa11"}), ({"docs/trial-stages.tsv": ledger.replace("bb22\tnone", "bb22\ttitle")}, {"bb22"}),
                              ({"scripts/ci/trial_stages.py": "y"}, {"SAMPLE"}), ({"node/stage.mjs": "y"}, {"SAMPLE"}), ({"docs/trial-bench/aa11.tsv": "y"}, set()), ({"scripts/ci/trial_bench.py": "y"}, set())):
            with self.subTest(files):
                self.assertEqual(affected.stages(self.change(files)), wanted)

    def test_wasm_build_includes_linux_personality(self):
        for path in ("crates/sake-linux/src/lib.rs", "crates/sake-linux/Cargo.toml"):
            with self.subTest(path):
                change = self.change({path: "x"})
                found = affected.jobs(change, set(), set())
                self.assertTrue(found["wasm"])
                self.assertTrue(found["arm64"])

    def test_only_a_change_of_how_it_is_built_builds_the_shipped_wasm(self):
        self.commit({affected.CI: "on: push\n\njobs:\n  wasm:\n    steps:\n      - run: a\n"})
        for files, wanted in (({"crates/sake-linux/src/lib.rs": "x"}, False), ({"Cargo.toml": "x"}, True), ({".cargo/config.toml": "x"}, True),
                              ({affected.CI: "on: push\n\njobs:\n  wasm:\n    steps:\n      - run: b\n"}, True)):
            with self.subTest(files):
                self.assertEqual(affected.jobs(self.change(files), set(), set())["shipped"], wanted)

    def test_a_job_whose_steps_or_scripts_changed_runs(self):
        steps = "jobs:\n  bench:\n    steps:\n      - run: scripts/ci/apt.sh valgrind\n\n  oracle:\n    steps:\n      - run: scripts/ci/oracle.sh\n\n  flux:\n    steps:\n      - run: scripts/ci/flux.sh\n"
        ci = "on: push\n\n" + steps
        self.commit({affected.CI: ci, "scripts/ci/apt.sh": "a"})
        for files, wanted in (({affected.CI: ci.replace("push", "pull")}, set()), ({affected.CI: ci.replace("valgrind", "z3")}, {"bench"}), ({affected.CI: ci.replace("valgrind", "z3").replace("oracle.sh", "oracle.sh new")}, {"oracle", *affected.ORACLES}), ({"scripts/ci/apt.sh": "b"}, {"bench"})):
            with self.subTest(files):
                change = self.change(files)
                self.assertEqual({name for name, on in affected.jobs(change, set(), set()).items() if on}, wanted)

    def test_a_table_of_a_large_test_file_is_sampled(self):
        many = [f"sake::menu case{at:03}" for at in range(100)]
        source = "".join(f"#[test]\nfn case{at:03}() {{\n    one({at});\n}}\n\n" for at in range(100))
        self.commit({"crates/sake/tests/menu.rs": "const TABLE: u32 = 1;\n\n" + source, "docs/tests.txt": "".join(f"{row}\n" for row in many)})
        table = {row: {DRAW} for row in many}
        change = self.change({"crates/sake/tests/menu.rs": "const TABLE: u32 = 2;\n\n" + source.replace("one(7)", "one(8)")})
        chosen = affected.select_tests(change, table)
        self.assertIn(many[7], chosen)
        self.assertEqual(len(chosen), affected.SAMPLE)

    def test_the_linter_checks_again_only_what_a_rule_reads(self):
        rules = "crates/sake-lint/src/rules.rs"
        self.commit({rules: "pub static RULES: [Rule; 1] = [\n    a::RULE,\n];\n"})
        self.assertEqual(affected.lint_changed(self.change({rules: "pub static RULES: [Rule; 1] = [\n    a::RULE,\n    b::RULE, c::ONE, c::TWO,\n];\n", "docs/a.md": "x"})), ["docs/a.md"])
        self.assertEqual(affected.lint_changed(self.change({rules: "pub static RULES: [Rule; 1] = [\n    a::RULE,\n    helper(),\n];\n"})), [rules])
        # 一つのファイルに並べた規則は、変えた規則だけ。
        table = "pub static RULES: [Rule; 2] = [\n    Rule {\n        id: \"a\", kind: X,\n        check: a,\n    },\n    Rule {\n        id: \"b\",\n        check: b,\n    },\n];\n\nfn shared() {\n    1;\n}\n"
        self.commit({rules: table})
        self.assertEqual(affected.lint_changed(self.change({rules: (edited := table.replace("check: b", "check: c"))})), ["rule:b"])
        self.assertEqual(affected.lint_changed(self.change({rules: edited.replace("    1;", "    2;")})), [rules])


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
