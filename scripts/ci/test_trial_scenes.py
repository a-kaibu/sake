#!/usr/bin/env python3
"""scripts/ci/trial_scenes.py・trial_windows.py・trial_stages.py の試験: 台本と記録の形、升の色、着いたかの決め方、届いた段と台帳。"""

import contextlib
import io
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import trial_scenes as scenes  # noqa: E402
import trial_stages as stages  # noqa: E402
import trial_windows as windows  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SHARED = os.path.join(ROOT, "crates", "sake-host-native", "tests", "scenes", "program.txt")
SIZE = scenes.CELLS_X * scenes.CELLS_Y * 3
DESKTOP = "1024x768"
PLAN = """wait 5   # 起動の画面
key 13 28
arrive logo
click 10 20
arrive menu still=500 within=9000
until title 700 click 1 2
"""


def half(a, b):
    """左の半分が色 a、右の半分が色 b の升。"""
    return (bytes([a] * (SIZE // scenes.CELLS_Y // 2)) + bytes([b] * (SIZE // scenes.CELLS_Y // 2))) * scenes.CELLS_Y


def pattern():
    """crates/sake-host-native/tests/scenes.rs の pattern と同じ画面。"""
    return 70, 50, bytes(value % 256 for y in range(50) for x in range(70) for value in (x * 3 + y, x * y, y * 5 + 7, 0))


SCREENS = [("logo", 640, 480, half(0, 90)), ("menu", 640, 480, half(90, 0)), ("title", 640, 480, half(0, 200))]


class PlanTest(unittest.TestCase):
    def test_a_plan_is_read_into_steps(self):
        steps = scenes.parse(PLAN)
        self.assertEqual([step["kind"] for step in steps], ["wait", "key", "arrive", "click", "arrive", "until"])
        self.assertEqual((steps[2]["still"], steps[2]["within"], steps[4]["still"], steps[4]["within"]), (2000, 60000, 500, 9000))
        self.assertEqual((steps[5]["every"], steps[5]["do"]), (700, ("click", 1, 2)))

    def test_a_broken_plan_is_refused(self):
        for before, after in [
            ("arrive logo\n", ""),
            ("key 13 28", "click 1 2"),
            ("arrive menu", "arrive logo"),
            ("still=500", "still=x"),
            ("still=500", "hold=5"),
            ("within=9000", "within=400"),
            ("until title 700", "until title 0"),
            ("wait 5", "sleep 5"),
            ("until title 700 click 1 2\n", ""),
            ("until title", "until story"),
            ("until title 700 click 1 2\n", "arrive title\nclick 1 2\n"),
        ]:
            self.assertIn(before, PLAN)
            with self.assertRaises(scenes.PlanError, msg=after):
                scenes.parse(PLAN.replace(before, after))

    def test_the_steps_without_their_deadlines_make_the_digest(self):
        self.assertEqual(scenes.digest(PLAN, DESKTOP), scenes.digest("# 台本\n\n" + PLAN.replace("wait 5   # 起動の画面", "wait  5"), DESKTOP))
        self.assertNotEqual(scenes.digest(PLAN, DESKTOP), scenes.digest(PLAN.replace("wait 5", "wait 6"), DESKTOP))
        self.assertEqual(scenes.digest(PLAN, DESKTOP), scenes.digest(PLAN.replace("within=9000", "within=90000"), DESKTOP))
        self.assertNotEqual(scenes.digest(PLAN, DESKTOP), scenes.digest(PLAN.replace("still=500", "still=600"), DESKTOP))


class ScreenTest(unittest.TestCase):
    def test_cells_are_floored_means(self):
        width, height, pixels = pattern()
        grid = scenes.cells(width, height, pixels)
        # 升 (1, 1) は x 2..4・y 2..4。
        inside = [(x, y) for y in range(2, 4) for x in range(2, 4)]
        at = (scenes.CELLS_X + 1) * 3
        self.assertEqual(list(grid[at:at + 3]), [sum(x * 3 + y for x, y in inside) // 4, sum(x * y for x, y in inside) // 4, sum(y * 5 + 7 for _, y in inside) // 4])
        with self.assertRaises(ValueError):
            scenes.cells(20, 50, bytes(20 * 50 * 4))

    def test_the_limits_decide_sameness(self):
        base = bytearray(half(10, 10))
        few, many, faint = bytearray(base), bytearray(base), bytes(value + scenes.MEAN_TOL + 1 for value in base)
        for cell in range(scenes.BAD_MAX):
            few[cell * 3] = many[cell * 3] = 200
        many[scenes.BAD_MAX * 3] = 200
        self.assertTrue(scenes.same(base, few))
        self.assertFalse(scenes.same(base, many))
        self.assertFalse(scenes.same(base, faint))
        self.assertTrue(scenes.blank(base))
        self.assertFalse(scenes.blank(few))

    def test_an_arrival_is_a_new_screen_that_holds_still(self):
        a, b, c, dark = half(0, 90), half(90, 0), half(0, 200), half(5, 5)
        for before, seen, arrived in [
            (a, [(0, a), (5, a)], None),
            (a, [(0, a), (1, b), (2, b), (3, b)], 3),
            (a, [(0, b), (1, c), (2, c), (3, c)], 3),
            (a, [(0, dark), (9, dark), (10, a), (12, a)], 12),
            (a, [(0, b), (1, None), (2, b), (3, b), (4, b)], 4),
            (None, [(0, a), (2, a)], 2),
        ]:
            arrival = windows.Arrival(before, 2)
            self.assertEqual(next((now for now, grid in seen if arrival.see(now, grid)), None), arrived, seen)


class RecordTest(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)

    def write(self, name, text):
        path = os.path.join(self.scratch.name, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as file:
            file.write(text)
        return path

    def trials(self, *shas, desktop="1024x768"):
        rows = (f"{sha}\t932\t100\tTest\t2006\tgame.exe\tsha256:00\t50\t{desktop}\tテスト\n" for sha in shas)
        with tempfile.NamedTemporaryFile("w", encoding="utf-8", suffix=".tsv", delete=False) as file:
            file.writelines(rows)
        self.addCleanup(os.remove, file.name)
        return file.name

    def problem(self, plan, record):
        self.write("s/plan.txt", plan)
        self.write("s/windows.txt", record)
        return scenes.problem_of(os.path.join(self.scratch.name, "s"), DESKTOP)

    def test_a_record_is_read_back(self):
        text = scenes.write_record(PLAN, DESKTOP, SCREENS)
        self.assertEqual(scenes.read_record(text), (scenes.digest(PLAN, DESKTOP), {screen[0]: screen[1:] for screen in SCREENS}))
        for broken in (text.replace("plan ", "plan x"), text.replace("screen menu", "screen logo"), text[:-10], ""):
            with self.assertRaises(scenes.PlanError):
                scenes.read_record(broken)

    def test_a_record_must_belong_to_its_plan(self):
        good = scenes.write_record(PLAN, DESKTOP, SCREENS)
        self.assertIsNone(self.problem(PLAN, good))
        for plan, record, why in [
            (PLAN.replace("wait 5", "wait 6"), good, "撮り直す"),
            (PLAN, scenes.write_record(PLAN, "1920x1080", SCREENS), "1024x768 の画面で動かしたものでない"),
            (PLAN, scenes.write_record(PLAN, DESKTOP, SCREENS[:2]), "title"),
            (PLAN, scenes.write_record(PLAN, DESKTOP, [*SCREENS[:2], ("title", 640, 480, half(90, 1))]), "進んだかを見分けられない"),
            (PLAN, scenes.write_record(PLAN, DESKTOP, [*SCREENS[:2], ("title", 640, 480, half(7, 7))]), "一色"),
        ]:
            self.assertIn(why, self.problem(plan, record))

    def test_stale_records_are_listed(self):
        for sha, plan in (("a", PLAN), ("b", PLAN.replace("wait 5", "wait 6")), ("c", PLAN)):
            self.write(f"{sha}/plan.txt", plan)
        for sha in "ab":
            self.write(f"{sha}/windows.txt", scenes.write_record(PLAN, DESKTOP, SCREENS))
        self.assertEqual(scenes.stale(self.trials("a", "b", "c"), self.scratch.name), ["b", "c"])
        self.assertEqual(scenes.stale(self.trials("a", "b", "c", desktop="1280x720"), self.scratch.name), ["a", "b", "c"])

    def test_an_excluded_trial_has_only_its_reason(self):
        self.write("s/excluded.txt", "理由")
        place = os.path.join(self.scratch.name, "s")
        self.assertIsNone(scenes.problem_of(place, DESKTOP))
        self.assertEqual(scenes.stale(self.trials("s"), self.scratch.name), [])
        self.assertIn("plan.txt", self.problem(PLAN, scenes.write_record(PLAN, DESKTOP, SCREENS)))

    def test_the_program_is_what_sake_reads(self):
        lines = scenes.program(PLAN, scenes.write_record(PLAN, DESKTOP, SCREENS)).splitlines()
        self.assertEqual(lines[:3], ["same 24 30 13824", "wait 5", "do key 13 28"])
        self.assertEqual(lines[3], f"arrive logo 640x480 2000 60000 {half(0, 90).hex()}")
        self.assertEqual(lines[6], f"until title 640x480 2000 60000 {half(0, 200).hex()} 700 click 1 2")
        self.assertEqual(len(lines), 7)

    def test_the_shared_program_is_current(self):
        """sake の試験 (cells_agree_with_the_recorder) が読む台本は、ここの升の色と形で書いたもの。"""
        width, height, pixels = pattern()
        plan = "arrive title\n"
        want = scenes.program(plan, scenes.write_record(plan, DESKTOP, [("title", width, height, scenes.cells(width, height, pixels))]))
        if os.environ.get("TRIAL_SCENES_BLESS"):
            with open(SHARED, "w", encoding="utf-8", newline="\n") as file:
                file.write(want)
        self.assertEqual(scenes.read(SHARED), want)


class StageTest(unittest.TestCase):
    REPORTS = {
        "none": "arrive logo 7\nlate arrive menu 違う升 700 差の和 9\nstopped Halted (3 命令)\n",
        "title": "arrive logo 7\narrive menu 8\narrive title 9\ndone\nstopped Halted (3 命令)\n",
    }

    def test_the_title_screen_decides(self):
        steps = scenes.parse(PLAN)
        for level, report in self.REPORTS.items():
            self.assertEqual(stages.reached(steps, report), level)
        self.assertEqual(stages.stopped(self.REPORTS["none"]), "late arrive menu 違う升 700 差の和 9; stopped Halted (3 命令)")

    def run_check(self, ledger, level, *update, only="", more=""):
        with tempfile.TemporaryDirectory() as root:
            paths = [os.path.join(root, name) for name in ("trials.tsv", "scenes", "out", "stages.tsv")]
            os.makedirs(os.path.join(root, "bench"))
            os.makedirs(os.path.join(paths[1], "abc"))
            os.makedirs(os.path.join(paths[2], "abc"))
            report = self.REPORTS.get(level, level)
            for path, text in (
                (paths[0], "abc\t932\t100\tTest\t2006\tgame.exe\tsha256:00\t50\t1280x720\tテスト\n" + more),
                (os.path.join(paths[1], "abc", "plan.txt"), PLAN),
                (os.path.join(paths[2], "abc", "report.txt"), report),
                (paths[3], ledger),
            ):
                if text is not None:
                    with open(path, "w", encoding="utf-8") as file:
                        file.write(text)
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                code = stages.main(["check", *paths, os.path.join(root, "bench"), only, *update])
            return code, stages.read_ledger(paths[3])

    def test_missing_or_truncated_reports_are_not_measurements(self):
        for report in (None, "", "arrive title 9\n", "waiting arrive menu\n",
                       "late 実時間の上限 0 秒で止めた\n", "late 実時間の上限 600 秒\n"):
            with self.subTest(report=report):
                self.assertEqual(self.run_check("abc\tnone\n", report), (1, {"abc": "none"}))
                self.assertEqual(self.run_check("abc\ttitle\n", report, "--update"), (1, {"abc": "title"}))
        self.assertEqual(self.run_check("abc\tnone\n", "waiting arrive menu\nexited\n"), (0, {"abc": "none"}))

    def test_explicit_wall_clock_timeout_is_a_measured_nonarrival(self):
        report = "late 実時間の上限 600 秒で止めた\n"
        self.assertEqual(self.run_check("abc\tnone\n", report), (0, {"abc": "none"}))
        self.assertEqual(self.run_check("abc\ttitle\n", report), (1, {"abc": "title"}))

    def test_missing_selected_measurement_does_not_replace_any_row(self):
        more = "xyz\t932\t100\tTest\t2006\tgame.exe\tsha256:00\t50\t1280x720\tテスト\n"
        ledger = "abc\ttitle\nxyz\ttitle\n"
        for report in (None, "", "arrive title 9\n"):
            self.assertEqual(self.run_check(ledger, report, "--update", only="abc", more=more),
                             (1, {"abc": "title", "xyz": "title"}))

    def test_only_a_step_back_fails(self):
        for ledger, level, code in [("abc\ttitle\n", "title", 0), ("abc\tnone\n", "title", 0), ("abc\tnone\n", "none", 0), ("abc\ttitle\n", "none", 1), ("", "title", 1), ("abc\tnone\nold\tnone\n", "none", 1)]:
            self.assertEqual(self.run_check(ledger, level)[0], code, (ledger, level))
        self.assertEqual(self.run_check("", "title", "--update"), (0, {"abc": "title"}))

    def test_only_the_chosen_trials_are_judged(self):
        more = "xyz\t932\t100\tTest\t2006\tgame.exe\tsha256:00\t50\t1280x720\tテスト\n"
        self.assertEqual(self.run_check("abc\tnone\nxyz\ttitle\n", "title", "--update", only="abc", more=more), (0, {"abc": "title", "xyz": "title"}))
        self.assertEqual(self.run_check("abc\ttitle\nxyz\ttitle\n", "none", only="abc", more=more)[0], 1)
        self.assertEqual(self.run_check("abc\ttitle\nold\ttitle\n", "title", only="abc")[0], 1)


if __name__ == "__main__":
    unittest.main()
