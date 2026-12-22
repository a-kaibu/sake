#!/usr/bin/env python3
"""体験版の場面: 決めた操作を入れ、Windows 実機と同じ画面に着くかで、体験版がどこまで遊べるかを決める。

体験版ごとに docs/trial-scenes/<sha>/plan.txt (操作の台本) と windows.txt (同じ台本を Windows 実機で動かしたときの画面) を置く。
Windows の側は scripts/ci/trial_windows.py が動かして記録し、sake の側は `sake prof run --scenes` が同じ台本を動かす。

台本は一行に一つ。`#` から後は読まない。

  stage title|story|reading|end  ここから後の行の段。この順に並べ、段はどれも arrive で終わる
      title: 題名の画面が出る / story: 本編の最初の文章が出る / reading: 本編の文章が進む / end: 体験版の終わりに着く
  wait MS                        MS ミリ秒待つ
  click X Y                      着いた画面のウィンドウの中 (X, Y) を左のボタンで押して離す
  key VK SCAN                    仮想キー VK (走査コード SCAN) を押して離す
  arrive NAME [still=MS] [within=MS]
                                 画面 NAME に着く。Windows では、前の操作の後に前の画面と違う画面が出て still の間 (既定 2000) 動かなく
                                 なった画面を NAME として記録する。sake では、その記録と同じ画面が出て、still の間続けば着いたとする。
                                 within (既定 60000) までに着かなければそこで止める
  until NAME MS click X Y [still=MS] [within=MS]
  until NAME MS key VK SCAN [still=MS] [within=MS]
                                 NAME に着くまで、MS ミリ秒ごとに操作を繰り返す
  exit [within=MS]               ゲームが自分で終わる (end の段だけ。着いた画面の代わりになる)

判定しない体験版には、台本の代わりに理由を書いた excluded.txt だけを置く。

画面は CELLS_X x CELLS_Y の升の平均の色で比べる。絵そのものは置かない (リポジトリに入れるのは升の色だけ)。

  trial_scenes.py check <docs/trials.tsv> <docs/trial-scenes>    台本と記録の形を確かめる
  trial_scenes.py stale <docs/trial-scenes>                      記録が台本と合わない (撮り直す) 体験版を出す
  trial_scenes.py program <docs/trial-scenes/sha>                台本と記録から、sake の動かす台本 (sake-host-native の scenes.rs) を出す
"""

import hashlib
import os
import re
import sys

STAGES = ("title", "story", "reading", "end")
LABELS = {"none": "題名の画面の前", "title": "題名の画面", "story": "本編の最初の文章", "reading": "本編の文章が進む", "end": "体験版の終わり"}
CELLS_X, CELLS_Y = 32, 24
# 升は、どれかの色が CELL_TOL より違えば違う升。違う升が BAD_MAX 以下で、全ての差の和が MEAN_TOL × 色の数 以下なら同じ画面。
CELL_TOL = 24
BAD_MAX = 30
MEAN_TOL = 6
STILL, WITHIN = 2000, 60000
NAME = re.compile(r"[a-z][a-z0-9-]*\Z")
NUMBER = re.compile(r"[0-9]{1,7}\Z")


class PlanError(ValueError):
    """台本か記録の形の誤り。"""


def whole(text, line):
    if not NUMBER.match(text):
        raise PlanError(f"{line} 行: 数でない: {text}")
    return int(text)


def limits(words, line):
    """still= と within= を読む。"""
    values = {"still": STILL, "within": WITHIN}
    seen = set()
    for word in words:
        key, _, value = word.partition("=")
        if key not in values or key in seen:
            raise PlanError(f"{line} 行: 読めない語: {word}")
        seen.add(key)
        values[key] = whole(value, line)
    if values["within"] <= values["still"]:
        raise PlanError(f"{line} 行: within が still より長くない")
    return values


def action(words, line):
    if len(words) == 3 and words[0] in ("click", "key"):
        return (words[0], whole(words[1], line), whole(words[2], line))
    raise PlanError(f"{line} 行: 操作でない: {' '.join(words)}")


