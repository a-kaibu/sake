"""CI のビルドの途中結果 (target/) を、次の run が変えた所だけ作り直す形で引き継ぐ。

cargo はソースの更新の時刻が、前に作ったときより新しいかで作り直しを決めるので、取り出したばかりの (全ての時刻が今の) ソースでは、
target/ を戻してもワークスペースの全てを作り直す。ビルドの前にソースの一覧 (git の中身のハッシュと、CI がその中身を初めて
見た時刻) を target/ に置き、次の run は、中身の同じファイルと、下に変わりの無いディレクトリの時刻をその時刻へ戻す。変わったものは
今の時刻にする。main の push のように、変えた所に関わる試験だけを作る run が残した途中結果でも、作らなかった試験はソースより
古いままなので、次に使う run が作り直す。

`build_cache.py fresh`: 途中結果を戻した後、ビルドの前に呼ぶ。増分ビルドの設定も GITHUB_ENV に書く。
`build_cache.py trim`: 途中結果を残す前に呼ぶ。試験の実行ファイルを消す (sake の試験の約 300 本で 4 GB)。無い実行ファイルは cargo が増分の
途中結果からリンクし直すだけで、一つ 1 秒もかからない。置き場は全部で 10 GB で、超えると古い順に消され、他のジョブの途中結果が無くなる。
"""

import os
from pathlib import Path
import subprocess
import sys
import time

LIST = "source-times.txt"
# 一覧の中で、ディレクトリの行のハッシュの欄。
FOLDER = "-"
# 途中結果を引き継ぐビルドの設定。行番号の情報は、一つ直すたびに全ての試験の実行ファイルにリンクし直すので入れない
# (試験の失敗の場所は panic の文に出る)。crate の中の LTO は、変えていない所の機械語まで作り直すので使わない (main の PR 五つ分の変更の
# 作り直しが 39 秒から 18 秒になり、試験の実行は一割ほど遅くなる)。
SETTINGS = {"CARGO_INCREMENTAL": "1", "CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_PROFILE_TEST_DEBUG": "0", "CARGO_PROFILE_TEST_LTO": "off"}

# rustc を包む台本 (bash なので Linux の機械だけ)。
PARALLEL = "scripts/ci/rustc-parallel.sh"


def settings(root, posix=os.name == "posix"):
    """ビルドに渡す環境変数。"""
    return SETTINGS | ({"RUSTC_WRAPPER": str(root / PARALLEL)} if posix else {})


def tracked(root):
    """リポジトリのファイル -> 中身のハッシュ。"""
    listed = subprocess.run(["git", "ls-files", "-s", "-z"], cwd=root, check=True, capture_output=True, text=True, encoding="utf-8").stdout
    rows = (row.split("\t", 1) for row in listed.split("\0") if row)
    return {path: about.split()[1] for about, path in rows}


def parents(path):
    """`path` を含む全てのディレクトリ。"""
    return {parent.as_posix() for parent in Path(path).parents}


def fresh(root, now=None):
    """ファイルとディレクトリの時刻を、今の中身を初めて見た時刻にして、変わったファイルの一覧を返す。残した一覧が無ければ None。"""
    now = int(time.time()) if now is None else now
    kept = root / "target" / LIST
    known = kept.is_file()
    before = {}
    if known:
        for line in kept.read_text(encoding="utf-8").splitlines():
            seen, sha, path = line.split(" ", 2)
            before[path] = (int(seen), sha)
    files = tracked(root)
    changed = {path for path in before.keys() | files.keys() if path not in before or before[path][1] != files.get(path, FOLDER)}
    moved = changed.union(*map(parents, changed))
    seen = {path: now if path in moved else before[path][0] for path in files.keys() | set().union(*map(parents, files))}
    for path, at in seen.items():
        os.utime(root / path, (at, at))
    kept.parent.mkdir(exist_ok=True)
    kept.write_text("".join(f"{at} {files.get(path, FOLDER)} {path}\n" for path, at in sorted(seen.items())), encoding="utf-8", newline="\n")
    return sorted(changed) if known else None


def trim(root):
    """cargo が試験として作った実行ファイル (build/<crate>/<hash>/out) を消し、消した大きさを返す。"""
    freed = 0
    for unit in (root / "target").glob("*/build/*/*"):
        if any((unit / "fingerprint").glob("test-*")):
            for made in (unit / "out").iterdir():
                if made.is_file() and made.suffix != ".d":
                    freed += made.stat().st_size
                    made.unlink()
    return freed


def main(argv):
    root = Path(subprocess.run(["git", "rev-parse", "--show-toplevel"], check=True, capture_output=True, text=True, encoding="utf-8").stdout.strip())
    match argv:
        case ["fresh"]:
            changed = fresh(root)
            print("引き継ぐ途中結果が無いので、全てを作る" if changed is None else f"途中結果から変わったファイル {len(changed)} 個")
            with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as out:
                out.writelines(f"{name}={value}\n" for name, value in settings(root).items())
        case ["trim"]:
            print(f"残さない試験の実行ファイル {trim(root) // 1_000_000} MB")
        case _:
            sys.exit("使い方: build_cache.py fresh | trim")


if __name__ == "__main__":
    main(sys.argv[1:])
