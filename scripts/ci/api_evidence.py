"""全 API について kikizake の条項と sake の実装の検査を別々に表示する。"""

import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from pathlib import Path
import re
import subprocess
import tomllib

from kikizake import OUT, ROOT, source

FORMAL = {"exhaustive", "kani", "lean", "tla"}


def entries(repo, path):
    for line in source(repo, "spec/" + path + ".txt").decode().split("\n"):
        if line.strip() and not line.startswith("#"):
            yield line.split()


def model_evidence(repo):
    # 固定版の spec::FILES (src/clause_files.rs) にある全条項を母集団にし、法則の無い条項も残す。
    registry = source(repo, "src/clause_files.rs").decode()
    files = re.findall(r'(?m)^    file!\("(\w+)"\),$', registry)
    if not files or len(files) != registry.count('file!('):
        raise ValueError("kikizake の仕様ファイル一覧を読めない")
    specs = {}
    for file in files:
        for name, status, separator, *_ in entries(repo, file):
            if name in specs or separator != "|" or status not in {"doc", "measured", "open", "assumed", "excluded"}:
                raise ValueError(f"{file}: 重複または不正な条項 {name}")
            specs[name] = (file, status)
    laws = defaultdict(set)
    for _, kind, *rest in entries(repo, "laws"):
        # `|` の後は、数え上げた範囲の説明。
        clauses = rest[:rest.index("|")] if "|" in rest else rest
        if kind not in FORMAL | {"bitexact", "native", "pbt"}:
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


# @test(..) は検査の在処で、契約の文面ではない。試験の改名・統合で契約が変わったことにしない。
TEST_MARK = re.compile(r"\s*@test\([^)]*\)")


def wording(contract):
    return TEST_MARK.sub("", contract).strip()


CASE_ROW = re.compile(r'^\s*(\w+) = "((?:[^"\\]|\\.)*)",$')
CASE_HEAD = re.compile(r'^\s*(\w+Case)(?:, \w+)? \{$')


def case_texts(sources):
    # 扱わない使い方の列挙子 (`XCase::名前`) から説明の文へ。台帳は列挙子の名前で書くので、比べるときは文にそろえる
    # (列挙子の改名や DLL の付け替えだけなら、引き受ける契約は変わっていない)。
    texts = {}
    for text in sources:
        current = None
        for line in text.splitlines():
            head = CASE_HEAD.match(line)
            row = CASE_ROW.match(line)
            if head:
                current = head.group(1)
            elif line.strip() == "}":
                current = None
            elif current and row:
                texts[f"{current}::{row.group(1)}"] = row.group(2)
    return texts


def implementation(read, sources=()):
    # docs/apis.toml と docs/crt.toml を母集団にする。検査の無い API も省かない。
    texts = case_texts(sources)
    apis = {}
    for file, key in [("apis", "api"), ("crt", "function")]:
        for row in tomllib.loads(read(f"{file}.toml"))[key]:
            name = row["module"] + "!" + row["name"]
            if name in apis:
                raise ValueError(f"重複した API: {name}")
            apis[name] = Api((wording(row["contract"]), frozenset(texts.get(case, case) for case in row.get("unsupported", []))))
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
        if len(set(link["clauses"])) != len(link["clauses"]) or link.keys() - {"kani", "test", "domain", "clauses"}:
            raise ValueError(f"重複した条項または未知の欄: {link}")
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


def working_cases():
    return [path.read_text("utf-8") for path in sorted((ROOT / "crates/sake/src/win").rglob("cases.rs"))]


def baseline(ref):
    # checkout せずに比較元の台帳だけを読む。履歴不足を空の台帳として扱わない。
    commit = subprocess.check_output(
        ["git", "rev-parse", "--verify", "--end-of-options", ref + "^{commit}"], cwd=ROOT
    ).decode().strip()

    def read(name):
        return subprocess.check_output(["git", "show", f"{commit}:docs/{name}"], cwd=ROOT).decode()

    listed = subprocess.check_output(["git", "ls-tree", "-r", "--name-only", commit, "crates/sake/src/win"], cwd=ROOT).decode()
    sources = [subprocess.check_output(["git", "show", f"{commit}:{path}"], cwd=ROOT).decode()
               for path in listed.splitlines() if path.endswith("/cases.rs")]
    return implementation(read, sources)[0]


def identity(kind, name):
    # 試験は binary と関数の名前で同じものとみなす。モジュールの改名・移動 (win::user → win::user32) では消えたことにしない。
    if kind != "test":
        return name
    binary, _, path = name.partition(" ")
    return (binary, path.rsplit("::", 1)[-1])


