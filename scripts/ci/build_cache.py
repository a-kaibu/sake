"""CI のビルドの途中結果 (target/) を、次の run が変えた所だけ作り直す形で引き継ぐ。

cargo はソースの更新の時刻で作り直しを決めるので、取り出したばかりの (全ての時刻が今の) ソースでは、target/ を戻しても
ワークスペースの全てを作り直す。target/ を残すときにソースの一覧 (git の中身のハッシュ) を添え、戻した後に、中身の
同じファイルと、下に変わりの無いディレクトリの時刻を昔にする。変わったものは取り出した今の時刻のまま残る。

- `build_cache.py fresh`: 戻した後、ビルドの前に呼ぶ。増分ビルドの設定も GITHUB_ENV に書く。
- `build_cache.py keep`: 残す前に呼ぶ。
"""

import os
from pathlib import Path
import subprocess
import sys

LIST = "sources.txt"
# どのビルドより前の時刻 (2001-09-09)。
OLD = 1_000_000_000
# 途中結果を引き継ぐビルドの設定。行番号の情報は、一つ直すたびに全ての試験の実行ファイルにリンクし直すので入れない
# (試験の失敗の場所は panic の文に出る)。
SETTINGS = {"CARGO_INCREMENTAL": "1", "CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_PROFILE_TEST_DEBUG": "0"}


def tracked(root):
    """リポジトリのファイル -> 中身のハッシュ。"""
    listed = subprocess.run(["git", "ls-files", "-s", "-z"], cwd=root, check=True, capture_output=True, text=True, encoding="utf-8").stdout
    rows = (row.split("\t", 1) for row in listed.split("\0") if row)
    return {path: about.split()[1] for about, path in rows}


def parents(path):
    """`path` を含む全てのディレクトリ。"""
    return {parent.as_posix() for parent in Path(path).parents}


def keep(root):
    text = "".join(f"{sha} {path}\n" for path, sha in tracked(root).items())
    (root / "target" / LIST).write_text(text, encoding="utf-8", newline="\n")


def fresh(root):
    """中身の変わらないファイルとディレクトリの時刻を昔にして、変わったファイルの一覧を返す。残した一覧が無ければ None。"""
    kept = root / "target" / LIST
    if not kept.is_file():
        return None
    before = {path: sha for sha, path in (line.split(" ", 1) for line in kept.read_text(encoding="utf-8").splitlines())}
    now = tracked(root)
    changed = {path for path in before.keys() | now.keys() if before.get(path) != now.get(path)}
    moved = set().union(*map(parents, changed))
    for path in now.keys() - changed:
        os.utime(root / path, (OLD, OLD))
    for folder in set().union(*map(parents, now)) - moved:
        os.utime(root / folder, (OLD, OLD))
    return sorted(changed)


def main(argv):
    root = Path(subprocess.run(["git", "rev-parse", "--show-toplevel"], check=True, capture_output=True, text=True, encoding="utf-8").stdout.strip())
    match argv:
        case ["fresh"]:
            changed = fresh(root)
            print("引き継ぐ途中結果が無いので、全てを作る" if changed is None else f"途中結果から変わったファイル {len(changed)} 個")
            with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as out:
                out.writelines(f"{name}={value}\n" for name, value in SETTINGS.items())
        case ["keep"]:
            keep(root)
        case _:
            sys.exit("使い方: build_cache.py fresh|keep")


if __name__ == "__main__":
    main(sys.argv[1:])
