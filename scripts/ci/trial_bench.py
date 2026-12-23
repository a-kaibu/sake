#!/usr/bin/env python3
"""実ゲームの体験版の継続ベンチ: `sake prof summary` の数を docs/trial-bench/<SHA-256 の頭>.tsv と照らす。

体験版は仮想の時計 (`sake prof run --virtual-clock`) で動かすので、同じビルドからは同じ数になる。届いた命令の数・
終わり方 (止まった API)・画面の数・翻訳と参照実行の数・資源の最大は全て照らし、違えば落ちる (増えても減っても。
互換が進んだら `--update` で基準を書き直し、差分を PR に残す。前に通っていた所より
手前の別の API で止まるなら後退なので、`--update` でも書き直さずに落ちる)。実時間 (time.*・*_wall*) と、取り込み表のうちまだ無い関数の
数 (missing.count) は照らさず、表に出すだけ。missing.count は動きによらず API の一覧だけで決まり、関数を一つ足す度に全ての
体験版の基準が変わって、開いている全ての PR と衝突していた。ゲストのメモリの量 (*guest_bytes) は、差が MEMORY_SLACK 以下なら
同じとみなす。どのプロセスにも読み込む sake 自身の DLL (kernelbase.dll) に関数を足すと、体験版の動きが同じでも全ての体験版で
ページの単位で動くため。照らす相手はいつも基準の数なので、少しずつ増えても合わせて MEMORY_SLACK を超えれば落ちる
(`--update` も、差がそれ以下の数は前の基準のまま残す)。番地がずれると動く PLACED と STEPS の数も、同じ形で小さい差だけを許す。

<選ぶ体験版> は、sha を空白で区切ったもの。空か ALL なら全て、SAMPLE は一番軽い SAMPLED 本 (scripts/ci/affected.py trials が決める)。

  trial_bench.py chosen <docs/trials.tsv> <基準のディレクトリ> <選ぶ体験版>
      選んだ体験版の sha を一行ずつ出す。
  trial_bench.py check <docs/trials.tsv> <基準のディレクトリ> <出力のディレクトリ> <選ぶ体験版> [--update]
      出力のディレクトリの <sha>.summary (summary の出力) と <sha>.seconds (実時間) を読み、基準と照らす。
      GITHUB_STEP_SUMMARY があれば、体験版ごとの表 (エンジン・年・終わり方・命令・画面・秒) をそこへ書く。
  trial_bench.py steps|cross <docs/trials.tsv> <基準のディレクトリ> <選ぶ体験版> <share>
      動かす行 (sha・codepage・命令の数・screen・exe) を、長くかかるものからタブ区切りで出す。steps は継続ベンチ、cross は参照実行器
      との比較で、命令の数はその欄を share で割った頭。cross は全ての行に 1 以上 steps 以下の数が要る (読めない行があれば落ちる)。
"""

import os
import sys

# ゲストのメモリの量の、同じとみなす差 (バイト)。一番小さい体験版の最大 (約 6.7 MB) の 1 %。
MEMORY_SLACK = 64 * 1024


def shown_only(key):
    """照らさない数 (実時間は機械で変わり、まだ無い関数の数は API の一覧だけで決まる)。"""
    return key.startswith("time.") or "_wall" in key or key == "missing.count"


# sake 自身の DLL と表の番地がずれると、体験版の動きが同じでもわずかに動く数 (番地で引く表の当たり外れと、実行の切れ目で決まる) の、同じとみなす
# 差 (基準に対する千分率)。
PLACED = {"stat.jit.calls": 5, "stat.jit.links": 5}
# 同じ理由で、翻訳したコードと通訳のどちらで動かすかが実行の切れ目で一、二命令ずつ移る数の、同じとみなす差 (命令の数)。
STEP_SLACK = 16
STEPS = {f"{scope}.{kind}" for scope in ("growth", "peak", "stat.jit") for kind in ("compiled", "interpreted")} | {"stat.jit.optimized_steps", "stat.fallback.short"}


