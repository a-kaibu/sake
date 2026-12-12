"""照合の抜けと、形式検査・実測の混同を検出する自己試験。"""

import unittest
from unittest.mock import patch

import api_evidence
from kikizake import select


class Cases(unittest.TestCase):
    def test_preserve_order_and_content(self):
        data = b"case b\r\n1\r\ncase skip\r\n0\r\ncase a\r\n2\r\n"
        self.assertEqual(select(data, "[ab]", 2), (["b", "a"], b"case b\n1\ncase a\n2\n"))

    def test_missing_or_repeated(self):
        for data in [b"case a\n", b"case a\ncase a\n"]:
            with self.subTest(data=data), self.assertRaises(ValueError):
                select(data, ".+", 2)


class Evidence(unittest.TestCase):
    def setUp(self):
        self.files = {
            "src/spec.rs": b'include_str!("../spec/gdi.txt")',
            "spec/gdi.txt": b"A doc | x | a\nB measured | x | b\nC open | x | c\n",
            "spec/laws.txt": b"probe native A\nrandom pbt A\nlemma lean B\n",
            "spec/sampled.txt": b"B spec-only\n",
            "spec/unproven.txt": b"A\n",
        }

    def model(self):
        with patch.object(api_evidence, "source", lambda _, path: self.files[path]):
            return api_evidence.model_evidence(None)

    def test_native_and_random_are_not_proofs(self):
        model = self.model()
        self.assertEqual(model["A"], ("gdi", "doc", "-", "native,pbt", "unproven"))
        self.assertEqual(model["B"], ("gdi", "measured", "lean", "-", "spec-only"))
        self.assertEqual(model["C"], ("gdi", "open", "-", "-", "-"))

    def test_cannot_hide_missing_law(self):
        self.files["spec/unproven.txt"] = b""
        with self.assertRaises(ValueError):
            self.model()

    def test_cannot_invent_coverage(self):
        self.files["spec/sampled.txt"] = b"B every\n"
        with self.assertRaises(ValueError):
            self.model()


if __name__ == "__main__":
    unittest.main()