def parse(text, partial=False):
    """台本を、段・種類・中身を持つ手順の列にする。partial なら、台本を書くために画面を撮る途中の台本 (段が揃わず、着いた画面の前に
    押す) も受ける。"""
    steps, stage, names, line = [], None, set(), 0
    for line, raw in enumerate(text.splitlines(), 1):
        words = raw.split("#", 1)[0].split()
        if not words:
            continue
        kind = words[0]
        if kind == "stage":
            at = 0 if stage is None else STAGES.index(stage) + 1
            if len(words) != 2 or at >= len(STAGES) or words[1] != STAGES[at]:
                raise PlanError(f"{line} 行: 段は {'・'.join(STAGES)} の順に一度ずつ")
            if stage is not None and (not steps or steps[-1]["stage"] != stage or steps[-1]["kind"] not in ("arrive", "until", "exit")):
                raise PlanError(f"{line} 行: 段 {stage} が着く画面で終わっていない")
            stage = words[1]
            continue
        if stage is None:
            raise PlanError(f"{line} 行: stage の前")
        step = {"stage": stage, "kind": kind, "line": line}
        if kind == "wait" and len(words) == 2:
            step["ms"] = whole(words[1], line)
        elif kind in ("click", "key"):
            if kind == "click" and not names and not partial:
                raise PlanError(f"{line} 行: click の前に着いた画面が無い")
            step["do"] = action(words, line)
        elif kind == "arrive" and len(words) >= 2:
            step.update(limits(words[2:], line), name=words[1])
        elif kind == "until" and len(words) >= 6:
            if words[3] == "click" and not names and not partial:
                raise PlanError(f"{line} 行: click の前に着いた画面が無い")
            step.update(limits(words[6:], line), name=words[1], every=whole(words[2], line), do=action(words[3:6], line))
            if step["every"] == 0:
                raise PlanError(f"{line} 行: 間隔が 0")
        elif kind == "exit" and stage == "end":
            step.update(limits(words[1:], line))
        else:
            raise PlanError(f"{line} 行: 読めない手順: {' '.join(words)}")
        if "name" in step:
            if not NAME.match(step["name"]) or step["name"] in names:
                raise PlanError(f"{line} 行: 使えないか二度目の画面の名前: {step['name']}")
            names.add(step["name"])
        steps.append(step)
    if not partial and (stage != STAGES[-1] or not steps or steps[-1]["stage"] != stage or steps[-1]["kind"] not in ("arrive", "until", "exit")):
        raise PlanError(f"{line} 行: 四つの段が揃っていないか、最後が着く画面でない")
    return steps


def digest(text):
    """台本の手順だけのダイジェスト (注釈と空白の違いでは撮り直さない)。"""
    lines = (" ".join(raw.split("#", 1)[0].split()) for raw in text.splitlines())
    return hashlib.sha256("\n".join(line for line in lines if line).encode()).hexdigest()[:16]