def same(key, expected, got):
    """基準の数と測った数が同じか。ゲストのメモリの量は MEMORY_SLACK まで、PLACED の数は基準の千分のいくつか、STEPS の数は STEP_SLACK までの差を同じとみなす。"""
    if key in STEPS and expected.isdigit() and got.isdigit():
        return abs(int(expected) - int(got)) <= STEP_SLACK
    if key in PLACED and expected.isdigit() and got.isdigit():
        return abs(int(expected) - int(got)) * 1000 <= int(expected) * PLACED[key]
    if key.endswith("guest_bytes") and expected.isdigit() and got.isdigit():
        return abs(int(expected) - int(got)) <= MEMORY_SLACK
    return expected == got


def settled(before, got):
    """書き直す基準。前の基準と同じとみなす数は前のまま残す。"""
    return {key: before[key] if key in before and same(key, before[key], value) else value for key, value in got.items()}


def parse_summary(text):
    """`名前 値` の行を辞書にする (値は空白を含みうる: end の行)。"""
    values = {}
    for line in text.splitlines():
        if not line.strip():
            continue
        key, _, value = line.partition(" ")
        values[key] = value
    return values


def gated(values):
    return {key: value for key, value in values.items() if not shown_only(key)}


def read_table(path):
    table = {}
    with open(path, encoding="utf-8") as file:
        for line in file:
            line = line.rstrip("\n")
            if not line or line.startswith("#"):
                continue
            key, _, value = line.partition("\t")
            table[key] = value
    return table


def write_table(path, values):
    with open(path, "w", encoding="utf-8") as file:
        file.write("# 数\t値 (scripts/ci/trial_bench.py check --update が書く。仮想の時計で動かした sake prof summary)\n")
        for key in sorted(values):
            file.write(f"{key}\t{values[key]}\n")


def compare(expected, got):
    """違いの説明の一覧 (同じなら空)。"""
    problems = []
    for key in sorted(set(expected) | set(got)):
        if key not in got:
            problems.append(f"{key}: 基準 {expected[key]}、測った数に無い")
        elif key not in expected:
            problems.append(f"{key}: 基準に無い (測った数 {got[key]})")
        elif not same(key, expected[key], got[key]):
            problems.append(f"{key}: 基準 {expected[key]} → {got[key]}")
    return problems


def went_back(expected, got):
    """基準より少ない命令で、基準と違う扱わない使い方に当たって止まるようになったか。"""
    ends = expected.get("end"), got.get("end", "")
    steps = [values.get("steps.total", "") for values in (expected, got)]
    if not all(text.isdigit() for text in steps):
        return False
    return ends[1].startswith("Unsupported(") and ends[0] != ends[1] and int(steps[1]) < int(steps[0])


def read_trials(path):
    """docs/trials.tsv の行 (sha・codepage・steps・engine・year・exe・layer・cross・screen・about)。"""
    rows = []
    with open(path, encoding="utf-8") as file:
        for line in file:
            line = line.rstrip("\n")
            if not line or line.startswith("#"):
                continue
            fields = line.split("\t")
            if len(fields) != 10:
                raise ValueError(f"{path}: 欄が 10 でない行: {line}")
            sha, codepage, steps, engine, year, exe, layer, cross, screen, about = fields
            steps, cross = whole(path, sha, "steps", steps), whole(path, sha, "cross", cross)
            if cross > steps:
                raise ValueError(f"{path}: {sha} の cross ({cross}) が steps ({steps}) より多い")
            rows.append({"sha": sha, "codepage": codepage, "steps": steps, "engine": engine, "year": year, "exe": exe, "layer": layer, "cross": cross, "screen": screen, "about": about})
    return rows


def whole(path, sha, name, text):
    """欄 name を 1 以上の命令数として読む (体験版を比べずに済ませる値は無い)。"""
    if not text.isdigit() or int(text) == 0:
        raise ValueError(f"{path}: {sha} の {name} が 1 以上の命令数でない: {text}")
    return int(text)


def longest_first(trials, baselines):
    """体験版を、基準の表で翻訳したコードを呼ぶ数の多いものから並べる (この数は動かす時間の順にほぼ従う。長いものが最後に残ると、
    他の CPU が空いたまま待つ)。"""
    def calls(trial):
        path = os.path.join(baselines, f"{trial['sha']}.tsv")
        return int(read_table(path).get("stat.jit.calls", 0)) if os.path.exists(path) else 0
    return sorted(trials, key=lambda trial: -calls(trial))


# 選び方だけを変えたとき (台本や照らし方の変更) に、仕掛けが動くことを確かめる体験版の数。
SAMPLED = 2
SAMPLE = "SAMPLE"


