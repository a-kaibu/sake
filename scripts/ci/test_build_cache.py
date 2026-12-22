"""scripts/ci/build_cache.py の自己試験。戻した途中結果より古く見えるのが、中身の変わらないファイルとディレクトリだけであることを確かめる。"""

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

    def old(self):
        return {path.relative_to(self.root).as_posix() for path in self.root.rglob("*")
                if ".git" not in path.parts and "target" not in path.parts and path.stat().st_mtime == build_cache.OLD}

    def test_without_a_kept_list_nothing_looks_old(self):
        self.assertIsNone(build_cache.fresh(self.root))
        self.assertEqual(self.old(), set())

    def test_only_unchanged_files_and_directories_look_old(self):
        build_cache.keep(self.root)
        (self.root / "d/gone.rs").unlink()
        self.write(**{"a/b/edited.rs": "2", "e/new.rs": "1"})
        self.assertEqual(build_cache.fresh(self.root), ["a/b/edited.rs", "d/gone.rs", "e/new.rs"])
        self.assertEqual(self.old(), {"a/same.rs", "c", "c/same.rs", "d/same.rs", "日本語 名.c"})


if __name__ == "__main__":
    unittest.main()
