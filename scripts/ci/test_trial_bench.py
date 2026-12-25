#!/usr/bin/env python3
"""scripts/ci/trial_bench.py の試験: 数が基準と違えば (増えても減っても) 落ち、実時間とまだ無い関数の数は照らさず、--update で書き直す。"""

import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import trial_bench  # noqa: E402

SUMMARY = """end Unsupported(Import { module: "KERNEL32.dll", symbol: "QueryPerformanceCounter" })
time.total_ns 123
steps.total 29
frames 0
frame_gap_wall.p50 77
stat.jit.translated 3
missing.count 7
missing.called 1
"""

TRIALS = "# sha256\tcodepage\tsteps\tengine\tyear\texe\tlayer\tcross\tscreen\tabout\nabc\t932\t100\tTest\t2006\tgame.exe\tsha256:00\t50\t1280x720\tテスト\n"


class TrialBenchTest(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        root = self.scratch.name
        self.trials = os.path.join(root, "trials.tsv")
        self.baselines = os.path.join(root, "bench")
        self.outputs = os.path.join(root, "out")
        os.makedirs(self.baselines)
        os.makedirs(self.outputs)
        with open(self.trials, "w", encoding="utf-8") as file:
            file.write(TRIALS)
        self.write_summary(SUMMARY)

    def tearDown(self):
        self.scratch.cleanup()

    def write_summary(self, text):
        with open(os.path.join(self.outputs, "abc.summary"), "w", encoding="utf-8") as file:
            file.write(text)

    def run_check(self, update=False):
        os.environ.pop("GITHUB_STEP_SUMMARY", None)
        return trial_bench.check(trial_bench.read_trials(self.trials), self.baselines, self.outputs, update)

    def test_a_missing_baseline_fails_and_update_writes_it_without_wall_times(self):
        self.assertEqual(self.run_check(), 1)
        self.assertEqual(self.run_check(update=True), 0)
        table = trial_bench.read_table(os.path.join(self.baselines, "abc.tsv"))
        self.assertNotIn("time.total_ns", table)
        self.assertNotIn("frame_gap_wall.p50", table)
        self.assertEqual(table["steps.total"], "29")
        self.assertEqual(self.run_check(), 0)

    def test_more_or_fewer_steps_or_another_stop_fail(self):
        self.run_check(update=True)
        for changed in [SUMMARY.replace("steps.total 29", "steps.total 30"), SUMMARY.replace("steps.total 29", "steps.total 28"), SUMMARY.replace("QueryPerformanceCounter", "GetTickCount"), SUMMARY + "stat.fallback.cold 1\n"]:
            self.write_summary(changed)
            self.assertEqual(self.run_check(), 1, changed)

    def test_update_refuses_an_earlier_stop_at_another_use(self):
        self.run_check(update=True)
        earlier = SUMMARY.replace("QueryPerformanceCounter", "GetTickCount").replace("steps.total 29", "steps.total 9")
        self.write_summary(earlier)
        self.assertEqual(self.run_check(update=True), 1)
        path = os.path.join(self.baselines, "abc.tsv")
        self.assertEqual(trial_bench.read_table(path)["steps.total"], "29")
        # 先へ進んだ止まり方と、同じ止まり方の少ない命令は書き直せる。
        self.write_summary(earlier.replace("steps.total 9", "steps.total 30"))
        self.assertEqual(self.run_check(update=True), 0)
        self.write_summary(earlier.replace("steps.total 9", "steps.total 20"))
        self.assertEqual(self.run_check(update=True), 0)
        self.assertEqual(trial_bench.read_table(path)["steps.total"], "20")

    def test_wall_times_are_not_compared(self):
        self.run_check(update=True)
        self.write_summary(SUMMARY.replace("time.total_ns 123", "time.total_ns 999").replace("frame_gap_wall.p50 77", "frame_gap_wall.p50 1"))
        self.assertEqual(self.run_check(), 0)

    def test_the_number_of_absent_imports_is_not_compared_but_the_called_ones_are(self):
        self.run_check(update=True)
        self.assertNotIn("missing.count", trial_bench.read_table(os.path.join(self.baselines, "abc.tsv")))
        self.write_summary(SUMMARY.replace("missing.count 7", "missing.count 6"))
        self.assertEqual(self.run_check(), 0)
        self.write_summary(SUMMARY.replace("missing.called 1", "missing.called 2"))
        self.assertEqual(self.run_check(), 1)

    def test_rows_must_have_nine_fields(self):
        with open(self.trials, "w", encoding="utf-8") as file:
            file.write("abc\t932\t100\n")
        with self.assertRaises(ValueError):
            trial_bench.read_trials(self.trials)

    def test_the_longest_trial_starts_first(self):
        with tempfile.TemporaryDirectory() as folder:
            for sha, calls in (("a", 9), ("b", 10)):
                with open(os.path.join(folder, f"{sha}.tsv"), "w", encoding="utf-8") as file:
                    file.write(f"# 数\t値\nstat.jit.calls\t{calls}\n")
            trials = [{"sha": sha} for sha in ("new", "a", "b")]
            self.assertEqual([trial["sha"] for trial in trial_bench.longest_first(trials, folder)], ["b", "a", "new"])

    def test_every_row_needs_a_cross_prefix_within_its_steps(self):
        trials = trial_bench.read_trials(self.trials)
        self.assertEqual(trial_bench.rows(trials, "cross", ""), ["abc\t932\t50\t1280x720\tgame.exe"])
        self.assertEqual(trial_bench.rows(trials, "steps", "abc"), ["abc\t932\t100\t1280x720\tgame.exe"])
        self.assertEqual(trial_bench.rows(trials, "cross", "other"), [])
        self.assertEqual([trial_bench.rows(trials, "cross", "", share)[0].split("\t")[2] for share in (4, 1000)], ["12", "1"])
        for cross in ["no", "yes", "0", "101", ""]:
            with open(self.trials, "w", encoding="utf-8") as file:
                file.write(TRIALS.replace("\t50\t", f"\t{cross}\t"))
            with self.assertRaises(ValueError, msg=cross):
                trial_bench.read_trials(self.trials)


if __name__ == "__main__":
    unittest.main(verbosity=1)