def chosen(trials, baselines, only):
    """`only` (空白で区切った sha。空か ALL なら全て、SAMPLE は一番軽い SAMPLED 本) の選ぶ体験版。"""
    names = set(only.split())
    if not names or "ALL" in names:
        return trials
    if SAMPLE in names:
        names |= {trial["sha"] for trial in longest_first(trials, baselines)[-SAMPLED:]}
    if unknown := names - {SAMPLE} - {trial["sha"] for trial in trials}:
        raise ValueError(f"docs/trials.tsv に無い体験版: {' '.join(sorted(unknown))}")
    return [trial for trial in trials if trial["sha"] in names]


def rows(trials, steps, share=1):
    """動かす行 (sha・codepage・命令の数・screen・exe) をタブ区切りで。命令の数は `steps` の欄 (steps か cross) を share で割った頭。"""
    return [f"{t['sha']}\t{t['codepage']}\t{max(t[steps] // share, 1)}\t{t['screen']}\t{t['exe']}" for t in trials]


def check(trials, baselines, outputs, update):
    failed = False
    lines = ["| 体験版 | エンジン | 年 | 終わり方 | 命令 | 画面 | まだ無い関数 | 秒 |", "| --- | --- | --- | --- | --- | --- | --- | --- |"]
    for trial in trials:
        sha = trial["sha"]
        summary_path = os.path.join(outputs, f"{sha}.summary")
        if not os.path.exists(summary_path):
            print(f"FAIL      {sha}: 測った数が無い ({summary_path})", file=sys.stderr)
            failed = True
            continue
        with open(summary_path, encoding="utf-8") as file:
            values = parse_summary(file.read())
        seconds_path = os.path.join(outputs, f"{sha}.seconds")
        seconds = open(seconds_path, encoding="utf-8").read().strip() if os.path.exists(seconds_path) else "?"
        lines.append(f"| {sha} {trial['about']} | {trial['engine']} | {trial['year']} | {values.get('end', '?')} | {values.get('steps.total', '?')} | {values.get('frames', '?')} | {values.get('missing.count', '?')} | {seconds} |")
        baseline = os.path.join(baselines, f"{sha}.tsv")
        got = gated(values)
        before = read_table(baseline) if os.path.exists(baseline) else {}
        if update and went_back(before, got):
            print(f"FAIL      {sha}: 前より手前で止まる ({before['steps.total']} → {got['steps.total']} 命令、{got['end']})。前に通っていた使い方を断っているので直す (前の数が誤りなら {baseline} を消してから書き直す)", file=sys.stderr)
            failed = True
            continue
        if update:
            write_table(baseline, settled(before, got))
            print(f"updated   {baseline}")
            continue
        if not os.path.exists(baseline):
            print(f"FAIL      {sha}: 基準 {baseline} が無い (trial_bench.py check --update で作る)", file=sys.stderr)
            failed = True
            continue
        problems = compare(read_table(baseline), got)
        if problems:
            failed = True
            print(f"FAIL      {sha} {trial['engine']} の数が基準と違う (互換や速さが変わったなら --update で書き直す):", file=sys.stderr)
            for problem in problems:
                print(f"            {problem}", file=sys.stderr)
        else:
            print(f"ok        {sha} {trial['engine']} {values.get('end', '?')} ({values.get('steps.total', '?')} 命令、{seconds} 秒)")
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as file:
            file.write("## 体験版の継続ベンチ\n\n" + "\n".join(lines) + "\n")
    return 1 if failed else 0


def main(argv):
    update = "--update" in argv
    args = [arg for arg in argv if arg != "--update"]
    if len(args) == 4 and args[0] == "chosen":
        print("\n".join(trial["sha"] for trial in chosen(read_trials(args[1]), args[2], args[3])))
        return 0
    if len(args) == 5 and args[0] in ("steps", "cross"):
        print("\n".join(rows(longest_first(chosen(read_trials(args[1]), args[2], args[3]), args[2]), args[0], int(args[4]))))
        return 0
    if len(args) != 5 or args[0] != "check":
        print(__doc__, file=sys.stderr)
        return 2
    return check(chosen(read_trials(args[1]), args[2], args[4]), args[2], args[3], update)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
