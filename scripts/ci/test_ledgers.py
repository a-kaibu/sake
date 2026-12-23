"""scripts/ci/ledgers.py の試験: 別の項目を足した枝は衝突せず、同じ項目の違う変更は印を残して落ちる。"""

from pathlib import Path
import subprocess
import tempfile
import unittest

import ledgers

BASE = "alpha\t1\tあ\ngamma\t1\tう\n"


def api(name, contract="c"):
    return f'[[api]]\nmodule = "user32"\nname = "{name}"\ncontract = "{contract}"\n'


class LedgersTest(unittest.TestCase):
    def test_entries_added_by_both_sides_are_all_kept_in_order(self):
        text, clean = ledgers.merged("docs/proofs.tsv", BASE, BASE + "zeta\t1\tz\n", BASE + "beta\t2\tb\n")
        self.assertTrue(clean)
        self.assertEqual([line.split("\t")[0] for line in text.splitlines()], ["alpha", "beta", "gamma", "zeta"])

    def test_removals_and_changes_of_one_side_are_kept(self):
        text, clean = ledgers.merged("docs/proofs.tsv", BASE, BASE.replace("alpha\t1", "alpha\t9"), "alpha\t1\tあ\n")
        self.assertEqual((text, clean), ("alpha\t9\tあ\n", True))

    def test_two_different_changes_of_one_entry_conflict(self):
        base, ours, theirs = (f"# 台帳\n\n{api('A', text)}\n{api('B')}" for text in ("c", "ours", "theirs"))
        text, clean = ledgers.merged("docs/apis.toml", base, ours, theirs)
        self.assertFalse(clean)
        self.assertIn("<<<<<<< ours", text)
        self.assertEqual(text.count('name = "B"'), 1)

    def test_a_changed_entry_removed_by_the_other_side_conflicts(self):
        self.assertFalse(ledgers.merged("docs/proofs.tsv", BASE, BASE.replace("alpha\t1", "alpha\t9"), "gamma\t1\tう\n")[1])

    def test_an_old_unordered_side_merges_into_the_ordered_one(self):
        old = f"{api('B')}\n{api('A')}"
        text, clean = ledgers.merged("docs/apis.toml", old, f"{old}\n{api('0')}", f"{api('A')}\n{api('B')}\n{api('C')}")
        self.assertTrue(clean)
        self.assertEqual(text, "\n".join(api(name) for name in "0ABC"))

    def test_guests_keep_their_order_and_new_ones_follow_their_neighbour(self):
        guest = lambda name: f'[[guest]]\nname = "{name}"\n'
        text, clean = ledgers.merged("guest/guests.toml", *("\n".join(map(guest, names)) for names in ("zb", "zbo", "ztb")))
        self.assertEqual((text, clean), ("\n".join(map(guest, "ztbo")), True))

    def test_guests_of_the_other_side_never_move(self):
        guest = lambda name: f'[[guest]]\nname = "{name}"\n'
        # 手元 (前の取り込みで c と d が入れ替わっている) が足した x だけが、相手の並びに入る。
        text, clean = ledgers.merged("guest/guests.toml", *("\n".join(map(guest, names)) for names in ("abcd", "abdxc", "abcde")))
        self.assertEqual((text, clean), ("\n".join(map(guest, "abcdex")), True))

    def test_rows_added_at_the_same_place_by_both_sides_are_kept(self):
        path = "crates/sake/src/win/api.rs"
        base, ours, theirs = ("enum Dll {\n" + "".join(f"    /// {name}。\n    {name},\n" for name in names) + "}\n" for names in (("A", "Z"), ("A", "Our", "Z"), ("A", "Main", "New", "Z")))
        text, clean = ledgers.merged(path, base, ours, theirs)
        self.assertTrue(clean)
        self.assertEqual([line.strip(" ,") for line in text.splitlines() if line.endswith(",")], ["A", "Main", "New", "Our", "Z"])

    def test_a_row_changed_by_both_sides_is_left_to_the_author(self):
        path = "crates/sake/src/win/api.rs"
        base = "a\nb = 1\nc\n"
        text, clean = ledgers.merged(path, base, base.replace("1", "2"), base.replace("1", "3"))
        self.assertFalse(clean)
        self.assertIn("<<<<<<< ours\nb = 2\n=======\nb = 3\n>>>>>>> theirs\n", text)

    def test_guest_libraries_keep_the_link_order(self):
        base, ours, theirs = ("# 見出し\n" + "".join(f"{name}\n" for name in names) for names in ("zb", "zbo", "zbt"))
        self.assertEqual(ledgers.merged("guest/libraries.txt", base, ours, theirs), ("# 見出し\nz\nb\nt\no\n", True))

    def test_proofs_added_at_the_end_by_both_sides_are_kept(self):
        proof = lambda name, body="    a();\n\n    b();": f"/// {name}\n#[kani::proof]\nfn {name}() {{\n{body}\n}}\n"
        base, ours, theirs = ("//! 証明。\n\n" + "\n".join(map(proof, names)) for names in ("a", "ab", "ac"))
        text, clean = ledgers.merged("crates/sake/src/win/user32/proofs.rs", base, ours, theirs)
        self.assertEqual((text, clean), ("//! 証明。\n\n" + "\n".join(map(proof, "acb")), True))

    def test_imports_of_proofs_are_merged_by_line_and_never_doubled(self):
        path = "crates/sake/src/win/dsound/proofs.rs"
        base = "//! 説明\n\nuse super::{cursor, notify};\n\nfn a() {}\n"
        ours = base.replace("notify};\n", "notify};\nuse crate::Case;\n") + "\nfn b() {}\n"
        text, clean = ledgers.merged(path, base, ours, base + "\nfn c() {}\n")
        self.assertEqual((text, clean), (ours.replace("fn b", "fn c() {}\n\nfn b"), True))
        text, clean = ledgers.merged(path, base, ours, base.replace("cursor, ", "cursor, lock, "))
        self.assertFalse(clean)
        self.assertLess(text.index("lock, "), text.index("fn a"))

    def test_rules_added_at_the_same_place_by_both_sides_are_kept(self):
        def rules(*names):
            rows = "".join(f'    Rule {{\n        id: "{name}",\n    }},\n' if name.islower() else f"    {name}::RULE,\n" for name in names)
            return f"use a;\npub const RULES: &[Rule] = &[\n{rows}];\n\nfn tail() {{\n}}\n"
        text, clean = ledgers.merged("crates/sake-lint/src/rules.rs", rules("a"), rules("a", "B"), rules("a", "c"))
        self.assertEqual((text, clean), (rules("a", "c", "B"), True))

    def test_comments_after_a_blank_line_go_with_the_next_entry(self):
        text = f"[[check]]\nkani = \"b\"\n# b の注\n\n# a の注\n[[check]]\nkani = \"a\"\n"
        kind = ledgers.kind_of("docs/api-evidence.toml")
        _, table = ledgers.entries(kind, text, "x")
        self.assertEqual(list(table.values()), ['[[check]]\nkani = "b"\n# b の注\n', '# a の注\n[[check]]\nkani = "a"\n'])

    def test_one_entry_with_two_contents_is_refused_and_an_equal_copy_is_dropped(self):
        kind = ledgers.kind_of("guest/user32.def")
        head = "LIBRARY user32.dll\nEXPORTS\n"
        self.assertEqual(ledgers.arranged(kind, *ledgers.entries(kind, head + "B@4\n    A@4\nB@4\n", "x")), head + "A@4\nB@4\n")
        with self.assertRaises(ValueError):
            ledgers.entries(kind, head + "A@4\nA@8\n", "x")

    def test_git_merges_two_branches_with_the_script(self):
        with tempfile.TemporaryDirectory() as scratch:
            git = lambda *args: subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.com", *args], cwd=scratch, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            ledger, tools = Path(scratch) / "docs/proofs.tsv", Path(scratch) / "scripts/ci"
            for folder in (ledger.parent, tools):
                folder.mkdir(parents=True)
            source = Path(ledgers.__file__).parent
            for name in ("ledgers.py", "merge-main.sh"):
                (tools / name).write_text((source / name).read_text(encoding="utf-8"), encoding="utf-8")

            def commit(text):
                ledger.write_text(text, encoding="utf-8")
                git("add", "-A")
                git("commit", "-qm", "x")

            git("init", "-q", "-b", "main")
            git("config", "user.name", "t")
            git("config", "user.email", "t@example.com")
            commit(BASE)
            git("switch", "-qc", "work")
            commit(BASE + "work\t1\tw\n")
            git("switch", "-q", "main")
            commit(BASE + "main\t1\tm\n")
            git("switch", "-q", "work")
            subprocess.run(["bash", str(tools / "merge-main.sh"), "main"], cwd=scratch, check=True, stdout=subprocess.DEVNULL)
            self.assertEqual([line.split("\t")[0] for line in ledger.read_text(encoding="utf-8").splitlines()], ["alpha", "gamma", "main", "work"])


if __name__ == "__main__":
    unittest.main(verbosity=1)
