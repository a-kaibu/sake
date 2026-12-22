"""scripts/ci/cache_store.py の試験: 組ごとに main の最も新しい一つを残し、名前が中身を決めるものと PR のものには触れない。"""

import unittest

import cache_store


def cache(number, key, minute, ref=cache_store.MAIN, version="a"):
    return {"id": number, "key": key, "ref": ref, "version": version, "created_at": f"2026-12-22T21:{minute:02}:00Z"}


class CacheStoreTest(unittest.TestCase):
    def names(self, caches):
        return [found["id"] for found in cache_store.stale(caches)]

    def test_only_the_newest_of_each_group_stays(self):
        caches = [cache(1, "target-lint-100", 1), cache(2, "target-lint-102", 3), cache(3, "target-lint-101", 2), cache(4, "target-clippy-100", 1), cache(5, "maps-90", 0), cache(6, "maps-91", 1), cache(7, "target-arm64-100", 1), cache(8, "target-arm64-102", 2)]
        self.assertEqual(self.names(caches), [3, 7, 1, 5])

    def test_a_job_whose_name_extends_another_is_its_own_group(self):
        self.assertEqual(self.names([cache(1, "target-windows-100", 1), cache(2, "target-sake-windows-101", 2)]), [])

    def test_crates_kept_for_an_older_lock_file_go(self):
        caches = [cache(1, "v0-rust-wasm-Linux-x64-12ab34cd-aaaa1111", 1), cache(2, "v0-rust-wasm-Linux-x64-12ab34cd-bbbb2222", 2), cache(3, "v0-rust-oracle-Linux-x64-12ab34cd-aaaa1111", 1)]
        self.assertEqual(self.names(caches), [1])

    def test_tools_named_by_their_contents_and_caches_of_pull_requests_stay(self):
        caches = [cache(1, "flux-tool-abc", 1), cache(2, "flux-tool-abd", 2), cache(3, "target-lint-100", 1, "refs/pull/5/merge"), cache(4, "target-lint-101", 2), cache(5, "sst-sample-12", 0)]
        self.assertEqual(self.names(caches), [])

    def test_copies_that_cannot_replace_each_other_both_stay(self):
        self.assertEqual(self.names([cache(1, "target-windows-100", 1), cache(2, "target-windows-101", 2, version="b")]), [])


if __name__ == "__main__":
    unittest.main()
