"""Kani の証明・検証条件と、同一実行の二分割の成功記録を照合する。"""

import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[2]
DRIVER = ROOT / "scripts/ci/kani.sh"
PLAN = ROOT / "scripts/ci/kani_shards.toml"
LEDGER = ROOT / "docs/proofs.tsv"
SLOTS = range(2)
RESULT = "sake-kani-receipt.json"
LIMIT = 256 * 1024
KEY = re.compile(r"[a-z0-9_-]+:[a-z0-9_]+")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique_keys(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "JSON キーが重複")
        result[key] = value
    return result


def coverage(actual, expected, title):
    require(actual == expected, f"{title}: 不足 {sorted(expected - actual)}、余分 {sorted(actual - expected)}")


def manifest(discovered, plan_text, ledger_text):
    require(discovered and all(KEY.fullmatch(key) for key in discovered), "証明一覧が空か不正")
    by_name = {key.split(":", 1)[1]: key for key in discovered}
    require(len(by_name) == len(discovered), "同じ名前の証明が複数ある")

    conditions = {}
    for line in ledger_text.splitlines():
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        require(len(fields) == 3, "証明台帳は証明・展開上限・範囲の三欄が必要")
        name, bound, scope = fields
        require(re.fullmatch(r"[a-z0-9_]+", name) and name not in conditions, "証明台帳の名前が不正か重複")
        require(re.fullmatch(r"[1-9][0-9]*", bound) and scope.strip(), f"証明の展開上限または範囲が不正: {name}")
        conditions[name] = (int(bound), scope)
    coverage(set(conditions), set(by_name), "証明台帳")

    plan = tomllib.loads(plan_text)
    require(plan.keys() == {"proofs"} and isinstance(plan["proofs"], list)
            and len(plan["proofs"]) == len(SLOTS), "二分割の計画が不正")
    owner = {}
    for slot, group in enumerate(plan["proofs"]):
        require(isinstance(group, list) and group, "空の証明分割")
        for key in group:
            require(isinstance(key, str) and KEY.fullmatch(key), "分割の証明名が不正")
            require(key not in owner, f"分割の証明が重複: {key}")
            owner[key] = slot
    coverage(set(owner), set(discovered), "分割と実際の証明")
    # 一台の中では元の順序どおり、必ず一つずつ動かす。
    return [
        [
            {"proof": key, "unwind": conditions[key.split(":", 1)[1]][0],
             "scope": conditions[key.split(":", 1)[1]][1]}
            for key in discovered if owner[key] == slot
        ]
        for slot in SLOTS
    ]


def read_manifest():
    rows = subprocess.check_output([DRIVER, "--list"], text=True, cwd=ROOT).splitlines()
    return manifest(rows, PLAN.read_text(encoding="utf-8"), LEDGER.read_text(encoding="utf-8"))


def binding():
    sha = os.environ["GITHUB_SHA"]
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True, cwd=ROOT).strip()
    require(re.fullmatch(r"[0-9a-f]{40}", sha) and sha == head, "checkout がワークフローと違う")
    run, attempt = (os.environ[k] for k in ("GITHUB_RUN_ID", "GITHUB_RUN_ATTEMPT"))
    require(all(re.fullmatch(r"[1-9][0-9]*", n) for n in (run, attempt)), "GitHub の実行番号が不正")
    return {"version": 1, "checkout": sha, "run": run, "attempt": attempt,
            **{name: hashlib.sha256(path.read_bytes()).hexdigest()
               for name, path in (("plan", PLAN), ("ledger", LEDGER), ("driver", DRIVER))}}


def receipt(slot, identity, proofs):
    return {"shard": slot, "binding": identity, "passed": proofs}


def artifact_name(slot, identity):
    return f"sake-kani-{identity['run']}-{identity['attempt']}-{slot}"


def canonical(obj):
    # bool と int を同一視しない。JSON 重複キーは読む時点で拒む。
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(",", ":"), allow_nan=False)


def verify(folder, identity, expected, upstream):
    require(upstream == "success", "二分割の Kani ジョブがすべて成功していない")
    require(folder.is_dir() and not folder.is_symlink(), "証明結果の一覧がない")
    coverage({p.name for p in folder.iterdir()}, {artifact_name(i, identity) for i in SLOTS}, "証明結果の分割")
    seen = set()
    for slot in SLOTS:
        directory = folder / artifact_name(slot, identity)
        require(directory.is_dir() and not directory.is_symlink(), "証明分割のディレクトリが不正")
        coverage({p.name for p in directory.iterdir()}, {RESULT}, "証明分割の結果ファイル")
        path = directory / RESULT
        require(path.is_file() and not path.is_symlink() and path.stat().st_size <= LIMIT, "証明結果ファイルが不正")
        row = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_keys)
        require(canonical(row) == canonical(receipt(slot, identity, expected[slot])),
                f"分割 {slot} の実行・証明・展開上限または範囲が一致しない")
        keys = {line["proof"] for line in expected[slot]}
        require(keys.isdisjoint(seen), "分割をまたぐ証明が重複")
        seen.update(keys)
    require(seen, "成功した証明がない")
    return len(seen)


def main(args):
    require(len(args) == 2 and args[0] in ("select", "write", "verify"),
            "usage: kani_shards.py select|write SHARD; kani_shards.py verify DIRECTORY")
    mode, value = args
    if mode == "verify":
        upstream = os.environ["KANI_SHARDS_RESULT"]
        require(upstream == "success", "二分割の Kani ジョブがすべて成功していない")
        n = verify(Path(value), binding(), read_manifest(), upstream)
        print(f"二分割の証明が台帳と一致: {n} 件、未実行 0 件")
        return
    require(value in ("0", "1"), "分割番号が不正")
    slot = int(value)
    expected = read_manifest()[slot]
    keys = [row["proof"] for row in expected]
    if mode == "select":
        print(*keys, sep="\n")
        return
    passed = sys.stdin.read(LIMIT)
    require(len(passed) < LIMIT and passed.splitlines() == keys, "成功した証明の一覧が分割と一致しない")
    with (Path(os.environ["RUNNER_TEMP"]) / RESULT).open("x", encoding="utf-8") as out:
        out.write(canonical(receipt(slot, binding(), expected)) + "\n")


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
