"""全 API について kikizake の条項と sake の実装の検査を別々に表示する。"""

from collections import defaultdict
from pathlib import Path
import re
import sys
import tomllib

from kikizake import OUT, ROOT, source

FORMAL = {"exhaustive", "kani", "lean", "tla"}


def entries(repo, path):
    for line in source(repo, "spec/" + path + ".txt").decode().splitlines():
        if line.strip() and not line.startswith("#"):
            yield line.split()


def model_evidence(repo):
    # 固定版の spec::FILES にある全条項を母集団にし、法則の無い条項も残す。
    registry = source(repo, "src/spec.rs").decode()
    files = re.findall(r'include_str!\("\.\./spec/(\w+)\.txt"\)', registry)
    if not files or len(files) != registry.count('include_str!("../spec/'):
        raise ValueError("kikizake の仕様ファイル一覧を読めない")
    specs = {}
    for file in files:
        for name, status, separator, *_ in entries(repo, file):
            if name in specs or separator != "|" or status not in {"doc", "measured", "open", "assumed", "excluded"}:
                raise ValueError(f"{file}: 重複または不正な条項 {name}")
            specs[name] = (file, status)
    laws = defaultdict(set)
    for _, kind, *clauses in entries(repo, "laws"):
        if kind not in FORMAL | {"native", "pbt"}:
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


def report(repo):
    # docs/apis.toml と docs/crt.toml を母集団にする。検査の無い API も省かない。
    docs = ROOT / "docs"
    apis = {}
    for file, key in [("apis", "api"), ("crt", "function")]:
        for row in tomllib.loads((docs / f"{file}.toml").read_text("utf-8"))[key]:
            name = row["module"] + "!" + row["name"]
            if name in apis:
                raise ValueError(f"重複した API: {name}")
            apis[name] = []
    tests = set((docs / "tests.txt").read_text("utf-8").splitlines())
    harnesses = {}
    for line in (docs / "proofs.tsv").read_text("utf-8").splitlines():
        if line and not line.startswith("#"):
            name, bound, domain = line.split("\t")
            if name in harnesses or not domain.strip() or int(bound) <= 0:
                raise ValueError(f"不正な証明の登録: {line}")
            harnesses[name] = f"unwind={bound}, {domain}"
    model = model_evidence(repo)
    related = defaultdict(set)
    links = tomllib.loads((docs / "api-evidence.toml").read_text("utf-8"))
    for link in links["check"]:
        test = link.get("test")
        harness = link.get("kani")
        if not link["apis"] or not (test or harness):
            raise ValueError(f"空の登録: {link}")
        if test and (test not in tests or not link["domain"].strip()):
            raise ValueError(f"検査名か範囲が不正: {link}")
        if harness and harness not in harnesses:
            raise ValueError(f"docs/proofs.tsv に無いハーネス: {harness}")
        # 条項ごとのモデルの証拠と、API の一部に対する実装の検査は別の列にする。
        clauses = []
        for clause in link["clauses"]:
            if clause not in model:
                raise ValueError(f"kikizake の仕様に無い条項: {clause}")
            _, status, formal, _, limit = model[clause]
            related[clause].update(link["apis"])
            clauses.append(f"{clause} ({status}, formal={formal}, limitation={limit})")
        fields = [" / ".join(clauses) or "-", test or "-", link.get("domain", "-"),
                  harness or "-", harnesses.get(harness, "-")]
        for api in link["apis"]:
            if api not in apis or fields in apis[api]:
                raise ValueError(f"台帳に無い API または重複した登録: {api}")
            apis[api].append(fields)
    rows = ["API\tkikizake clauses\tsake exhaustive test\ttest domain\tsake Kani harness\tKani domain"]
    for api, checks in sorted(apis.items()):
        for fields in checks or [["-"] * 5]:
            rows.append("\t".join([api, *fields]))
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "api-evidence.tsv").write_text("\n".join(rows) + "\n", encoding="utf-8")
    clauses = ["clause\tfile\tstatus\tformal laws\tother tests\tmodel limitation\trelated sake APIs"]
    for name, values in sorted(model.items()):
        clauses.append("\t".join([name, *values, ",".join(sorted(related[name])) or "-"]))
    (OUT / "kikizake-clauses.tsv").write_text("\n".join(clauses) + "\n", encoding="utf-8")
    linked = sum(map(bool, apis.values()))
    print(f"全 {len(apis)} API、検査の登録あり {linked}、未登録 {len(apis) - linked}。登録数は証明済み件数を示さない。")


if __name__ == "__main__":
    report(Path(sys.argv[1]).resolve())
