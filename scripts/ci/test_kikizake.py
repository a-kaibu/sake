"""照合の抜けを検出する自己試験。"""

import unittest

from kikizake import CHUNK, chunks, comparable, select, without


class Cases(unittest.TestCase):
    def test_preserve_order_and_content(self):
        data = b"case b\r\n1\r\ncase skip\r\n0\r\ncase a\r\n2\r\n"
        self.assertEqual(select(data, "[ab]", 2), (["b", "a"], b"case b\n1\ncase a\n2\n"))

    def test_chunks_keep_every_case_with_its_answer(self):
        names = [f"n{at}" for at in range(CHUNK * 2 + 1)]
        body = [f"case {name}\nask {name}\n".encode() for name in names]
        answers = [f"case {name}\nanswer {name}\n".encode() for name in names]
        parts = chunks(names, b"".join(body), b"".join(answers))
        self.assertEqual([part[0].count(b"case ") for part in parts], [CHUNK, CHUNK, 1])
        self.assertEqual((b"".join(part[0] for part in parts), b"".join(part[1] for part in parts)), (b"".join(body), b"".join(answers)))
        with self.assertRaises(ValueError):
            chunks(names, b"".join(body), b"".join(answers[1:]))

    def test_missing_or_repeated(self):
        for data in [b"case a\n", b"case a\ncase a\n"]:
            with self.subTest(data=data), self.assertRaises(ValueError):
                select(data, ".+", 2)

    def test_only_the_driver_pitch_is_free(self):
        desc = b"desc 0000100f 17 3 %d %s 00000040 16 0000f800\nlock %d 0\nlock %d 0\n"
        video, system = b"10004040", b"00000840"
        row = lambda caps, *pitches: comparable(desc % (pitches[0], caps, *pitches[1:]))
        self.assertEqual(row(video, 36, 36, 1), row(video, 128, 128, 1))
        self.assertNotEqual(row(video, 36, 36, 1), row(video, 36, 36, 2))
        self.assertNotEqual(row(system, 36, 36, 1), row(system, 128, 36, 1))
        self.assertNotEqual(row(system, 36, 36, 1), row(system, 36, 128, 1))
        self.assertNotEqual(row(video, 36, 36, 1), row(video, 36, 36, 1).replace(b"17 3", b"17 4"))

    def test_omitted_by_input(self):
        data = b"case a\nconvert cmyk 1\ncase b\nconvert bw 1\ncase c\nconvert cmyk2 1\n"
        self.assertEqual(without(data, rb"\bcmyk\b"), {"a"})
        self.assertEqual(without(data, None), set())
        self.assertEqual(select(data, ".+", 2, {"a"})[0], ["b", "c"])


if __name__ == "__main__":
    unittest.main()
