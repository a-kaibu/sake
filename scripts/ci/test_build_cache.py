"""scripts/ci/build_cache.py の自己試験。どのファイルとディレクトリの時刻も、今の中身を初めて見た run の時刻になることを確かめる。"""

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

    def test_unchanged_sources_keep_every_time(self):
        build_cache.fresh(self.root, 100)
        self.assertEqual(build_cache.fresh(self.root, 200), [])
        self.assertEqual(set(self.times().values()), {100})


if __name__ == "__main__":
    unittest.main()
