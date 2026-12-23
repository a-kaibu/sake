"""照合の抜けと、形式検査・実測の混同を検出する自己試験。"""

import unittest
from unittest.mock import patch

import api_evidence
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


class Evidence(unittest.TestCase):
    def setUp(self):
        self.files = {
            "src/clause_files.rs": b'    file!("gdi"),\n',
            "spec/gdi.txt": b"A doc | x | a\xe2\x80\xa8c d e\nB measured | x | b\nC open | x | c\n",
            "spec/laws.txt": b"probe native A\nrandom pbt A\nlemma lean B | every size\n",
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

    def test_unread_registry_rows_are_refused(self):
        self.files["src/clause_files.rs"] += b"    file!(OTHER),\n"
        with self.assertRaises(ValueError):
            self.model()

    def test_cannot_invent_coverage(self):
        self.files["spec/sampled.txt"] = b"B every\n"
        with self.assertRaises(ValueError):
            self.model()


class ApiCoverage(unittest.TestCase):
    def setUp(self):
        self.docs = {
            "apis.toml": ('api = [{module="win", name="A", contract="a"}, '
                          '{module="com", name="I::B", contract="b", unsupported=["x","y"]}]'),
            "crt.toml": 'function = [{module="crt", name="C", contract="c"}]',
            "tests.txt": "sake test_a\n",
            "proofs.tsv": "first\t1\tbit\nsecond\t2\tbyte\n",
            "api-evidence.toml": (
                '[[check]]\napis = ["win!A"]\nclauses = ["A"]\n'
                'kani = "first"\ntest = "sake test_a"\ndomain = "all bits"\n'
            ),
        }
        self.before = self.read()

    def read(self):
        return api_evidence.implementation(self.docs.__getitem__)[0]

    def test_all_three_inventories_and_strict_mode(self):
        api_evidence.lint(self.before, self.before)
        for api in ("win!A", "com!I::B", "crt!C"):
            with self.subTest(api=api):
                with self.assertRaisesRegex(ValueError, api):
                    api_evidence.lint({api: api_evidence.Api(())}, {})
        with self.assertRaisesRegex(ValueError, "com!I::B") as caught:
            api_evidence.lint(self.before, {})
        self.assertIn("crt!C", str(caught.exception))
        self.assertNotIn("win!A", str(caught.exception))

    def test_new_api_needs_implementation_proof_even_with_test_and_clause(self):
        self.docs["api-evidence.toml"] += (
            '[[check]]\napis = ["crt!C"]\nclauses = ["C"]\n'
            'test = "sake test_a"\ndomain = "all bytes"\n'
        )
        previous = self.before.copy()
        del previous["crt!C"]
        with self.assertRaisesRegex(ValueError, "crt!C"):
            api_evidence.lint(self.read(), previous)
        self.docs["api-evidence.toml"] += 'kani = "second"\n'
        api_evidence.lint(self.read(), previous)

    def test_changes_to_existing_contracts_require_kani(self):
        for file, old, new, api in [
            ("apis.toml", 'contract="b"', 'contract="changed"', "com!I::B"),
            ("apis.toml", '["x","y"]', '["x"]', "com!I::B"),
            ("crt.toml", 'contract="c"', 'contract="updated"', "crt!C"),
        ]:
            original = self.docs[file]
            with self.subTest(old=old), self.assertRaisesRegex(ValueError, api):
                self.docs[file] = original.replace(old, new)
                api_evidence.lint(self.read(), self.before)
            self.docs[file] = original
        self.docs["apis.toml"] = self.docs["apis.toml"].replace('["x","y"]', '["y","x"]')
        self.docs["crt.toml"] += '\n# 補足\n'
        api_evidence.lint(self.read(), self.before)

    def test_moving_a_check_to_another_api_cannot_hide_a_regression(self):
        self.docs["api-evidence.toml"] = self.docs["api-evidence.toml"].replace("win!A", "com!I::B")
        with self.assertRaisesRegex(ValueError, "win!A") as caught:
            api_evidence.lint(self.read(), self.before)
        for kind in ("test", "kani", "clauses"):
            self.assertIn(kind, str(caught.exception))

    def test_additions_cannot_be_rolled_back_or_replaced(self):
        self.docs["api-evidence.toml"] += '[[check]]\napis = ["win!A"]\nclauses = []\nkani = "second"\n'
        after = self.read()
        api_evidence.lint(after, self.before)
        with self.assertRaisesRegex(ValueError, "second"):
            api_evidence.lint(self.before, after)
        with self.assertRaisesRegex(ValueError, "first"):
            after["win!A"].checks.pop(0)
            api_evidence.lint(after, self.before)

    def test_same_named_guest_checks_cannot_replace_each_other(self):
        one = "sake::guests gdipconv::the_default_host_matches_windows"
        two = "sake::guests gdipdeep::the_default_host_matches_windows"
        replacement = "sake::guests renamed::the_default_host_matches_windows"
        api = "gdiplus!GdipBitmapGetPixel"
        old = {api: api_evidence.Api(("contract",), checks=[{"test": one, "clauses": []}, {"test": two, "clauses": []}])}
        for kept in ([one], [replacement]):
            new = {api: api_evidence.Api(("contract",), checks=[{"test": name, "clauses": []} for name in kept])}
            with self.assertRaisesRegex(ValueError, "test の登録が消えた"):
                api_evidence.lint(new, old)
        renamed = {api: api_evidence.Api(("contract",), checks=[{"test": one, "clauses": []}, {"test": replacement, "clauses": []}])}
        api_evidence.lint(renamed, old)

    def test_invalid_evidence_fails_before_comparison(self):
        original = self.docs["api-evidence.toml"]
        for old, new in [("win!A", "win!unknown"), ("first", "absent"), ("test_a", "absent"),
                         ("all bits", " "), ('"A"', '"A", "A"'), ("kani =", "kanl =")]:
            with self.subTest(old=old), self.assertRaises(ValueError):
                self.docs["api-evidence.toml"] = original.replace(old, new)
                self.read()
        self.docs["api-evidence.toml"] = original + original.replace('"win!A"', '"win!A", "crt!C"')
        with self.assertRaises(ValueError):
            self.read()


if __name__ == "__main__":
    unittest.main()
