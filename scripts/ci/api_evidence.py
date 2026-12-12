"""全 API について kikizake の条項と sake の実装の検査を別々に表示する。"""

import argparse
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path
import re
import subprocess
import tomllib

from kikizake import OUT, ROOT, source

FORMAL = {"exhaustive", "kani", "lean", "tla"}


def entries(repo, path):
    for line in source(repo, "spec/" + path + ".txt").decode().splitlines():
        if line.strip() and not line.startswith("#"):
            yield line.split()


def model_evidence(repo):
    # 固定版の clause_files::FILES にある全条項を母集団にし、法則の無い条項も残す。
    # 一覧は build.rs が定数を生成する元なので、コンパイルされる条項と必ず一致する。
    registry = source(repo, "src/clause_files.rs").decode()
    files = re.findall(r'file!\("(\w+)"\)', registry)
    if not files or len(files) != registry.count('file!("'):
        raise ValueError("kikizake の仕様ファイル一覧を読めない")
    specs = {}
    for file in files:
        for name, status, separator, *_ in entries(repo, file):
            if name in specs or separator != "|" or status not in {"doc", "measured", "open", "assumed", "excluded"}:
                raise ValueError(f"{file}: 重複または不正な条項 {name}")
            specs[name] = (file, status)
    laws = defaultdict(set)
    for _, kind, *clauses in entries(repo, "laws"):
        # bitexact は参照計算とのビット単位の一致で、形式証明には数えない (kikizake 1826fd7f)。
        if kind not in FORMAL | {"native", "pbt", "bitexact"}:
            raise ValueError(f"未分類の検査: {kind}")
        for clause in clauses:
            if clause not in specs:
                raise ValueError(f"仕様に無い条項: {clause}")
            laws[clause].add(kind)
    settled = {c for c, (_, s) in specs.items() if s in {"doc", "measured"}}
    pending = {c for c in settled if not laws[c] & FORMAL}
    reach = {}
    for clause, limit in entries(repo, "sampled"):
        if clause in reach or limit not in {"sampled", "spec-only"}:
            raise ValueError(f"不正な適用範囲: {clause} {limit}")
        reach[clause] = limit
    if pending != {c for (c,) in entries(repo, "unproven")} or not reach.keys() <= settled - pending:
        raise ValueError("kikizake の法則と unproven / sampled の登録が一致しない")
    result = {}
    for name, (file, status) in specs.items():
        formal = ",".join(sorted(laws[name] & FORMAL)) or "-"
        other = ",".join(sorted(laws[name] - FORMAL)) or "-"
        # 制限の記載が無くても、各法則が検査する入力領域を越えた主張はしない。
        limit = "unproven" if name in pending else reach.get(name, "-")
        result[name] = (file, status, formal, other, limit)
    print(f"kikizake 全 {len(specs)} 条項、doc / measured {len(settled)}、うち形式検査の登録なし {len(pending)}、"
          f"モデルへの適用が標本のみ {list(reach.values()).count('sampled')}、仕様のみ {list(reach.values()).count('spec-only')}。")
    return result


@dataclass
class Api:
    # 実測例の追加と、実装が引き受ける契約の変更を区別する。
    contract: tuple
    checks: list = field(default_factory=list)

    def coverage(self):
        return {
            "kani": {c["kani"] for c in self.checks if c.get("kani")},
            "test": {c["test"] for c in self.checks if c.get("test")},
            "clauses": {clause for c in self.checks for clause in c["clauses"]},
        }


def implementation(read):
    # docs/apis.toml と docs/crt.toml を母集団にする。検査の無い API も省かない。
    apis = {}
    for file, key in [("apis", "api"), ("crt", "function")]:
        for row in tomllib.loads(read(f"{file}.toml"))[key]:
            name = row["module"] + "!" + row["name"]
            if name in apis:
                raise ValueError(f"重複した API: {name}")
            apis[name] = Api((row.get("args"), row["contract"], frozenset(row.get("unsupported", []))))
    tests = set(read("tests.txt").splitlines())
    harnesses = {}
    for line in read("proofs.tsv").splitlines():
        if line and not line.startswith("#"):
            name, bound, domain = line.split("\t")
            if not name.strip() or name in harnesses or not domain.strip() or int(bound) <= 0:
                raise ValueError(f"不正な証明の登録: {line}")
            harnesses[name] = f"unwind={bound}, {domain}"
    links = tomllib.loads(read("api-evidence.toml"))
    for link in links["check"]:
        test = link.get("test")
        harness = link.get("kani")
        names = link.pop("apis")
        if not isinstance(names, list) or not names or not (test or harness) or not isinstance(link["clauses"], list):
            raise ValueError(f"空の登録: {link}")
        if len(set(link["clauses"])) != len(link["clauses"]) or link.keys() - {"kani", "test", "domain", "clauses", "cases"}:
            raise ValueError(f"重複した条項または未知の欄: {link}")
        if "cases" in link and (not isinstance(link["cases"], int) or link["cases"] <= 0):
            raise ValueError(f"入力の件数が不正: {link}")
        if "test" in link and (not test or test not in tests or not link.get("domain", "").strip()):
            raise ValueError(f"検査名か範囲が不正: {link}")
        if "kani" in link and harness not in harnesses:
            raise ValueError(f"docs/proofs.tsv に無いハーネス: {harness}")
        for api in names:
            if api not in apis or link in apis[api].checks:
                raise ValueError(f"台帳に無い API または重複した登録: {api}")
            apis[api].checks.append(link)
    return apis, harnesses


