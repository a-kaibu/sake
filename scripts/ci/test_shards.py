"""Linux CI の試験をコンパイルから分け、同じ実行で走った試験の集合を照合する。"""

import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]
PLAN = ROOT / "scripts/ci/test_shards.toml"
LEDGER = ROOT / "docs/tests.txt"
SLOTS = range(4)
PREFIX = "sake-test"
RESULT = "sake-test-receipt.json"
PHASES = (
    ["examples", "nextest", "doctests"],
    ["nextest"],
    ["node-wasm", "nextest"],
    ["nextest"],
)


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def unique_keys(pairs):
    out = {}
    for key, value in pairs:
        require(key not in out, "JSON キーが重複")
        out[key] = value
    return out


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True)


def read_plan():
    data = tomllib.loads(PLAN.read_text(encoding="utf-8"))
    require(data.keys() == {"targets"}, "分割計画の項目が不正")
    groups = data["targets"]
    require(isinstance(groups, list) and len(groups) == len(SLOTS), "4 分割の計画が必要")
    owners = {}
    for slot, group in enumerate(groups):
        require(isinstance(group, list) and group, "空の分割")
        for target in group:
            require(isinstance(target, str) and re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]*", target),
                    "試験ターゲット名が不正")
            require(target not in owners, f"試験ターゲットが重複: {target}")
            owners[target] = slot
    require(owners.get("ssa") == 1 and owners.get("node") == 2, "ソルバまたは Node の配置が不正")

    expected = [set() for _ in SLOTS]
    seen = set()
    for name in LEDGER.read_text(encoding="utf-8").splitlines():
        if not name.strip():
            continue
        name = name.strip()
        binary, sep, case = name.partition(" ")
        require(bool(binary and sep and case) and name not in seen, "試験台帳が不正または重複")
        seen.add(name)
        expected[owners.get(binary.rsplit("::", 1)[-1], 0)].add(name)
    require(all(expected), "試験台帳に空の分割がある")
    return groups, owners, expected


def selection(slot, plan, metadata=None):
    groups, owners, expected = plan
    if metadata is None:
        metadata = json.loads(command("cargo", "metadata", "--no-deps",
                                      "--locked", "--format-version", "1"))
    workspace = set(metadata["workspace_members"])
    targets = {}
    unit_kinds = {"lib", "rlib", "cdylib", "dylib", "staticlib", "proc-macro", "bin"}
    for package in metadata["packages"]:
        if package["id"] not in workspace:
            continue
        for target in package["targets"]:
            kind = set(target["kind"])
            if kind == {"test"}:
                name = target["name"]
                require(target["test"] and name not in targets, f"結合試験ターゲットが不正または重複: {name}")
                targets[name] = f"{package['name']}::{name}"
            elif target["test"]:
                require(kind <= unit_kinds, "新しい試験ターゲットの種類を分割計画に追加する必要がある")
    coverage(set(targets), set(owners), "Cargo の結合試験ターゲット")
    inventory = {binary: owners[name] for name, binary in targets.items()}
    for i, names in enumerate(expected):
        for name in names:
            binary = name.partition(" ")[0]
            if binary in inventory:
                require(inventory[binary] == i, f"試験バイナリの配置が不正: {binary}")
            else:
                require(i == 0, f"Cargo にない試験バイナリ: {binary}")
    args = ["--lib", "--bins"] if slot == 0 else []
    for target in groups[slot]:
        args.extend(("--test", target))
    return args


def coverage(actual, expected, title):
    missing = sorted(expected - actual)
    extra = sorted(actual - expected)
    require(not missing and not extra, f"{title}: 不足 {len(missing)} {missing[:4]}、余分 {len(extra)}")


def case_names(cases):
    require(isinstance(cases, list) and all(isinstance(s, str) for s in cases), "試験名の一覧が不正")
    names = set(cases)
    require(len(names) == len(cases), "同じ試験が二度走った")
    return names


