"""CI のビルドの途中結果 (target/) を、次の run が変えた所だけ作り直す形で引き継ぐ。

cargo はソースの更新の時刻が、前に作ったときより新しいかで作り直しを決めるので、取り出したばかりの (全ての時刻が今の) ソースでは、
target/ を戻してもワークスペースの全てを作り直す。ビルドの前にソースの一覧 (実際に取り出したファイルの中身のハッシュと、CI がその中身を初めて
見た時刻) を target/ に置き、次の run は、中身の同じファイルと、下に変わりの無いディレクトリの時刻をその時刻へ戻す。変わったものは
今の時刻にする。main の push のように、変えた所に関わる試験だけを作る run が残した途中結果でも、作らなかった試験はソースより
古いままなので、次に使う run が作り直す。

`build_cache.py fresh`: 途中結果を戻した後、ビルドの前に呼ぶ。増分ビルドの設定も GITHUB_ENV に書く。
`build_cache.py fresh shipped`: 配る設定のまま作るジョブで呼ぶ。増分ビルドは機械語の分け方と LTO を変えるので渡さず、変えた crate を丸ごと作り直す。
`build_cache.py trim`: 途中結果を残す前に呼ぶ。試験の実行ファイルを消す (sake の試験の約 300 本で 4 GB)。無い実行ファイルは cargo が増分の
途中結果からリンクし直すだけで、一つ 1 秒もかからない。`trim host` は、機械の外の目標 (wasm32) の途中結果も消す: Node の試験を選んだ run だけが使い、全ての PR の試験のジョブが
740 MB を戻していた。依存や build.rs が変わる前に作った古い写し (sake だけで一つ 600 MB) も消す。置き場は全部で 10 GB で、超えると古い順に消され、他のジョブの途中結果が無くなる。
"""

from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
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


def settings(root, shipped=False, posix=os.name == "posix"):
    """ビルドに渡す環境変数。`shipped` は、作るものを変えないものだけ。"""
    return ({} if shipped else SETTINGS) | ({"RUSTC_WRAPPER": str(root / PARALLEL)} if posix else {})


def tracked(root):
    """リポジトリのファイル -> 実際のビルド入力のハッシュ (index の blob とは限らない)。"""
    listed = subprocess.run(["git", "ls-files", "-s", "-z"], cwd=root, check=True, capture_output=True, text=True, encoding="utf-8").stdout
    rows = (row.split("\t", 1) for row in listed.split("\0") if row)
    files = {}
    for about, path in rows:
        mode = about.split()[0]
        source = root / path
        # .gitattributes や checkout の改行設定が変わると、index の blob が同じでも
        # include_str! などが読むバイトが変わる。古い時刻を戻すと cargo がこれを見落とす。
        if source.is_symlink():
            digest = hashlib.sha256(os.fsencode(os.readlink(source))).hexdigest()
        else:
            with source.open("rb") as contents:
                digest = hashlib.file_digest(contents, "sha256").hexdigest()
        files[path] = f"{mode}:{digest}"
    return files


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


# cargo の指紋のうち、同じものの作り直しどうしで変わる欄。残りの欄 (feature・機械・ソースの場所など) が同じなら、新しい方だけを使う。
# 設定 (profile) の値は、最適化の段だけでなく Cargo.toml の lint の表からも決まるので、表を一行直すだけで全ての crate の値が変わる (PR 423 の後、
# 誰も使わない写しが残り続けて、五つの途中結果がどれも 0.45 GB ずつ増えた)。build.rs のための設定で作る写しは、使う側の依存として残る。
REMADE = ("rustc", "deps", "local", "profile", "declared_features", "target")
# 指紋の名前 -> コンパイルした crate の名前。build.rs を走らせた結果 (run-build-script-…) はコンパイルではない。
COMPILED = re.compile(r"(?:test-|doctest-)?(?:lib|bin|integration-test|example|bench|build-script)-(.+)")


# 他のコンパイルが使うもの: ライブラリと、build.rs とその結果。
LIBRARY = re.compile(r"lib-|build-script-|run-build-script-")


# 同じ crate の、feature の違う写しと、試験として作った写し (毎朝の run だけが作る sake の一つで 0.8 GB) のうち、最も新しいものよりこれだけ
# (ナノ秒) 前に作ったものは、もう使わない作り方。main の run は一時間に何度も作り直すので、今も使う作り方どうしはこれより離れない。
RETIRED = 2 * 60 * 60 * 1_000_000_000


def changed_at(path):
    return path.stat().st_mtime_ns


def size(folder):
    return sum(path.stat().st_size for path in folder.rglob("*") if path.is_file())


def builds(root):
    """cargo が crate ごとの途中結果を置く所。--target を付けると、その名前の下にも作る。"""
    return [folder for pattern in ("*/build", "*/*/build") for folder in (root / "target").glob(pattern)]


def fingerprint(record):
    """指紋の値を、依存の側が覚える形 (数) で。"""
    text = record.with_suffix("").read_text(encoding="ascii")
    return int.from_bytes(bytes.fromhex(text), "little")


def outdated(root, record):
    """ワークスペースの crate の途中結果を作った後に、その crate のソースが変わったか (`fresh` は、中身の変わったファイルの上のディレクトリも新しくする)。"""
    source = root / "crates" / record.parents[2].name
    return source.is_dir() and changed_at(source) > changed_at(record)


