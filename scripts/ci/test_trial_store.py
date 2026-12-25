#!/usr/bin/env python3
"""scripts/ci/trial_store.py の試験: 固めた中身は決まり、展開すると戻り、取った層はダイジェストで照らす。"""

import hashlib
import io
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import trial_store  # noqa: E402


class FakeResponse(io.BytesIO):
    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()


class TrialStoreTest(unittest.TestCase):
    def make_tree(self, root):
        os.makedirs(os.path.join(root, "体験版", "data"))
        with open(os.path.join(root, "体験版", "game.exe"), "wb") as file:
            file.write(b"MZ" + bytes(100))
        with open(os.path.join(root, "体験版", "data", "a.arc"), "wb") as file:
            file.write(b"arc")
        for path in ["体験版/game.exe", "体験版/data/a.arc"]:
            os.utime(os.path.join(root, path), (1_000_000_000, 1_000_000_000))

    def test_packing_is_stable_and_unpacks_to_the_same_files(self):
        with tempfile.TemporaryDirectory() as scratch:
            tree = os.path.join(scratch, "tree")
            self.make_tree(tree)
            first = trial_store.pack(tree, os.path.join(scratch, "a.tar.zst"))
            second = trial_store.pack(tree, os.path.join(scratch, "b.tar.zst"))
            self.assertEqual(first, second)
            self.assertTrue(first[0].startswith("sha256:") and len(first[0]) == 71)
            out = os.path.join(scratch, "out")
            trial_store.unpack(os.path.join(scratch, "a.tar.zst"), out)
            with open(os.path.join(out, "体験版", "game.exe"), "rb") as file:
                self.assertEqual(file.read(), b"MZ" + bytes(100))
            self.assertEqual(os.stat(os.path.join(out, "体験版", "data", "a.arc")).st_mtime, 1_000_000_000)

    def test_the_manifest_names_one_layer_of_the_trial_type(self):
        manifest = trial_store.manifest("sha256:" + "0" * 64, 123, "46663181b48b")
        self.assertEqual(manifest["artifactType"], trial_store.ARTIFACT_TYPE)
        self.assertEqual(manifest["config"]["digest"], "sha256:" + hashlib.sha256(b"{}").hexdigest())
        self.assertEqual([layer["digest"] for layer in manifest["layers"]], ["sha256:" + "0" * 64])
        self.assertEqual(manifest["layers"][0]["size"], 123)

    def test_a_fetched_layer_with_another_digest_is_refused_and_removed(self):
        registry = trial_store.Registry("a-kaibu/sake-trials", "pull", token="")
        registry.bearer = "x"
        registry.request = lambda method, path, **kw: FakeResponse(b"tampered")
        with tempfile.TemporaryDirectory() as scratch:
            out = os.path.join(scratch, "layer")
            with self.assertRaises(trial_store.StoreError):
                registry.fetch("sha256:" + hashlib.sha256(b"original").hexdigest(), out)
            self.assertFalse(os.path.exists(out))
            registry.request = lambda method, path, **kw: FakeResponse(b"original")
            registry.fetch("sha256:" + hashlib.sha256(b"original").hexdigest(), out)
            with open(out, "rb") as file:
                self.assertEqual(file.read(), b"original")

    def test_repositories_must_be_lowercase_owner_and_name(self):
        for bad in ["A-Kaibu/sake-trials", "sake-trials", "a/b/c"]:
            with self.assertRaises(trial_store.StoreError):
                trial_store.Registry(bad, "pull", token="")


if __name__ == "__main__":
    unittest.main(verbosity=1)