def read_junit(path):
    rows = ET.parse(path).getroot().iter("testcase")
    cases = []
    for row in rows:
        binary, name = row.get("classname"), row.get("name")
        require(bool(binary and name), "JUnit の試験名がない")
        require(not any(row.find(k) is not None for k in ("error", "failure", "skipped")),
                "JUnit に失敗またはスキップされた試験がある")
        cases.append(f"{binary} {name}")
    return case_names(cases)


def binding():
    sha = os.environ["GITHUB_SHA"]
    require(re.fullmatch(r"[0-9a-f]{40}", sha) and command("git", "rev-parse", "HEAD").strip() == sha,
            "checkout がワークフローのコミットと違う")
    run = os.environ["GITHUB_RUN_ID"]
    attempt = os.environ["GITHUB_RUN_ATTEMPT"]
    require(all(re.fullmatch(r"[1-9][0-9]*", s) for s in (run, attempt)), "GitHub Actions の実行番号が不正")
    return {
        "version": 1,
        "checkout": sha,
        "run": run,
        "attempt": attempt,
        "plan": hashlib.sha256(PLAN.read_bytes()).hexdigest(),
        "ledger": hashlib.sha256(LEDGER.read_bytes()).hexdigest(),
    }


def receipt(slot, identity, passed):
    return {"shard": slot, "binding": identity, "phases": PHASES[slot], "passed": sorted(passed)}


def artifact_name(slot, identity):
    return f"{PREFIX}-{identity['run']}-{identity['attempt']}-{slot}"


def verify(folder, identity, expected, upstream):
    require(upstream == "success", "4 分割のジョブがすべて成功していない")
    names = {artifact_name(slot, identity) for slot in SLOTS}
    require(folder.is_dir() and not folder.is_symlink(), "試験結果の一覧がない")
    coverage({p.name for p in folder.iterdir()}, names, "分割結果")
    seen = set()
    for slot in SLOTS:
        directory = folder / artifact_name(slot, identity)
        require(directory.is_dir() and not directory.is_symlink(), "分割結果のディレクトリが不正")
        coverage({p.name for p in directory.iterdir()}, {RESULT}, "分割結果ファイル")
        path = directory / RESULT
        require(path.is_file() and not path.is_symlink() and path.stat().st_size <= 1024 * 1024,
                "分割結果ファイルが不正")
        row = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_keys)
        require(isinstance(row, dict) and row.keys() == {"shard", "binding", "phases", "passed"},
                "分割結果の項目が不正")
        require(type(row["shard"]) is int and row["shard"] == slot, "分割番号が違う")
        identity_record = row["binding"]
        require(isinstance(identity_record, dict) and type(identity_record.get("version")) is int
                and identity_record == identity, "分割結果の実行・コミット・台帳が違う")
        require(row["phases"] == PHASES[slot], "分割で必要な工程が足りない")
        passed = case_names(row["passed"])
        coverage(passed, expected[slot], f"分割 {slot} の試験")
        require(seen.isdisjoint(passed), "分割をまたぐ重複")
        seen.update(passed)
    coverage(seen, set().union(*expected), "全分割の試験")
    return len(seen)


def main(args):
    require(len(args) == 2 and args[0] in ("select", "write", "verify"),
            "usage: test_shards.py select|write SHARD; test_shards.py verify DIRECTORY")
    subcommand, value = args
    plan = read_plan()
    if subcommand == "verify":
        n = verify(Path(value), binding(), plan[2], os.environ["TEST_SHARDS_RESULT"])
        print(f"4 分割の試験が台帳と一致: {n} 件、飛ばした試験 0 件")
        return
    require(value in ("0", "1", "2", "3"), "分割番号が不正")
    slot = int(value)
    if subcommand == "select":
        print(*selection(slot, plan), sep="\n")
        return
    cases = read_junit(ROOT / "target/nextest/ci/junit.xml")
    coverage(cases, plan[2][slot], f"分割 {slot} の試験")
    with (Path(os.environ["RUNNER_TEMP"]) / RESULT).open("x", encoding="utf-8") as out:
        json.dump(receipt(slot, binding(), cases), out, ensure_ascii=False, separators=(",", ":"))
        out.write("\n")


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except (OSError, ValueError, KeyError, ET.ParseError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