def superseded(root):
    """ワークスペースの crate の、同じ作り方の途中結果のうち、最も新しいものと、残すライブラリが使うもの以外を消し、消した大きさを返す。

    依存か build.rs が変わると、cargo は別の hash の置き場に作り、前のものは二度と使わない。同じ crate でも、使う側によって依存の feature が
    違えば、どちらも今のものなので、残すライブラリの指紋が挙げるものは残す。ただし、作った後に crate のソースが変わったものは、cargo がどのみち作り直すので、
    挙げられていても残さない (依存の crate を足した後、選んだ試験の使わない sake-cli が前の sake を挙げ続け、sake の途中結果が二つか三つ残って、
    置き場から Flux の道具を追い出していた)。外の crate の写しは小さく、毎朝の run が一から作るので消さない
    (消すと、それに依存する全てを run ごとに作り直していた)。feature の違う写しは、どれも今のものとして残すが、最も新しいものより RETIRED
    前に作ったものは、CI の設定を変える前の作り方なので消す (残し続けて、sake の増分の途中結果が五つで 2.5 GB になっていた)。rustc の増分の途中結果の置き場の名前からは、どのコンパイルのものか分からないが、
    rustc が置き場を閉じてから cargo が指紋を書くので、指紋の直前に閉じたものがそのコンパイルのもの。
    """
    ours = {path.name for path in (root / "crates").iterdir()}
    old = []
    for folder in builds(root):
        sessions = {}
        for session in sorted(folder.parent.glob("incremental/*"), key=changed_at):
            sessions.setdefault(session.name.rpartition("-")[0], []).append(session)
        records = sorted(folder.glob("*/*/fingerprint/*.json"), key=changed_at, reverse=True)
        about = {record: json.loads(record.read_text(encoding="utf-8")) for record in records}
        named = {fingerprint(record): record for record in records}
        newest, live, latest = set(), [], {}
        for record in records:
            compiled = (record.parents[2].name, record.stem.removeprefix("test-"))
            latest.setdefault(compiled, changed_at(record))
            key = (record.parents[2].name, record.stem, json.dumps({name: value for name, value in about[record].items() if name not in REMADE}, sort_keys=True))
            if key[0] not in ours or key not in newest and latest[compiled] - changed_at(record) < RETIRED:
                live.append(record)
            newest.add(key)
        # 試験と実行ファイルは誰も使わず、前の依存で作ったままの古いものもあるので、その依存は残す理由にしない。
        waiting = [record for record in live if LIBRARY.match(record.stem)]
        live = set(live)
        while waiting:
            for *_, wanted in about[waiting.pop()]["deps"]:
                if (used := named.get(wanted)) and used not in live and not outdated(root, used):
                    live.add(used)
                    waiting.append(used)
        kept = set()
        for record in live:
            if made := COMPILED.fullmatch(record.stem):
                closed = [session for session in sessions.get(made[1].replace("-", "_"), []) if changed_at(session) <= changed_at(record)]
                kept.update(closed[-1:])
        old += [record.parents[1] for record in records if record not in live]
        old += [session for made in sessions.values() for session in made if session not in kept]
    freed = sum(map(size, old))
    for folder in old:
        shutil.rmtree(folder)
    return freed


def heaviest(root, count=12):
    """target/ の中で大きいもの: (大きさ, 置き場と crate)。"""
    sizes = Counter()
    for path in (root / "target").rglob("*"):
        if path.is_file():
            parts = path.relative_to(root / "target").parts
            at = next((at for at, part in enumerate(parts) if part in ("build", "incremental")), None)
            name = parts[:at + 2] if at is not None else parts[:-1] or parts
            sizes["/".join((*name[:-1], name[-1].rpartition("-")[0] if "incremental" in name else name[-1]))] += path.stat().st_size
    return sizes.most_common(count)


def foreign(root):
    """機械の外の目標の途中結果と、それを作るための release の build.rs の置き場。"""
    return [folder for name in ("wasm32-*", "release") for folder in (root / "target").glob(name)]


def trim(root, host=False):
    """cargo が試験として作った実行ファイル (build/<crate>/<hash>/out) と、古い写しを消し、消した大きさを返す。"""
    freed = 0
    for folder in foreign(root) if host else ():
        freed += size(folder)
        shutil.rmtree(folder)
    freed += superseded(root)
    for unit in (unit for folder in builds(root) for unit in folder.glob("*/*")):
        if any((unit / "fingerprint").glob("test-*")):
            for made in (unit / "out").iterdir():
                if made.is_file() and made.suffix != ".d":
                    freed += made.stat().st_size
                    made.unlink()
    return freed


def main(argv):
    root = Path(subprocess.run(["git", "rev-parse", "--show-toplevel"], check=True, capture_output=True, text=True, encoding="utf-8").stdout.strip())
    match argv:
        case ["fresh"] | ["fresh", "shipped"]:
            changed = fresh(root)
            print("引き継ぐ途中結果が無いので、全てを作る" if changed is None else f"途中結果から変わったファイル {len(changed)} 個")
            with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as out:
                out.writelines(f"{name}={value}\n" for name, value in settings(root, shipped="shipped" in argv).items())
        case ["trim"] | ["trim", "host"]:
            print(f"残さない古い写しと試験の実行ファイル {trim(root, host="host" in argv) // 1_000_000} MB")
            for used, name in ((used, name) for name, used in heaviest(root)):
                print(f"{used // 1_000_000:6} MB  {name}")
        case _:
            sys.exit("使い方: build_cache.py fresh [shipped] | trim [host]")


if __name__ == "__main__":
    main(sys.argv[1:])