def working_copy(name):
    return (ROOT / "docs" / name).read_text("utf-8")


def baseline(ref):
    # checkout せずに比較元の台帳だけを読む。履歴不足を空の台帳として扱わない。
    commit = subprocess.check_output(
        ["git", "rev-parse", "--verify", "--end-of-options", ref + "^{commit}"], cwd=ROOT
    ).decode().strip()

    def read(name):
        return subprocess.check_output(["git", "show", f"{commit}:docs/{name}"], cwd=ROOT).decode()

    return implementation(read)[0]


def artifact(link):
    # 検査はそれを実行する成果物 (Kani のハーネスかテスト) で同一視する。
    return link.get("kani") or link.get("test") or ""


def lint(current, previous):
    # 既存分も一度検査を登録したら、他の API で件数を埋め合わせることはできない。
    errors = []
    for api in sorted(previous.keys() - current.keys()):
        errors.append(f"{api}: API の登録自体が消えた")
    for api, entry in sorted(current.items()):
        old = previous.get(api)
        now = entry.coverage()
        if (old is None or old.contract != entry.contract) and not now["kani"]:
            errors.append(f"{api}: Kani の実装検査が未登録")
        if old is None:
            continue
        for kind, names in old.coverage().items():
            for name in sorted(names - now[kind]):
                errors.append(f"{api}: {kind} の登録が消えた ({name})")
        # 契約の変更は検査の見直しを要求する。無関係な検査が登録済みでも通過しない ——
        # 件数・範囲・条項・成果物のいずれかが変わらなければ失敗 (レビュー指摘 P1)。
        if old.contract != entry.contract and old.checks:
            def shape(checks):
                return sorted((artifact(c), c.get("cases"), c.get("domain", ""), tuple(c["clauses"])) for c in checks)
            if shape(old.checks) == shape(entry.checks):
                errors.append(f"{api}: 契約が変わったが検査の登録が変わっていない")
    # 入力領域の縮小は成果物ごとに検出する (ハーネス名を保ったまま絞る逃げを防ぐ)。
    def enumerated(checks_by_api):
        result = {}
        for entry in checks_by_api.values():
            for link in entry.checks:
                if "cases" in link:
                    result.setdefault(artifact(link), set()).add(link["cases"])
        return {k: v for k, v in result.items() if len(v) == 1}
    before, after = enumerated(previous), enumerated(current)
    for name in sorted(before.keys() & after.keys()):
        if max(after[name]) < max(before[name]):
            errors.append(f"{name}: 入力の件数が減った ({max(before[name])} → {max(after[name])})")
    if errors:
        raise ValueError("docs/api-evidence.toml の検査不足\n" + "\n".join(errors))


def report(repo, apis, harnesses):
    model = model_evidence(repo)
    related = defaultdict(set)
    rows = ["API\tkikizake clauses\tsake exhaustive test\ttest domain\tsake Kani harness\tKani domain"]
    for api, entry in sorted(apis.items()):
        if not entry.checks:
            rows.append("\t".join([api] + ["-"] * 5))
        for link in entry.checks:
            test = link.get("test")
            harness = link.get("kani")
            clauses = []
            for clause in link["clauses"]:
                if clause not in model:
                    raise ValueError(f"kikizake の仕様に無い条項: {clause}")
                _, status, formal, _, limit = model[clause]
                related[clause].add(api)
                clauses.append(f"{clause} ({status}, formal={formal}, limitation={limit})")
            rows.append("\t".join([api, " / ".join(clauses) or "-", test or "-", link.get("domain", "-"),
                                   harness or "-", harnesses.get(harness, "-")]))
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "api-evidence.tsv").write_text("\n".join(rows) + "\n", encoding="utf-8")
    clauses = ["clause\tfile\tstatus\tformal laws\tother tests\tmodel limitation\trelated sake APIs"]
    for name, values in sorted(model.items()):
        clauses.append("\t".join([name, *values, ",".join(sorted(related[name])) or "-"]))
    (OUT / "kikizake-clauses.tsv").write_text("\n".join(clauses) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo", type=Path, nargs="?", help="TSV を出力する場合の kikizake リポジトリ")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--base", help="新規 API と検査の後退を判定する Git の比較元。既定は HEAD")
    mode.add_argument("--strict", action="store_true", help="既存分を含め全 API の Kani 登録を要求")
    args = parser.parse_args()
    try:
        apis, harnesses = implementation(working_copy)
        if args.repo:
            report(args.repo.resolve(), apis, harnesses)
        linked = sum(bool(entry.checks) for entry in apis.values())
        kani = sum(bool(entry.coverage()["kani"]) for entry in apis.values())
        print(f"全 {len(apis)} API、検査の登録あり {linked}、未登録 {len(apis) - linked}。"
              f"Kani 登録あり {kani}、なし {len(apis) - kani}。登録数は証明済み件数を示さない。")
        lint(apis, {} if args.strict else baseline(args.base or "HEAD"))
    except (ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"api-evidence: {error}\n")
