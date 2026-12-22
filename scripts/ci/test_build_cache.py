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
        for crate, given, wanted in (("sake", (), "-Zthreads=4 sake"), ("sake", unit, "--cfg feature=\"unit\" -Zthreads=4 --cfg test --cap-lints allow sake"),
                                     ("sake_cpu", (), " "), ("serde", unit, "--cfg feature=\"unit\" ")):
            with self.subTest(crate, given=given):
                # rustc の代わりに、渡された旗と RUSTC_BOOTSTRAP を書く。
                made = subprocess.run([wrapper, "bash", "-c", 'echo "${@:3} ${RUSTC_BOOTSTRAP:-}"', "rustc", "--crate-name", crate, *given], check=True, capture_output=True, text=True)
                self.assertEqual(made.stdout, f"{wanted}\n")

    def test_unchanged_sources_keep_every_time(self):
        build_cache.fresh(self.root, 100)
        self.assertEqual(build_cache.fresh(self.root, 200), [])
        self.assertEqual(set(self.times().values()), {100})


class Trimmed(unittest.TestCase):
    def test_only_the_executables_of_tests_are_removed(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            build = root / "target/debug/build/sake"
            files = {"1/fingerprint/test-integration-test-abort", "1/out/abort-1", "1/out/abort-1.d", "2/fingerprint/test-lib-sake", "2/out/sake-2.exe",
                     "3/fingerprint/lib-sake", "3/out/libsake-3.rlib", "4/fingerprint/run-build-script-build-script-build", "4/out/latest.txt"}
            for name in files:
                (build / name).parent.mkdir(parents=True, exist_ok=True)
                (build / name).write_text("12345", encoding="utf-8")
            self.assertEqual(build_cache.trim(root), 10)
            left = {path.relative_to(build).as_posix() for path in build.rglob("*") if path.is_file()}
            self.assertEqual(files - left, {"1/out/abort-1", "2/out/sake-2.exe"})

    def test_only_the_newest_copy_of_each_compilation_is_kept(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            debug = root / "target/debug"
            library = {"features": "[]", "profile": 1, "rustc": 1, "deps": [], "local": []}

            def compiled(at, unit, record, about, session=None):
                made = [(debug / "build" / unit / "fingerprint" / f"{record}.json", json.dumps(about)), (debug / "build" / unit / "out/made", "12345")]
                if session is not None:
                    made.append((debug / "incremental" / session / "s-1/dep-graph.bin", "1234567"))
                for path, text in made:
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_text(text, encoding="utf-8")
                    os.utime(path, (at, at))
                if session is not None:
                    os.utime(debug / "incremental" / session, (at, at))

            compiled(100, "sake-cpu/old", "lib-sake_cpu", library | {"deps": [1], "rustc": 2}, "sake_cpu-old")
            compiled(200, "sake-cpu/new", "lib-sake_cpu", library | {"deps": [2]}, "sake_cpu-new")
            # feature か設定の違うもの、試験として作ったもの、build.rs を走らせた結果は、どれも別のもの。
            compiled(90, "sake-cpu/unit", "lib-sake_cpu", library | {"features": "[\"unit\"]"}, "sake_cpu-unit")
            compiled(80, "sake-cpu/fast", "lib-sake_cpu", library | {"profile": 2}, "sake_cpu-fast")
            compiled(70, "sake-cpu/tests", "test-lib-sake_cpu", library, "sake_cpu-tests")
            compiled(60, "sake-cpu/run", "run-build-script-build-script-build", library)
            # 他の crate の同じ名前の binary。
            compiled(50, "sake-cli/link", "test-integration-test-link", library, "link-cli")
            compiled(40, "sake-crt/link", "test-integration-test-link", library, "link-crt")
            before = build_cache.size(debug)
            freed = build_cache.trim(root)
            self.assertEqual(before - freed, build_cache.size(debug))
            self.assertEqual({path.name for path in debug.glob("build/*/*")}, {"new", "unit", "fast", "tests", "run", "link"})
            self.assertEqual(sorted(path.name for path in debug.glob("incremental/*")),
                             ["link-cli", "link-crt", "sake_cpu-fast", "sake_cpu-new", "sake_cpu-tests", "sake_cpu-unit"])


if __name__ == "__main__":
    unittest.main()
