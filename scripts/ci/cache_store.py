"""GitHub の途中結果の置き場から、もう誰も戻さない古いものを消す。

置き場は全部で 10 GB で、超えると、最後に使った時刻の古い順に消される。main の run は一回に数 GB を新しい名前で残すので、二、三回分で
溢れ、一番新しいものまで消えて PR が全てを一から作っていた (2026-12-22、clippy が 60 秒でなく 145〜216 秒)。戻す側は名前の先頭で
最も新しいものを選ぶので、組ごとに main の最も新しい一つだけを残せばよい。

`cache_store.py prune`: 今ある一覧を大きさと一緒に出し、古いものを消す (`actions: write` の要る GH_TOKEN と GITHUB_REPOSITORY)。
"""

import json
import os
import re
import subprocess
import sys

MAIN = "refs/heads/main"
# 名前の終わりだけが run ごとに変わるもの: ci.yml が残す途中結果と選ぶための表 (run の番号) と、rust-cache (Cargo.lock のハッシュ)。
GROUPS = re.compile(r"(target-[a-z0-9-]+|maps)-\d+|(v0-rust-.+)-[0-9a-f]+")


def group(cache):
    """組の名前。名前が中身を決めるもの (道具など) は None。"""
    found = GROUPS.fullmatch(cache["key"])
    return found and (found[1] or found[2])


def stale(caches):
    """`caches` のうち、同じ組にもっと新しいもののある main のもの。"""
    kept, old = set(), []
    for cache in sorted(caches, key=lambda cache: (cache["created_at"], cache["id"]), reverse=True):
        if cache["ref"] != MAIN or (name := group(cache)) is None:
            continue
        # 同じ名前でも、残す場所の一覧か圧縮の仕方 (version) が違えば、互いに戻せない。
        if (name, cache["version"]) in kept:
            old.append(cache)
        kept.add((name, cache["version"]))
    return old


def api(*args):
    return subprocess.run(["gh", "api", *args], check=True, capture_output=True, text=True).stdout


def listed(repository):
    caches = []
    for page in range(1, 100):
        found = json.loads(api(f"repos/{repository}/actions/caches?per_page=100&page={page}"))["actions_caches"]
        caches += found
        if len(found) < 100:
            break
    return caches


def main(argv):
    if argv != ["prune"]:
        sys.exit("使い方: cache_store.py prune")
    repository = os.environ["GITHUB_REPOSITORY"]
    caches = listed(repository)
    old = stale(caches)
    for cache in sorted(caches, key=lambda cache: cache["size_in_bytes"], reverse=True):
        print(f"{cache['size_in_bytes'] // 1_000_000:6} MB  {'消す' if cache in old else '残す'}  {cache['created_at'][:19]}  {cache['ref']}  {cache['key']}")
    for cache in old:
        # 一覧を取った後に、置き場が自分で消したものは無い。
        gone = subprocess.run(["gh", "api", "-X", "DELETE", f"repos/{repository}/actions/caches/{cache['id']}"], capture_output=True, text=True)
        if gone.returncode != 0 and "HTTP 404" not in gone.stderr:
            sys.exit(gone.stderr)
    total = sum(cache["size_in_bytes"] for cache in caches)
    print(f"全部で {total // 1_000_000} MB、消したもの {sum(cache['size_in_bytes'] for cache in old) // 1_000_000} MB")


if __name__ == "__main__":
    main(sys.argv[1:])
