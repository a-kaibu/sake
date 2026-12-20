"""CI の証明分割の自己試験。Kani を走らせずに欠落と食い違いを拒むことを確認する。"""

import copy
import json
from pathlib import Path
import tempfile
import unittest

import kani_batch_receipt
import kani_shards as kani


class Shards(unittest.TestCase):
    discovered = ["a:first", "a:second", "b:third"]
    plan = 'proofs = [["a:first", "b:third"], ["a:second"]]'
    ledger = "first\t1\tall bits\nsecond\t2\tsmall bound\nthird\t3\tnonempty scope\n"
    identity = {"version": 1, "checkout": "a" * 40, "run": "1234", "attempt": "2",
                "ledger": "b" * 64, "plan": "c" * 64, "driver": "d" * 64}

    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.root = Path(self.scratch.name)
        self.expected = kani.manifest(self.discovered, self.plan, self.ledger)
        self.paths = []
        for slot in kani.SLOTS:
            directory = self.root / kani.artifact_name(slot, self.identity)
            directory.mkdir()
            self.paths.append(directory / kani.RESULT)
            self.write(slot, kani.receipt(slot, self.identity, self.expected[slot]))

    def write(self, slot, receipt):
        self.paths[slot].write_text(json.dumps(receipt, ensure_ascii=False), encoding="utf-8")

    def verify(self, upstream="success"):
        return kani.verify(self.root, self.identity, self.expected, upstream)

    def test_exact_partition_passes_with_typed_scopes(self):
        self.assertEqual(self.verify(), 3)
        self.assertEqual(self.expected[0], [{"proof": "a:first", "unwind": 1, "scope": "all bits"},
                                            {"proof": "b:third", "unwind": 3, "scope": "nonempty scope"}])

    def test_empty_missing_duplicate_and_mismatched_rosters_fail(self):
        candidates = [
            ([], self.plan, self.ledger),
            (self.discovered + [self.discovered[0]], self.plan, self.ledger),
            (self.discovered + ["b:first"], self.plan, self.ledger),
            (self.discovered, 'proofs = [["a:first"], []]', self.ledger),
            (self.discovered, 'proofs = [["a:first"], ["a:second"]]', self.ledger),
            (self.discovered, 'proofs = [["a:first", "b:third"], ["a:first"]]', self.ledger),
            (self.discovered, 'proofs = [["b:first", "b:third"], ["a:second"]]', self.ledger),
            (self.discovered, self.plan, self.ledger + "first\t1\tduplicate\n"),
            (self.discovered, self.plan, self.ledger.partition("\n")[2]),
            (self.discovered, self.plan, self.ledger.replace("1\tall bits", "0\tall bits")),
            (self.discovered, self.plan, self.ledger.replace("all bits", " ")),
        ]
        for given in candidates:
            with self.subTest(given=given), self.assertRaises(ValueError):
                kani.manifest(*given)

    def test_failed_cancelled_or_skipped_worker_fails_even_with_receipts(self):
        for status in ["failure", "cancelled", "skipped", ""]:
            with self.subTest(status=status), self.assertRaises(ValueError):
                self.verify(status)

    def test_missing_or_empty_receipt_fails(self):
        self.paths[0].write_text("", encoding="utf-8")
        with self.assertRaises(ValueError):
            self.verify()
        self.paths[0].unlink()
        with self.assertRaises(ValueError):
            self.verify()

    def test_extra_result_and_symlink_fail(self):
        extra = self.root / "unexpected"
        extra.mkdir()
        with self.assertRaises(ValueError):
            self.verify()
        extra.rmdir()
        self.paths[0].unlink()
        self.paths[0].symlink_to(self.paths[1])
        with self.assertRaises(ValueError):
            self.verify()

    def test_stale_checkout_attempt_and_scope_cannot_pass(self):
        original = kani.receipt(0, self.identity, self.expected[0])
        for field in ["attempt", "run", "checkout", "driver", "ledger", "plan", "version",
                      "repeated", "omitted", "misassigned", "scope", "unwind", "bool-unwind", "bool-shard"]:
            with self.subTest(field=field):
                row = copy.deepcopy(original)
                if field in self.identity:
                    row["binding"][field] = True if field == "version" else "1"
                elif field == "repeated":
                    row["passed"].append(row["passed"][0])
                elif field == "omitted":
                    row["passed"].pop()
                elif field == "misassigned":
                    row["passed"][0] = self.expected[1][0]
                elif field == "bool-shard":
                    row["shard"] = False
                elif field == "bool-unwind":
                    row["passed"][0]["unwind"] = True
                else:
                    row["passed"][0][field] = "changed"
                self.write(0, row)
                with self.assertRaises(ValueError):
                    self.verify()

    def test_duplicate_json_key_fails(self):
        text = self.paths[0].read_text(encoding="utf-8")
        self.paths[0].write_text('{"shard":0,' + text[1:], encoding="utf-8")
        with self.assertRaises(ValueError):
            self.verify()


class ClockBatch(unittest.TestCase):
    names = ["win::winmm::proofs::first", "win::winmm::proofs::second", "win::winmm::proofs::third"]

    def report(self):
        return {"verification_results": {
            "summary": {"total_harnesses": 3, "executed": 3, "successful": 3,
                        "failed": 0, "status": "completed"},
            "results": [{"harness_id": name, "status": "Success"} for name in reversed(self.names)],
        }}

    def test_exact_result_set_matches_independent_of_order(self):
        kani_batch_receipt.verify(self.report(), self.names)

    def test_rejects_missing_duplicate_extra_failed_and_incomplete_results(self):
        for change in ("missing", "duplicate", "extra", "failure", "incomplete", "short-count", "bool-zero"):
            with self.subTest(change=change):
                report = self.report()
                receipt = report["verification_results"]
                results = receipt["results"]
                if change == "missing":
                    results.pop()
                elif change == "duplicate":
                    results[1] = results[0]
                elif change == "extra":
                    results[0]["harness_id"] = "other::first"
                elif change == "failure":
                    results[0]["status"] = "Failure"
                elif change == "incomplete":
                    receipt["summary"]["status"] = "completed_with_fail_fast"
                elif change == "short-count":
                    receipt["summary"]["successful"] = 2
                elif change == "bool-zero":
                    receipt["summary"]["failed"] = False
                with self.assertRaises(ValueError):
                    kani_batch_receipt.verify(report, self.names)


if __name__ == "__main__":
    unittest.main()
