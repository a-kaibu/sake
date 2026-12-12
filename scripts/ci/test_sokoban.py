"""ゲームの取得やビルドなしで、倉庫番の完走・画面・音の照合を試す。"""

from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import sokoban


# 実行記録から第 1 面の開始・完了画面と、2 バイトと 798 バイトに分かれた確認音を抜粋。
# 照合側の描画や PCM 生成が変わっても、ここで期待するハッシュは変えない。
START = b"#######\n#.   .#\n#  B  #\n# B@B #\n#  B  #\n#.   .#\n#######"
GOAL = b"#######\n#B@  B#\n#     #\n#     #\n#     #\n#B   B#\n#######"
# 時刻を 100 に揃え、同時刻の出力も許すことを確かめる。
FIRST = "frame 65538 0 0 96 80 100 30720 5b22617231e895cfee2b7ecb3cbffa723c978c551c5741f43db394eba31a4882\n"
LAST = "frame 65538 0 0 96 80 100 30720 dad29e2831ce77471234e72a1a3df8e444cb53047510b6ad038cd9af4faf1cea\n"
CHIME = """sound open 49153 8000 1 16
sound play 49153 100 2 b4c43b50bf245bd727623e3c775a8fcfb8d823d00b57dd65f7f79dd33f126315
sound play 49153 100 798 34ccf4f8c5403212e3a276b42411167d45d7d8e36bcf9423e63809f31bc45e8e
sound close 49153
"""
LEVEL = FIRST + LAST + CHIME
FINISH = b"You have completed all levels!"
OUTPUT = b"".join(
    b"\x1b[2J\x1b[1;3H" + START + b"\x1b[2J\x1b[1;3H" + GOAL + b"\nLevel %d completed!" % n
    for n in (1, 2, 3)
) + b"\n\n" + FINISH


class Sokoban(unittest.TestCase):
    def play(self, trace=LEVEL * 3, output=OUTPUT, golden=OUTPUT, failed_engine=None, variant="window"):
        # 各面を一手に短縮し、実行ファイルとプロファイラの出力だけを差し替える。
        with (TemporaryDirectory() as tmp, patch.object(sokoban, "build"),
              patch.object(sokoban, "MOVES", ["a"] * 3),
              patch.object(sokoban, "OUTPUT_HASH", sha256(golden).hexdigest()),
              patch.object(sokoban.subprocess, "run") as run,
              patch.object(sokoban.subprocess, "check_output") as triage):
            run.return_value.stdout = output
            triage.side_effect = [
                '{"end":"Exited { code: %d, exception: None }","steps":1,"us":1}' % int(engine == failed_engine)
                for engine in ("reference", "baseline", "optimizing")
            ]
            Path(tmp, "game.trace").write_text(trace, encoding="utf-8")
            sokoban.play(Path(tmp), variant)

    def test_complete_with_split_pcm(self):
        self.play(trace="", variant="console")
        for variant in ("window", "directx"):
            with self.subTest(variant=variant):
                self.play(variant=variant)

    def test_frames_and_audio_share_one_clock(self):
        # 101 → 100 の逆行を一箇所作る。画面と音を別々に検査すると両者の境目を見逃す。
        later = LEVEL.replace(" 100 ", " 102 ")
        for tail in (FIRST.replace(" 100 ", " 101 ") + LAST + CHIME + later,
                     FIRST + LAST.replace(" 100 ", " 101 ") + CHIME + later,
                     LEVEL.replace(" 100 2 ", " 101 2 ") + later,
                     LEVEL.replace(" 100 798 ", " 101 798 ") + later.replace(" 102 ", " 100 ", 1)):
            with self.subTest(tail=tail), self.assertRaisesRegex(ValueError, "時刻が逆行"):
                self.play(LEVEL + tail, variant="directx")

    def test_both_windows_require_the_same_origin_handle_and_pcm(self):
        for variant in ("window", "directx"):
            for middle in (LEVEL.replace("0 0 96", "1 0 96"), LEVEL.replace("0 0 96", "0 1 96"),
                           LEVEL.replace("65538", "65539"), LEVEL.replace("34ccf4", "34ccf5"),
                           FIRST + LAST):
                with self.subTest(variant=variant, middle=middle), self.assertRaises(ValueError):
                    self.play(LEVEL + middle + LEVEL, variant=variant)
            with self.subTest(variant=variant), self.assertRaises(ValueError):
                self.play(LEVEL.replace("65538", "0") * 3, variant=variant)

    def test_bad_middle_frame_or_chime_and_extra_events(self):
        for middle in (LAST + CHIME, LAST + FIRST + CHIME, LEVEL.replace("96 80", "95 80"),
                       LEVEL.replace("5b2261", "5b2260"), FIRST + CHIME + LAST,
                       LEVEL.replace("8000", "4000"), LEVEL.replace("play 49153", "play 49154"),
                       LEVEL.replace("798 ", "796 "),
                       LEVEL.replace("sound close 49153\n", "")):
            with self.subTest(middle=middle), self.assertRaises(ValueError):
                self.play(LEVEL + middle + LEVEL)
        for extra in (FIRST, CHIME):
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                self.play(LEVEL * 3 + extra)

    def test_completion_is_required_even_when_the_hash_matches(self):
        for bad in (OUTPUT.replace(b"Level 2", b"Level 3"), OUTPUT.replace(FINISH, b"Quit")):
            with self.subTest(output=bad), self.assertRaises(ValueError):
                self.play(output=bad, golden=bad)

    def test_wrong_transcript_or_exit_code(self):
        with self.assertRaises(ValueError):
            self.play(output=OUTPUT + b"\n")
        for engine in ("reference", "baseline", "optimizing"):
            with self.subTest(engine=engine), self.assertRaisesRegex(ValueError, engine):
                self.play(failed_engine=engine)


if __name__ == "__main__":
    unittest.main(buffer=True)