def cells(width, height, pixels, size=4):
    """画素 (一つ size バイトの青・緑・赤、上の行から) の升ごとの平均の色 (青・緑・赤、端数は切り捨て)。"""
    if width < CELLS_X or height < CELLS_Y or len(pixels) != width * height * size:
        raise ValueError(f"升に分けられない画面: {width}x{height}")
    xs = [x * width // CELLS_X for x in range(CELLS_X + 1)]
    stride = width * size
    out = bytearray()
    for cy in range(CELLS_Y):
        top, bottom = cy * height // CELLS_Y, (cy + 1) * height // CELLS_Y
        sums = [0] * (CELLS_X * 3)
        for y in range(top, bottom):
            row = pixels[y * stride:(y + 1) * stride]
            for cx in range(CELLS_X):
                a, b = xs[cx] * size, xs[cx + 1] * size
                for c in range(3):
                    sums[cx * 3 + c] += sum(row[a + c:b:size])
        for cx in range(CELLS_X):
            count = (xs[cx + 1] - xs[cx]) * (bottom - top)
            out += bytes(sums[cx * 3 + c] // count for c in range(3))
    return bytes(out)


def difference(a, b):
    """(違う升の数, 全ての差の和)。"""
    if len(a) != len(b) or len(a) != CELLS_X * CELLS_Y * 3:
        raise ValueError("升の数が違う")
    gaps = [abs(x - y) for x, y in zip(a, b)]
    return sum(max(gaps[i:i + 3]) > CELL_TOL for i in range(0, len(gaps), 3)), sum(gaps)


def same(a, b):
    bad, total = difference(a, b)
    return bad <= BAD_MAX and total <= MEAN_TOL * len(a)


def blank(grid):
    """一色の画面 (場面と場面の間の暗転) か。どの升も最初の升と CELL_TOL / 4 以内。"""
    return all(abs(value - grid[i % 3]) <= CELL_TOL // 4 for i, value in enumerate(grid))


def write_record(plan_text, screens):
    """記録のテキスト。screens は (名前, 幅, 高さ, 升)。"""
    out = ["# Windows 実機の画面 (scripts/ci/trial_windows.py が書く): screen <名前> <幅>x<高さ> の後に、升の行ごとの色 (青・緑・赤の 16 進)", f"plan {digest(plan_text)}"]
    for name, width, height, grid in screens:
        out.append(f"screen {name} {width}x{height}")
        row = CELLS_X * 3
        out += [grid[at:at + row].hex() for at in range(0, len(grid), row)]
    return "\n".join(out) + "\n"


def read_record(text):
    """(台本のダイジェスト, {名前: (幅, 高さ, 升)})。"""
    lines = [line for line in text.splitlines() if line and not line.startswith("#")]
    if not lines or not re.fullmatch(r"plan [0-9a-f]{16}", lines[0]):
        raise PlanError("記録に台本のダイジェストが無い")
    screens, at = {}, 1
    while at < len(lines):
        head = re.fullmatch(r"screen ([a-z][a-z0-9-]*) ([0-9]+)x([0-9]+)", lines[at])
        rows = lines[at + 1:at + 1 + CELLS_Y]
        if not head or head[1] in screens or len(rows) != CELLS_Y or not all(re.fullmatch(f"[0-9a-f]{{{CELLS_X * 6}}}", row) for row in rows):
            raise PlanError(f"記録の形でない行: {lines[at][:60]}")
        screens[head[1]] = (int(head[2]), int(head[3]), bytes.fromhex("".join(rows)))
        at += 1 + CELLS_Y
    return lines[0].split()[1], screens


def program(plan_text, record_text, partial=False):
    """sake の動かす台本 (形は crates/sake-host-native/src/scenes.rs)。"""
    screens = read_record(record_text)[1]
    out = [f"same {CELL_TOL} {BAD_MAX} {MEAN_TOL * CELLS_X * CELLS_Y * 3}"]
    for step in parse(plan_text, partial):
        do = " ".join(str(word) for word in step.get("do", ()))
        if step["kind"] == "wait":
            out.append(f"wait {step['ms']}")
        elif step["kind"] in ("click", "key"):
            out.append(f"do {do}")
        elif step["kind"] == "exit":
            out.append(f"exit {step['within']}")
        else:
            width, height, grid = screens[step["name"]]
            line = f"{step['kind']} {step['name']} {width}x{height} {step['still']} {step['within']} {grid.hex()}"
            out.append(f"{line} {step['every']} {do}" if "every" in step else line)
    return "\n".join(out) + "\n"


def read(path):
    with open(path, encoding="utf-8") as file:
        return file.read()


def excluded(directory):
    """段を判定しない体験版か (理由を excluded.txt に書き、台本は置かない)。"""
    return os.path.isfile(os.path.join(directory, "excluded.txt"))


def problem_of(directory):
    """体験版一つの台本と記録の誤り (無ければ None)。"""
    if excluded(directory):
        extra = sorted(set(os.listdir(directory)) - {"excluded.txt"})
        return f"判定しない体験版に台本か記録がある: {'、'.join(extra)}" if extra else None
    try:
        plan = read(os.path.join(directory, "plan.txt"))
        steps = parse(plan)
        names = {step["name"] for step in steps if "name" in step}
        plan_digest, screens = read_record(read(os.path.join(directory, "windows.txt")))
    except (OSError, PlanError) as error:
        return str(error)
    if plan_digest != digest(plan):
        return "記録が今の台本のものでない (Windows で撮り直す)"
    if set(screens) != names:
        return f"記録の画面が台本と違う: {'、'.join(sorted(set(screens) ^ names))}"
    order = [step["name"] for step in steps if "name" in step]
    alike = [f"{a}・{b}" for a, b in zip(order, order[1:]) if screens[a][:2] == screens[b][:2] and same(screens[a][2], screens[b][2])]
    if alike:
        return f"続く画面が同じとみなされ、進んだかを見分けられない: {'、'.join(alike)}"
    dark = sorted(name for name, (_, _, grid) in screens.items() if blank(grid))
    return f"一色の画面は場面を見分けられない: {'、'.join(dark)}" if dark else None


def stale(scenes):
    """記録が無いか、今の台本のものでない体験版。"""
    found = []
    for sha in sorted(os.listdir(scenes)):
        if excluded(os.path.join(scenes, sha)):
            continue
        try:
            recorded = read_record(read(os.path.join(scenes, sha, "windows.txt")))[0]
        except (OSError, PlanError):
            recorded = None
        if recorded != digest(read(os.path.join(scenes, sha, "plan.txt"))):
            found.append(sha)
    return found


def check(trials, scenes):
    """どの体験版にも形の正しい台本と、その台本の Windows の記録があり、体験版でない場面が無いか。"""
    import trial_bench

    shas = [trial["sha"] for trial in trial_bench.read_trials(trials)]
    problems = [(sha, problem_of(os.path.join(scenes, sha))) for sha in shas]
    problems += [(name, "docs/trials.tsv に無い体験版の場面") for name in sorted(set(os.listdir(scenes)) - set(shas))]
    failed = [(sha, why) for sha, why in problems if why]
    for sha, why in failed:
        print(f"FAIL      {sha}: {why}", file=sys.stderr)
    return 1 if failed else 0


def main(argv):
    if len(argv) == 3 and argv[0] == "check":
        return check(argv[1], argv[2])
    if len(argv) == 2 and argv[0] == "stale":
        print(" ".join(stale(argv[1])))
        return 0
    if len(argv) == 2 and argv[0] == "program":
        why = problem_of(argv[1])
        if why:
            print(f"{argv[1]}: {why}", file=sys.stderr)
            return 1
        print(program(*(read(os.path.join(argv[1], name)) for name in ("plan.txt", "windows.txt"))), end="")
        return 0
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
