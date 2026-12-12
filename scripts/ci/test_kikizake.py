"""照合の抜けと、形式検査・実測の混同を検出する自己試験。"""

import unittest
from unittest.mock import patch

import api_evidence
from kikizake import blocks, compare_cases, select


class Cases(unittest.TestCase):
    def test_preserve_order_and_content(self):
        data = b"case b\r\n1\r\ncase skip\r\n0\r\ncase a\r\n2\r\n"
        self.assertEqual(select(data, "[ab]", 2), {"b": b"case b\n1\n", "a": b"case a\n2\n"})

    def test_missing_or_repeated(self):
        for data in [b"case a\n", b"case a\ncase a\n"]:
            with self.subTest(data=data), self.assertRaises(ValueError):
                select(data, ".+", 2)

    def test_compare_cases_classifies_supported_and_unsupported(self):
        expected = {"a": b"case a\n1\n", "b": b"case b\n2\n", "c": b"case c\n3\n"}
        actual = {"a": b"case a\n1\n", "b": b"case b\nX\n", "c": b"case c\nY\n"}
        # b は supported で不一致 —— 失敗。c は unsupported で不一致 —— 記録どおり。
        failures, promotions, unsupported_failing = compare_cases(expected, actual, {"c": "理由"})
        self.assertEqual((failures, promotions, unsupported_failing), (["b"], [], 1))
        # c が一致し始めたら昇格を要求する。
        actual["c"] = expected["c"]
        failures, promotions, unsupported_failing = compare_cases(expected, actual, {"c": "理由"})
        self.assertEqual((failures, promotions, unsupported_failing), (["b"], ["c"], 0))

    def test_compare_cases_detects_missing_output(self):
        # 出力が途切れてケースが消えても supported なら失敗、unsupported なら記録どおり。
        expected = {"a": b"case a\n1\n", "b": b"case b\n2\n"}
        failures, _, unsupported_failing = compare_cases(expected, {}, {"b": "理由"})
        self.assertEqual((failures, unsupported_failing), (["a"], 1))

    def test_blocks_reject_repeated_names(self):
        with self.assertRaises(ValueError):
            blocks(b"case a\n1\ncase a\n2\n")


class Evidence(unittest.TestCase):
    def setUp(self):
        self.files = {
            "src/clause_files.rs": b'file!("gdi"),',
            "spec/gdi.txt": b"A doc | x | a\nB measured | x | b\nC open | x | c\n",
            "spec/laws.txt": b"probe native A\nrandom pbt A\nlemma lean B\noracle bitexact A\n",
            "spec/sampled.txt": b"B spec-only\n",
            "spec/unproven.txt": b"A\n",
        }

    def model(self):
        with patch.object(api_evidence, "source", lambda _, path: self.files[path]):
            return api_evidence.model_evidence(None)

    def test_native_and_random_are_not_proofs(self):
        model = self.model()
        self.assertEqual(model["A"], ("gdi", "doc", "-", "bitexact,native,pbt", "unproven"))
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


class ApiCoverage(unittest.TestCase):
    def setUp(self):
        self.docs = {
            "apis.toml": ('api = [{module="win", name="A", contract="a"}, '
                          '{module="com", name="I::B", args=2, contract="b", unsupported=["x","y"]}]'),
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
            ("apis.toml", "args=2", "args=3", "com!I::B"),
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

    def test_deleted_api_is_reported(self):
        after = {k: v for k, v in self.before.items() if k != "win!A"}
        with self.assertRaisesRegex(ValueError, "win!A.*登録自体が消えた"):
            api_evidence.lint(after, self.before)

    def test_contract_change_requires_evidence_reconsideration(self):
        # win!A には検査がある — 契約だけを変えると無関係な登録では通らない。
        self.docs["apis.toml"] = self.docs["apis.toml"].replace('contract="a"', 'contract="changed"')
        with self.assertRaisesRegex(ValueError, "検査の登録が変わっていない"):
            api_evidence.lint(self.read(), self.before)
        # 検査の範囲を見直せば通る。
        self.docs["api-evidence.toml"] = self.docs["api-evidence.toml"].replace("all bits", "all bits, reviewed")
        api_evidence.lint(self.read(), self.before)

    def test_cases_shrinkage_is_detected_growth_is_not(self):
        evidence = self.docs["api-evidence.toml"]
        self.docs["api-evidence.toml"] = evidence.replace('domain = "all bits"', 'cases = 2048\ndomain = "all bits"')
        before = self.read()
        self.docs["api-evidence.toml"] = self.docs["api-evidence.toml"].replace("2048", "1024")
        with self.assertRaisesRegex(ValueError, "件数が減った"):
            api_evidence.lint(self.read(), before)
        self.docs["api-evidence.toml"] = self.docs["api-evidence.toml"].replace("1024", "4096")
        api_evidence.lint(self.read(), before)

    def test_invalid_cases_count_is_rejected(self):
        evidence = self.docs["api-evidence.toml"]
        for bad in ("0", "-1", '"many"'):
            with self.subTest(cases=bad), self.assertRaises(ValueError):
                self.docs["api-evidence.toml"] = evidence.replace('domain = "all bits"', f'cases = {bad}\ndomain = "all bits"')
                self.read()
            self.docs["api-evidence.toml"] = evidence


if __name__ == "__main__":
    unittest.main()