# 証明の対象の関数そのものを消したハーネス。ここに名前と訳を書いたものだけ、登録が消えてよい。
# 同じ名前が docs/proofs.tsv に残っていれば誤りにする (生きている証明は外せない)。
RETIRED = {
    "ole_picture_coefficients": "OleLoadPicture の自前の JPEG 復号 (差の符号の戻し) を zune-jpeg に替えた",
    "ole_picture_samples": "OleLoadPicture の自前の JPEG 復号 (逆 DCT の後の切り詰め) を zune-jpeg に替えた",
}


def lint(current, previous, harnesses=()):
    # 既存分も一度検査を登録したら、他の API で件数を埋め合わせることはできない。
    errors = [f"{name}: 外したハーネスが docs/proofs.tsv に残っている" for name in sorted(RETIRED.keys() & set(harnesses))]
    for api, entry in sorted(current.items()):
        old = previous.get(api)
        now = entry.coverage()
        if (old is None or old.contract != entry.contract) and not now["kani"]:
            errors.append(f"{api}: Kani の実装検査が未登録")
        if old is None:
            continue
        for kind, names in old.coverage().items():
            # 一致する検査を先に対応させる。改名も一対一で対応させ、同じ関数名の別の検査を
            # 何度も使って消えた検査を埋め合わせない。
            renamed = Counter(identity(kind, name) for name in now[kind] - names)
            gone = names - now[kind] - (RETIRED.keys() if kind == "kani" else set())
            for name in sorted(gone):
                key = identity(kind, name)
                if renamed[key]:
                    renamed[key] -= 1
                else:
                    errors.append(f"{api}: {kind} の登録が消えた ({name})")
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


def self_test():
    # 改名だけなら消えたことにせず、関数が消えれば検出する。
    class Fake:
        def __init__(self, tests):
            self.contract = "c"
            self.tests = set(tests)

        def coverage(self):
            return {"kani": {"proof"}, "test": self.tests, "clauses": set()}

    old = {"user32!SetRect": Fake(["sake win::user::geometry_tests::exhaustive_rect_sets"])}
    lint({"user32!SetRect": Fake(["sake win::user32::geometry_tests::exhaustive_rect_sets"])}, old, {})
    for broken in (["sake win::user32::geometry_tests::exhaustive_rect_unions"], ["other win::user::geometry_tests::exhaustive_rect_sets"]):
        try:
            lint({"user32!SetRect": Fake(broken)}, old, {})
        except ValueError:
            continue
        raise ValueError(f"自己試験: 消えた試験 {broken} を検出しない")
    # 外してよいのは一覧にあるハーネスだけで、生きている証明は一覧にあっても誤り。
    retired = next(iter(RETIRED))
    kept = {"user32!SetRect": Fake([])}
    before = {"user32!SetRect": Fake([])}
    before["user32!SetRect"].coverage = lambda: {"kani": {"proof", retired}, "test": set(), "clauses": set()}
    lint(kept, before, {})
    for proofs, previous in (({retired: ""}, before), ({}, {"user32!SetRect": Fake(["sake a::gone"])})):
        try:
            lint(kept, previous, proofs)
        except ValueError:
            continue
        raise ValueError("自己試験: 外してはいけない検査を見落とす")
    # @test の付け替えは契約の変更ではないが、文面の変更は変更として残る。
    marked = "描く @test(sake::d3d7idx d3d7idx::the_d3d7idx_scenario_matches_windows)"
    if wording(marked) != wording("描く @test(sake::guests d3d7idx::the_default_host_matches_windows)"):
        raise ValueError("自己試験: @test の付け替えを契約の変更とみなす")
    if wording(marked) == wording("描かない @test(sake::d3d7idx d3d7idx::the_d3d7idx_scenario_matches_windows)"):
        raise ValueError("自己試験: 契約の文面の変更を見落とす")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo", type=Path, nargs="?", help="TSV を出力する場合の kikizake リポジトリ")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--base", help="新規 API と検査の後退を判定する Git の比較元。既定は HEAD")
    mode.add_argument("--strict", action="store_true", help="既存分を含め全 API の Kani 登録を要求")
    args = parser.parse_args()
    try:
        self_test()
        apis, harnesses = implementation(working_copy, working_cases())
        if args.repo:
            report(args.repo.resolve(), apis, harnesses)
        linked = sum(bool(entry.checks) for entry in apis.values())
        kani = sum(bool(entry.coverage()["kani"]) for entry in apis.values())
        print(f"全 {len(apis)} API、検査の登録あり {linked}、未登録 {len(apis) - linked}。"
              f"Kani 登録あり {kani}、なし {len(apis) - kani}。登録数は証明済み件数を示さない。")
        lint(apis, {} if args.strict else baseline(args.base or "HEAD"), harnesses)
    except (ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"api-evidence: {error}\n")
