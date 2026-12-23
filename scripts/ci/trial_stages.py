#!/usr/bin/env python3
"""体験版が題名の画面まで動くかを、`sake prof run --scenes` の報告から決めて台帳と照らす。

docs/trial-scenes/<sha>/plan.txt の最後の画面 (Windows 実機の記録と同じ題名の画面) に着けば title、着かなければ none。
台帳 docs/trial-stages.tsv は体験版ごとの今の段を持ち、title だったものが着かなくなれば失敗する。
判定しない体験版 (excluded.txt を置いたもの) は台帳に載せず、合格にも不合格にも数えない。title は本編が動くことを示さない。

  trial_stages.py check <docs/trials.tsv> <docs/trial-scenes> <結果のディレクトリ> <docs/trial-stages.tsv> <基準のディレクトリ> <選ぶ体験版> [--update]
      結果のディレクトリは <sha>/report.txt を持つ。GITHUB_STEP_SUMMARY があれば表も書く。<選ぶ体験版> (scripts/ci/trial_bench.py) の
      ほかの体験版は照らさず、台帳の行もそのまま残す
"""

import os
import re
import sys

import trial_bench
import trial_scenes

LABELS = {"none": "題名の画面の前", "title": "題名の画面"}
LEVELS = tuple(LABELS)


def reached(steps, report):
    """報告のテキストから、届いた段。"""
    arrived = {line.split()[1] for line in report.splitlines() if re.fullmatch(r"arrive \S+ [0-9]+", line)}
    return "title" if steps[-1]["name"] in arrived else "none"


def stopped(report):
    """報告の、着いた画面の後の行 (どこで何を待って、どう終わったか)。"""
    return "; ".join(line for line in report.splitlines() if not re.fullmatch(r"arrive \S+ [0-9]+", line))


def read_ledger(path):
    rows = {}
    with open(path, encoding="utf-8") as file:
        for line in file:
            if line.startswith("#") or not line.strip():
                continue
            sha, level = line.rstrip("\n").split("\t")
            if level not in LEVELS or sha in rows:
                raise ValueError(f"{path}: 読めない行: {line!r}")
            rows[sha] = level
    return rows


def write_ledger(path, levels):
    with open(path, "w", encoding="utf-8", newline="\n") as file:
        file.write("# 体験版ごとに今届いている段 (none・title)。TRIALS_STAGES=true TRIAL_STAGES_UPDATE=1 scripts/ci/trials.sh で書き直す\n")
        file.writelines(f"{sha}\t{level}\n" for sha, level in levels.items())


def verdict(want, got):
    """台帳の段と届いた段から、(印, 失敗か)。"""
    if want is None:
        return "台帳に無い", True
    gap = LEVELS.index(got) - LEVELS.index(want)
    return ("後退", True) if gap < 0 else ("前進", False) if gap else ("同じ", False)


def check(trials_path, scenes, outputs, ledger_path, baselines, only, update):
    listed = trial_bench.read_trials(trials_path)
    judged = [trial for trial in listed if not trial_scenes.excluded(os.path.join(scenes, trial["sha"]))]
    chosen = {trial["sha"] for trial in trial_bench.chosen(listed, baselines, only)}
    trials = [trial for trial in judged if trial["sha"] in chosen]
    reports, levels = {}, {}
    incomplete = []
    for trial in trials:
        sha = trial["sha"]
        try:
            reports[sha] = trial_scenes.read(os.path.join(outputs, sha, "report.txt"))
        except FileNotFoundError:
            incomplete.append(sha)
            continue
        lines = reports[sha].splitlines()
        # shots.rs は台本の状態と実行の終わり方を最後に必ず書く。
        # trials.sh は timeout の終了状態 124 の場合だけ実時間の上限を書く。
        # どちらでもない報告は測定の欠落で、none として受理しない。
        timed_out = (len(lines) == 1
                     and re.fullmatch(r"late 実時間の上限 [1-9][0-9]*(?:\.[0-9]+)? 秒で止めた", lines[0]))
        complete = (len(lines) >= 2
                    and (lines[-2] == "done" or lines[-2].startswith(("late ", "waiting ")))
                    and (lines[-1] == "exited" or re.fullmatch(r"stopped .+ \([0-9]+ 命令\)", lines[-1])))
        if not complete and not timed_out:
            incomplete.append(sha)
            continue
        levels[sha] = reached(trial_scenes.parse(trial_scenes.read(os.path.join(scenes, sha, "plan.txt"))), reports[sha])
    if incomplete:
        print(f"FAIL      測定の報告が無いか途中で終わった: {' '.join(incomplete)}", file=sys.stderr)
        return 1
    if update:
        kept = {} if len(trials) == len(judged) else read_ledger(ledger_path)
        write_ledger(ledger_path, {trial["sha"]: levels.get(trial["sha"], kept.get(trial["sha"])) for trial in judged if trial["sha"] in levels or trial["sha"] in kept})
    ledger = read_ledger(ledger_path)
    table, failed = ["| 体験版 | エンジン | 台帳 | 今 | | 止まった所 |", "| --- | --- | --- | --- | --- | --- |"], False
    for trial in trials:
        sha = trial["sha"]
        want, got = ledger.get(sha), levels[sha]
        mark, bad = verdict(want, got)
        failed = failed or bad
        label = LABELS.get(want, "-")
        why = stopped(reports[sha])
        print(f"{'FAIL' if bad else 'ok  '}      {sha} {mark}: {label} → {LABELS[got]} ({why})", file=sys.stderr if bad else sys.stdout)
        cell = why.replace("|", "\\|")
        table.append(f"| {sha} | {trial['engine']} | {label} | {LABELS[got]} | {mark} | {cell} |")
    extra = sorted(set(ledger) - {trial["sha"] for trial in judged})
    if extra:
        print(f"FAIL      台帳に体験版でない行: {' '.join(extra)}", file=sys.stderr)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as file:
            file.write("\n".join(table) + "\n")
    return 1 if failed or extra else 0


def main(argv):
    update = argv[-1:] == ["--update"]
    words = argv[:-1] if update else argv
    if len(words) == 7 and words[0] == "check":
        return check(*words[1:], update)
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
