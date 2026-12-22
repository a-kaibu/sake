#!/usr/bin/env python3
"""体験版がどの段まで遊べるか (題名の画面 → 本編 → 文章が進む → 終わり) を、`sake prof run --scenes` の報告から決めて台帳と照らす。

段は docs/trial-scenes/<sha>/plan.txt の四つの段で、その段の最後の画面 (Windows 実機の記録と同じ画面) に着けば届いたとする。
台帳 docs/trial-stages.tsv は体験版ごとに今届いている段を持ち、台帳より手前で止まれば失敗する。先へ進めば台帳を書き直す。
判定しない体験版 (excluded.txt を置いたもの) は台帳に載せず、合格にも不合格にも数えない。

  trial_stages.py check <docs/trials.tsv> <docs/trial-scenes> <結果のディレクトリ> <docs/trial-stages.tsv> [--update]
      結果のディレクトリは <sha>/report.txt を持つ。GITHUB_STEP_SUMMARY があれば表も書く
"""

import os
import re
import sys

import trial_bench
import trial_scenes

LEVELS = ("none", *trial_scenes.STAGES)


def reached(steps, report):
    """報告のテキストから、届いた段。"""
    lines = report.splitlines()
    arrived = {line.split()[1] for line in lines if re.fullmatch(r"arrive \S+ [0-9]+", line)}
    left = "leaving" in lines and "exited" in lines
    level = LEVELS[0]
    for stage in trial_scenes.STAGES:
        last = [step for step in steps if step["stage"] == stage][-1]
        if not (left if last["kind"] == "exit" else last["name"] in arrived):
            break
        level = stage
    return level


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
        file.write("# 体験版ごとに今届いている段 (none・title・story・reading・end)。TRIAL_STAGES_UPDATE=1 scripts/ci/trial-stages.sh で書き直す\n")
        file.writelines(f"{sha}\t{level}\n" for sha, level in levels.items())


def verdict(want, got):
    """台帳の段と届いた段から、(印, 失敗か)。"""
    if want is None:
        return "台帳に無い", True
    gap = LEVELS.index(got) - LEVELS.index(want)
    return ("後退", True) if gap < 0 else ("前進", False) if gap else ("同じ", False)


def check(trials_path, scenes, outputs, ledger_path, update):
    trials = [trial for trial in trial_bench.read_trials(trials_path) if not trial_scenes.excluded(os.path.join(scenes, trial["sha"]))]
    reports, levels = {}, {}
    for trial in trials:
        sha = trial["sha"]
        try:
            reports[sha] = trial_scenes.read(os.path.join(outputs, sha, "report.txt"))
        except FileNotFoundError:
            reports[sha] = "報告が無い (sake が台本を動かし終えなかった)"
        levels[sha] = reached(trial_scenes.parse(trial_scenes.read(os.path.join(scenes, sha, "plan.txt"))), reports[sha])
    if update:
        write_ledger(ledger_path, levels)
    ledger = read_ledger(ledger_path)
    table, failed = ["| 体験版 | エンジン | 台帳 | 今 | | 止まった所 |", "| --- | --- | --- | --- | --- | --- |"], False
    for trial in trials:
        sha = trial["sha"]
        want, got = ledger.get(sha), levels[sha]
        mark, bad = verdict(want, got)
        failed = failed or bad
        label = trial_scenes.LABELS.get(want, "-")
        why = stopped(reports[sha])
        print(f"{'FAIL' if bad else 'ok  '}      {sha} {mark}: {label} → {trial_scenes.LABELS[got]} ({why})", file=sys.stderr if bad else sys.stdout)
        cell = why.replace("|", "\\|")
        table.append(f"| {sha} | {trial['engine']} | {label} | {trial_scenes.LABELS[got]} | {mark} | {cell} |")
    extra = sorted(set(ledger) - set(levels))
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
    if len(words) == 5 and words[0] == "check":
        return check(*words[1:], update)
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
