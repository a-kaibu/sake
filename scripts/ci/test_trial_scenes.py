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
PLAN = """stage title
wait 5   # 起動の画面
key 13 28
arrive title
stage story
click 10 20
arrive story still=500 within=9000
stage reading
until reading 700 click 1 2
stage end
exit within=8000
"""


def half(a, b):
    """左の半分が色 a、右の半分が色 b の升。"""
    return (bytes([a] * (SIZE // scenes.CELLS_Y // 2)) + bytes([b] * (SIZE // scenes.CELLS_Y // 2))) * scenes.CELLS_Y


def pattern():
    """crates/sake-host-native/tests/scenes.rs の pattern と同じ画面。"""
    return 70, 50, bytes(value % 256 for y in range(50) for x in range(70) for value in (x * 3 + y, x * y, y * 5 + 7, 0))


SCREENS = [("title", 640, 480, half(0, 90)), ("story", 640, 480, half(90, 0)), ("reading", 640, 480, half(0, 200))]


class PlanTest(unittest.TestCase):
    def test_a_plan_is_read_into_steps(self):
        steps = scenes.parse(PLAN)
        self.assertEqual([(step["stage"], step["kind"]) for step in steps], [("title", "wait"), ("title", "key"), ("title", "arrive"), ("story", "click"), ("story", "arrive"), ("reading", "until"), ("end", "exit")])
        self.assertEqual((steps[2]["still"], steps[2]["within"], steps[4]["still"], steps[4]["within"]), (2000, 60000, 500, 9000))
        self.assertEqual((steps[5]["every"], steps[5]["do"]), (700, ("click", 1, 2)))

    def test_a_broken_plan_is_refused(self):
        for before, after in [
            ("stage title\n", ""),
            ("stage story", "stage reading"),
            ("arrive title\n", ""),
            ("key 13 28", "click 1 2"),
            ("arrive story", "arrive title"),
            ("still=500", "still=x"),
            ("still=500", "hold=5"),
            ("within=9000", "within=400"),
            ("until reading 700", "until reading 0"),
            ("wait 5", "sleep 5"),
            ("exit within=8000", "wait 3"),
            ("until reading 700 click 1 2", "exit"),
            ("stage end\nexit within=8000\n", ""),
        ]:
            self.assertIn(before, PLAN)
            with self.assertRaises(scenes.PlanError, msg=after):
                scenes.parse(PLAN.replace(before, after))

    def test_only_the_steps_change_the_digest(self):
        self.assertEqual(scenes.digest(PLAN), scenes.digest("# 台本\n\n" + PLAN.replace("wait 5   # 起動の画面", "wait  5")))
        self.assertNotEqual(scenes.digest(PLAN), scenes.digest(PLAN.replace("wait 5", "wait 6")))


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

    def problem(self, plan, record):
        self.write("s/plan.txt", plan)
        self.write("s/windows.txt", record)
        return scenes.problem_of(os.path.join(self.scratch.name, "s"))

    def test_a_record_is_read_back(self):
        text = scenes.write_record(PLAN, SCREENS)
        self.assertEqual(scenes.read_record(text), (scenes.digest(PLAN), {screen[0]: screen[1:] for screen in SCREENS}))
        for broken in (text.replace("plan ", "plan x"), text.replace("screen story", "screen title"), text[:-10], ""):
            with self.assertRaises(scenes.PlanError):
                scenes.read_record(broken)

    def test_a_record_must_belong_to_its_plan(self):
        good = scenes.write_record(PLAN, SCREENS)
        self.assertIsNone(self.problem(PLAN, good))
        for plan, record, why in [
            (PLAN.replace("wait 5", "wait 6"), good, "撮り直す"),
            (PLAN, scenes.write_record(PLAN, SCREENS[:2]), "reading"),
            (PLAN, scenes.write_record(PLAN, [*SCREENS[:2], ("reading", 640, 480, half(90, 1))]), "進んだかを見分けられない"),
            (PLAN, scenes.write_record(PLAN, [*SCREENS[:2], ("reading", 640, 480, half(7, 7))]), "一色"),
        ]:
            self.assertIn(why, self.problem(plan, record))

    def test_stale_records_are_listed(self):
        for sha, plan in (("a", PLAN), ("b", PLAN.replace("wait 5", "wait 6")), ("c", PLAN)):
            self.write(f"{sha}/plan.txt", plan)
        for sha in "ab":
            self.write(f"{sha}/windows.txt", scenes.write_record(PLAN, SCREENS))
        self.assertEqual(scenes.stale(self.scratch.name), ["b", "c"])

    def test_an_excluded_trial_has_only_its_reason(self):
        self.write("s/excluded.txt", "理由")
        place = os.path.join(self.scratch.name, "s")
        self.assertIsNone(scenes.problem_of(place))
        self.assertEqual(scenes.stale(self.scratch.name), [])
        self.assertIn("plan.txt", self.problem(PLAN, scenes.write_record(PLAN, SCREENS)))

    def test_the_program_is_what_sake_reads(self):
        lines = scenes.program(PLAN, scenes.write_record(PLAN, SCREENS)).splitlines()
        self.assertEqual(lines[:3], ["same 24 30 13824", "wait 5", "do key 13 28"])
        self.assertEqual(lines[3], f"arrive title 640x480 2000 60000 {half(0, 90).hex()}")
        self.assertEqual(lines[6], f"until reading 640x480 2000 60000 {half(0, 200).hex()} 700 click 1 2")
        self.assertEqual(lines[7:], ["exit 8000"])

    def test_the_shared_program_is_current(self):
        """sake の試験 (cells_agree_with_the_recorder) が読む台本は、ここの升の色と形で書いたもの。"""
        width, height, pixels = pattern()
        plan = "stage title\narrive title\n"
        want = scenes.program(plan, scenes.write_record(plan, [("title", width, height, scenes.cells(width, height, pixels))]), partial=True)
        if os.environ.get("TRIAL_SCENES_BLESS"):
            with open(SHARED, "w", encoding="utf-8", newline="\n") as file:
                file.write(want)
        self.assertEqual(scenes.read(SHARED), want)


class StageTest(unittest.TestCase):
    REPORTS = {
        "none": "late arrive title 違う升 700 差の和 9\nstopped Halted (3 命令)\n",
        "title": "arrive title 7\nlate arrive story 画面が出ていない\nstopped Halted (3 命令)\n",
        "story": "arrive title 7\narrive story 8\nwaiting arrive reading 違う升 1 差の和 2\nstopped Hung (3 命令)\n",
        "reading": "arrive title 7\narrive story 8\narrive reading 9\nleaving\nstopped StepLimit (3 命令)\n",
        "end": "arrive title 7\narrive story 8\narrive reading 9\nleaving\nexited\n",
    }

    def test_the_last_screen_of_each_stage_decides(self):
        steps = scenes.parse(PLAN)
        for level, report in self.REPORTS.items():
            self.assertEqual(stages.reached(steps, report), level)
        self.assertEqual(stages.reached(steps, "arrive story 3\narrive reading 4\n"), "none")
        self.assertEqual(stages.stopped(self.REPORTS["title"]), "late arrive story 画面が出ていない; stopped Halted (3 命令)")

    def run_check(self, ledger, level, *update):
        with tempfile.TemporaryDirectory() as root:
            paths = [os.path.join(root, name) for name in ("trials.tsv", "scenes", "out", "stages.tsv")]
            os.makedirs(os.path.join(paths[1], "abc"))
            os.makedirs(os.path.join(paths[2], "abc"))
            for path, text in (
                (paths[0], "abc\t932\t100\tTest\t2006\tgame.exe\tsha256:00\t50\t1280x720\tテスト\n"),
                (os.path.join(paths[1], "abc", "plan.txt"), PLAN),
                (os.path.join(paths[2], "abc", "report.txt"), self.REPORTS[level]),
                (paths[3], ledger),
            ):
                with open(path, "w", encoding="utf-8") as file:
                    file.write(text)
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                code = stages.main(["check", *paths, *update])
            return code, stages.read_ledger(paths[3])

    def test_only_a_step_back_fails(self):
        for ledger, level, code in [("abc\tstory\n", "story", 0), ("abc\tstory\n", "reading", 0), ("abc\tstory\n", "title", 1), ("", "end", 1), ("abc\tnone\nold\tnone\n", "none", 1)]:
            self.assertEqual(self.run_check(ledger, level)[0], code, (ledger, level))
        self.assertEqual(self.run_check("", "reading", "--update"), (0, {"abc": "reading"}))


if __name__ == "__main__":
    unittest.main()
