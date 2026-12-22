#!/usr/bin/env python3
"""scripts/ci/trial_install.py の試験: 台帳のファイルだけが残り、欠けていれば何も消さずに落ち、行が無ければ触れない。"""

import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import trial_install  # noqa: E402

FILES = ["game/Game.exe", "game/data.arc", "game/Setup.exe", "game/marker", "readme.txt", "manual/index.html"]


class TrialInstallTest(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.work = os.path.join(self.scratch.name, "work")
        self.ledger = os.path.join(self.scratch.name, "installs.tsv")
        for name in FILES:
            path = os.path.join(self.work, name)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8") as file:
                file.write(name)

    def tearDown(self):
        self.scratch.cleanup()

    def write_ledger(self, text):
        with open(self.ledger, "w", encoding="utf-8") as file:
            file.write("# sha256\tfile\n" + text)

    def left(self):
        found = [os.path.relpath(os.path.join(directory, name), self.work) for directory, _, names in os.walk(self.work) for name in names]
        return sorted(found)

    def test_only_the_installed_files_are_left(self):
        self.write_ledger("abc\tgame/Game.exe\nabc\tgame/data.arc\nother\treadme.txt\n")
        self.assertEqual(trial_install.main([self.ledger, "abc", self.work]), 0)
        self.assertEqual(self.left(), ["game/Game.exe", "game/data.arc"])
        self.assertEqual(os.listdir(self.work), ["game"])

    def test_a_missing_file_fails_and_deletes_nothing(self):
        self.write_ledger("abc\tgame/Game.exe\nabc\tgame/voice.arc\n")
        with self.assertRaises(ValueError):
            trial_install.main([self.ledger, "abc", self.work])
        self.assertEqual(self.left(), sorted(FILES))

    def test_an_unlisted_trial_is_left_alone(self):
        self.write_ledger("other\treadme.txt\n")
        self.assertEqual(trial_install.main([self.ledger, "abc", self.work]), 0)
        self.assertEqual(self.left(), sorted(FILES))

    def test_malformed_rows_are_refused(self):
        for row in ["abc\n", "abc\t\n", "abc\ta\tb\n", "abc\t/etc/passwd\n", "abc\t../out\n", "abc\ta\nabc\ta\n"]:
            self.write_ledger(row)
            with self.assertRaises(ValueError, msg=row):
                trial_install.read_installs(self.ledger)


if __name__ == "__main__":
    unittest.main(verbosity=1)
