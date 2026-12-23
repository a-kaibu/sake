"""scripts/ci/build_cache.py の自己試験。どのファイルとディレクトリの時刻も、今の中身を初めて見た run の時刻になることを確かめる。"""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

import build_cache


class Times(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        (self.root / "target").mkdir()
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        self.write(**{"a/same.rs": "1", "a/b/edited.rs": "1", "c/same.rs": "1", "d/gone.rs": "1", "d/same.rs": "1", "日本語 名.c": "1"})

    def write(self, **files):
        for path, text in files.items():
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            (self.root / path).write_text(text, encoding="utf-8")
        subprocess.run(["git", "add", "-A", ":!target"], cwd=self.root, check=True)

    def times(self):
        return {path.relative_to(self.root).as_posix(): int(path.stat().st_mtime) for path in [self.root, *self.root.rglob("*")]
                if ".git" not in path.parts and "target" not in path.parts}

    def changed(self):
        (self.root / "d/gone.rs").unlink()
        self.write(**{"a/b/edited.rs": "2", "e/new.rs": "1"})

    def test_without_a_kept_list_everything_is_new(self):
        self.assertIsNone(build_cache.fresh(self.root, 100))
        self.assertEqual(set(self.times().values()), {100})

    def test_only_changed_files_and_the_directories_above_them_are_new(self):
        build_cache.fresh(self.root, 100)
        self.changed()
        self.assertEqual(build_cache.fresh(self.root, 200), ["a/b/edited.rs", "d/gone.rs", "e/new.rs"])
        self.assertEqual({path for path, at in self.times().items() if at == 200}, {".", "a", "a/b", "a/b/edited.rs", "d", "e", "e/new.rs"})
        self.assertEqual({path for path, at in self.times().items() if at == 100}, {"a/same.rs", "c", "c/same.rs", "d/same.rs", "日本語 名.c"})

    def test_checkout_bytes_change_without_a_new_index_blob(self):
        path = self.root / "a/same.rs"
        self.write(**{".gitattributes": "*.rs text eol=crlf\n", "a/same.rs": "line\n"})
        # Model a checkout with CRLF and then another checkout with LF, while the
        # tracked blob is unchanged. Cargo sees the raw bytes via include_str!.
        path.write_bytes(b"line\r\n")
        blob = subprocess.run(["git", "ls-files", "-s", "a/same.rs"], cwd=self.root, check=True, capture_output=True).stdout
        build_cache.fresh(self.root, 100)
        path.write_bytes(b"line\n")
        self.assertEqual(subprocess.run(["git", "ls-files", "-s", "a/same.rs"], cwd=self.root, check=True, capture_output=True).stdout, blob)
        self.assertEqual(build_cache.fresh(self.root, 200), ["a/same.rs"])
        self.assertEqual(self.times()["a/same.rs"], 200)
        self.assertEqual(self.times()["c/same.rs"], 100)
        self.assertEqual(build_cache.fresh(self.root, 300), [])

    def test_legacy_index_only_hashes_invalidate_once(self):
        build_cache.fresh(self.root, 100)
        manifest = self.root / "target" / build_cache.LIST
        old = manifest.read_text(encoding="utf-8")
        manifest.write_text("".join(f"{at} {'0' * 40 if digest != '-' else '-'} {path}\n"
                                    for at, digest, path in (line.split(" ", 2) for line in old.splitlines())), encoding="utf-8")
        self.assertEqual(build_cache.fresh(self.root, 200), sorted(build_cache.tracked(self.root)))
        self.assertEqual(set(self.times().values()), {200})
        self.assertEqual(build_cache.fresh(self.root, 300), [])

    def test_a_change_stays_newer_than_what_was_built_before_it(self):
        # 二つ目の run が作らなかったもの (150 に作った) は、三つ目の run でも、二つ目で変わったソースより古い。
        build_cache.fresh(self.root, 100)
        self.changed()
        build_cache.fresh(self.root, 200)
        self.write(**{"c/same.rs": "2"})
        self.assertEqual(build_cache.fresh(self.root, 300), ["c/same.rs"])
        times = self.times()
        self.assertEqual((times["a/b/edited.rs"], times["d"], times["c/same.rs"], times["a/same.rs"]), (200, 200, 300, 100))

    def test_only_the_large_crate_gets_the_parallel_compiler(self):
        root = Path(build_cache.__file__).parents[2]
        wrapper = build_cache.settings(root, posix=True)["RUSTC_WRAPPER"]
        self.assertNotIn("RUSTC_WRAPPER", build_cache.settings(root, posix=False))
        # 配る設定で作るジョブには、作るものを変える設定を渡さない。
        self.assertEqual(build_cache.settings(root, shipped=True, posix=True), {"RUSTC_WRAPPER": wrapper})
        unit = ("--cfg", 'feature="unit"')
        for crate, given, wanted in (("sake", (), "-Zthreads=4 sake"), ("sake", unit, "--cfg feature=\"unit\" -Zthreads=4 -Zinline-mir=yes -Zmir-opt-level=2 --cfg test --cap-lints allow sake"),
                                     ("sake_cpu", (), " "), ("serde", unit, "--cfg feature=\"unit\" ")):
            with self.subTest(crate, given=given):
                # rustc の代わりに、渡された旗と RUSTC_BOOTSTRAP を書く。
                made = subprocess.run([wrapper, "bash", "-c", 'echo "${@:3} ${RUSTC_BOOTSTRAP:-}"', "rustc", "--crate-name", crate, *given], check=True, capture_output=True, text=True)
                self.assertEqual(made.stdout, f"{wanted}\n")

    def test_the_library_is_linted_once(self):
        wrapper = build_cache.settings(Path(build_cache.__file__).parents[2], posix=True)["RUSTC_WRAPPER"]
        tools = {name: self.root / name for name in ("clippy-driver", "rustc")}
        for name, tool in tools.items():
            tool.write_text(f'#!/usr/bin/env bash\necho "{name} $*"\n', encoding="utf-8")
            tool.chmod(0o755)
        library = ("--crate-name", "sake", "crates/sake/src/lib.rs", "--edition=2024")
        # ライブラリの形は、clippy の代わりに、続けて渡される rustc で検査する。
        for given, wanted in ((library, f"rustc {' '.join(library)} -Zthreads=4 -D warnings"),
                              ((*library, "--test", "-C"), f"clippy-driver {tools['rustc']} {' '.join(library)} --test -C -Zthreads=4"),
                              (("--crate-name", "sake", "crates/sake-cli/src/main.rs"), f"clippy-driver {tools['rustc']} --crate-name sake crates/sake-cli/src/main.rs -Zthreads=4"),
                              (("--crate-name", "sake_cpu", "x.rs"), f"clippy-driver {tools['rustc']} --crate-name sake_cpu x.rs")):
            with self.subTest(given):
                made = subprocess.run([wrapper, tools["clippy-driver"], tools["rustc"], *given], check=True, capture_output=True, text=True)
                self.assertEqual(made.stdout, f"{wanted}\n")

    def test_unchanged_sources_keep_every_time(self):
        build_cache.fresh(self.root, 100)
        self.assertEqual(build_cache.fresh(self.root, 200), [])
        self.assertEqual(set(self.times().values()), {100})


class Trimmed(unittest.TestCase):
    def test_only_the_executables_of_tests_are_removed(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            (root / "crates").mkdir()
            build = root / "target/debug/build/sake"
            files = {"1/fingerprint/test-integration-test-abort", "1/out/abort-1", "1/out/abort-1.d", "2/fingerprint/test-lib-sake", "2/out/sake-2.exe",
                     "3/fingerprint/lib-sake", "3/out/libsake-3.rlib", "4/fingerprint/run-build-script-build-script-build", "4/out/latest.txt"}
            for name in files:
                (build / name).parent.mkdir(parents=True, exist_ok=True)
                (build / name).write_text("12345", encoding="utf-8")
            self.assertEqual(build_cache.trim(root), 10)
            left = {path.relative_to(build).as_posix() for path in build.rglob("*") if path.is_file()}
            self.assertEqual(files - left, {"1/out/abort-1", "2/out/sake-2.exe"})

    def test_other_targets_are_kept_only_where_they_are_shipped(self):
        for host, wanted in ((False, {"wasm32-unknown-unknown", "release", "debug"}), (True, {"debug"})):
            with self.subTest(host=host), tempfile.TemporaryDirectory() as scratch:
                root = Path(scratch)
                (root / "crates").mkdir()
                for name in ("wasm32-unknown-unknown/release", "release", "debug"):
                    (root / "target" / name / "build/sake").mkdir(parents=True)
                    (root / "target" / name / "build/sake/made").write_text("12345", encoding="utf-8")
                self.assertEqual(build_cache.trim(root, host=host), 10 if host else 0)
                self.assertEqual({path.name for path in (root / "target").iterdir()}, wanted)

    def test_only_the_newest_copy_of_each_compilation_is_kept(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            debug = root / "target/debug"
            # crate の名前と、最後にソースの変わった時刻。
            for name, at in {"sake-cpu": 5, "sake-cli": 5, "sake-crt": 5, "sake-ssa": 5, "sake-gl": 5, "sake-jit": 45}.items():
                (root / "crates" / name).mkdir(parents=True)
                os.utime(root / "crates" / name, (at, at))
            library = {"features": "[]", "profile": 1, "declared_features": "[]", "target": 1, "rustc": 1, "deps": [], "local": []}

            def uses(at):
                return [0, "name", False, at]

            def compiled(at, unit, record, about, session=None):
                # 指紋の値はここでは時刻と同じ。依存の側は、下の桁から並べたバイトとして読んだ数を覚える。
                marks = debug / "build" / unit / "fingerprint"
                made = [(marks / f"{record}.json", json.dumps(about)), (marks / record, at.to_bytes(8, "little").hex()), (debug / "build" / unit / "out/made", "12345")]
                if session is not None:
                    made.append((debug / "incremental" / session / "s-1/dep-graph.bin", "1234567"))
                for path, text in made:
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_text(text, encoding="utf-8")
                    os.utime(path, (at, at))
                if session is not None:
                    os.utime(debug / "incremental" / session, (at, at))

            compiled(100, "sake-cpu/old", "lib-sake_cpu", library | {"deps": [uses(1)], "rustc": 2}, "sake_cpu-old")
            compiled(200, "sake-cpu/new", "lib-sake_cpu", library | {"deps": [uses(2)]}, "sake_cpu-new")
            # 最適化の段か lint の表を変える前に作ったものと、feature の一覧を変える前に作ったものは、もう使わない。
            compiled(80, "sake-cpu/linted", "lib-sake_cpu", library | {"profile": 2}, "sake_cpu-linted")
            compiled(81, "sake-cpu/declared", "lib-sake_cpu", library | {"declared_features": "[\"unit\"]", "target": 2}, "sake_cpu-declared")
            # feature の違うもの、試験として作ったもの、build.rs を走らせた結果は、どれも別のもの。
            compiled(90, "sake-cpu/unit", "lib-sake_cpu", library | {"features": "[\"unit\"]"}, "sake_cpu-unit")
            compiled(70, "sake-cpu/tests", "test-lib-sake_cpu", library, "sake_cpu-tests")
            compiled(60, "sake-cpu/run", "run-build-script-build-script-build", library)
            # 他の crate の同じ名前の binary。
            compiled(50, "sake-cli/link", "test-integration-test-link", library, "link-cli")
            compiled(40, "sake-crt/link", "test-integration-test-link", library, "link-crt")
            # 使う側によって依存だけが違う二つ。残すライブラリの使う方は残し、古い試験だけが使う方は消す。
            compiled(30, "sake-ssa/used", "lib-sake_ssa", library, "sake_ssa-used")
            compiled(20, "sake-ssa/left", "lib-sake_ssa", library, "sake_ssa-left")
            compiled(35, "sake-ssa/newest", "lib-sake_ssa", library, "sake_ssa-newest")
            compiled(39, "sake-cli/lib", "lib-sake_cli", library | {"deps": [uses(30)]}, "sake_cli-lib")
            compiled(38, "sake-cli/test", "test-lib-sake_cli", library | {"deps": [uses(20)]}, "sake_cli-test")
            # feature の違う写しのうち、最も新しいものよりずっと前に作ったものは、もう使わない作り方。残すライブラリが使うものは残す。
            hours = build_cache.RETIRED // 1_000_000_000
            compiled(1000 + hours, "sake-gl/now", "lib-sake_gl", library, "sake_gl-now")
            compiled(1001, "sake-gl/beside", "lib-sake_gl", library | {"features": "[\"unit\"]"}, "sake_gl-beside")
            compiled(1000, "sake-gl/retired", "lib-sake_gl", library | {"features": "[\"old\"]"}, "sake_gl-retired")
            compiled(998, "sake-gl/retired-tests", "test-lib-sake_gl", library, "sake_gl-retired_tests")
            compiled(999, "sake-gl/host", "lib-sake_gl", library | {"profile": 3}, "sake_gl-host")
            compiled(41, "sake-crt/lib", "lib-sake_crt", library | {"deps": [uses(999)]}, "sake_crt-lib")
            # 作った後にソースの変わったものは、残すライブラリが使っていても、作り直したものがあれば消す。作り直していなければ残す。
            compiled(44, "sake-jit/changed", "lib-sake_jit", library, "sake_jit-changed")
            compiled(46, "sake-jit/remade", "lib-sake_jit", library, "sake_jit-remade")
            compiled(43, "sake-jit/unmade", "lib-sake_jit", library | {"features": "[\"unit\"]"}, "sake_jit-unmade")
            compiled(47, "sake-crt/unit", "lib-sake_crt", library | {"features": "[\"unit\"]", "deps": [uses(44)]}, "sake_crt-unit")
            # 外の crate の写しは、どれも消さない。
            compiled(10, "syn/one", "lib-syn", library)
            compiled(11, "syn/two", "lib-syn", library)
            before = build_cache.size(debug)
            freed = build_cache.trim(root)
            self.assertEqual(before - freed, build_cache.size(debug))
            self.assertEqual({path.name for path in debug.glob("build/*/*")}, {"new", "unit", "tests", "run", "link", "used", "newest", "lib", "test", "one", "two", "now", "beside", "host", "remade", "unmade"})
            self.assertEqual(sorted(path.name for path in debug.glob("incremental/*")),
                             ["link-cli", "link-crt", "sake_cli-lib", "sake_cli-test", "sake_cpu-new", "sake_cpu-tests", "sake_cpu-unit", "sake_crt-lib", "sake_crt-unit", "sake_gl-beside", "sake_gl-host", "sake_gl-now", "sake_jit-remade", "sake_jit-unmade", "sake_ssa-newest", "sake_ssa-used"])


if __name__ == "__main__":
    unittest.main()
