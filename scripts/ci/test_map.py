#!/usr/bin/env -S python3 -B
"""どの試験 (nextest) がどの関数を通るかの表を、カバレッジの計測で作る (毎朝の .github/workflows/nightly.yml)。

表は affected.py が PR の変更から走らせる試験を選ぶのに使う。計測を入れてビルドし、試験ごとに一つの処理で走らせて、
通った関数の名前を集める。試験が子の処理を起こせば、その記録も同じ試験に数える。

- `test_map.py run PART/PARTS DIR`: 試験の PARTS 分の一を走らせ、試験ごとの記録を DIR に置く。
- `test_map.py join OUT DIR...`: 記録を集めて表 OUT を書く。落ちた試験の記録は無い。docs/tests.txt の試験の記録が MOST_MISSING 件より
  多く欠けていれば (計測が効いていないか、組が丸ごと無い) 失敗する。欠けた試験は表に無い試験として affected.py が選ぶ。
- `test_map.py trace EXE ARGS...`: nextest が試験の実行ファイルの代わりに起動する。
- `test_map.py RUSTC ARGS...`: cargo が、このリポジトリの crate の rustc の代わりに起動する。
"""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import affected

ROOT = affected.ROOT
TRIPLE = "x86_64-unknown-linux-gnu"
# sake を Wasm にして Node で動かす試験は、通った関数をこの計測では読めない (計測の印は wasm32 の作り直しも壊す)。affected.py が ENGINE の変更で全て選ぶ。
OUTSIDE = f"not (package(sake-lint) or package({affected.NODE_TESTS}))"
# 表を作れる、記録の欠けた試験 (落ちた試験) の数の上限。一つの試験が落ちただけで表が古いままになり、全ての PR が選び過ぎた。
MOST_MISSING = 20
# 試験の実行ファイルの名前 -> nextest の binary の名前。
BINARIES = "binaries.json"
# 計測を入れた試験は遅い。止まった試験だけを見つける上限にする。
CONFIG = """[profile.map]
slow-timeout = { period = "60s", terminate-after = 10 }
fail-fast = false
status-level = "fail"
final-status-level = "slow"
"""


def profdata():
    """今のツールチェーンの llvm-profdata (rustup component add llvm-tools)。"""
    sysroot = subprocess.run(["rustc", "--print", "sysroot"], check=True, capture_output=True, text=True, cwd=ROOT).stdout.strip()
    tool = Path(sysroot) / "lib/rustlib" / TRIPLE / "bin/llvm-profdata"
    if not tool.is_file():
        sys.exit(f"{tool} が無い (rustup component add llvm-tools)")
    return str(tool)


def run(part, where):
    where = Path(where).resolve()
    where.mkdir(parents=True, exist_ok=True)
    config = where / "nextest.toml"
    config.write_text(CONFIG, encoding="utf-8")
    env = {
        **os.environ,
        "RUSTC_WORKSPACE_WRAPPER": str(Path(__file__).resolve()),
        "LLVM_PROFILE_FILE": "/dev/null",
        "CARGO_PROFILE_TEST_DEBUG": "0",
        "CARGO_TARGET_DIR": os.environ.get("SAKE_MAP_TARGET", str(ROOT / "target/map")),
        f"CARGO_TARGET_{TRIPLE.upper().replace('-', '_')}_RUNNER": f"{sys.executable} -B {Path(__file__).resolve()} trace",
        "SAKE_MAP_PROFDATA": profdata(),
        "SAKE_MAP_OUT": str(where),
    }
    chosen = ["--workspace", "--exclude", "sake-lint", "--locked", "--config-file", str(config), "-E", OUTSIDE,
              "--config", "profile.test.package.sake.opt-level=2"]
    listed = json.loads(subprocess.run(["cargo", "nextest", "list", *chosen, "--message-format", "json"], cwd=ROOT, env=env, check=True, stdout=subprocess.PIPE).stdout)
    binaries = {Path(suite["binary-path"]).name: name for name, suite in listed["rust-suites"].items()}
    (where / BINARIES).write_text(json.dumps(binaries), encoding="utf-8")
    subprocess.run(["cargo", "nextest", "run", *chosen, "--profile", "map", "--partition", f"hash:{part}"], cwd=ROOT, env=env, check=True)


def trace(command):
    """試験を一つ走らせて、docs/tests.txt の行の形の名前と、通った関数の飾りの名前を書く。"""
    if "--exact" not in command:
        os.execv(command[0], command)
    where = Path(os.environ["SAKE_MAP_OUT"])
    binary = json.loads((where / BINARIES).read_text(encoding="utf-8"))[Path(command[0]).name]
    row = f"{binary} {command[command.index('--exact') + 1]}"
    with tempfile.TemporaryDirectory() as scratch:
        done = subprocess.run(command, env={**os.environ, "LLVM_PROFILE_FILE": f"{scratch}/%p.profraw"}, check=False)
        names = set()
        for raw in Path(scratch).glob("*.profraw"):
            shown = subprocess.run([os.environ["SAKE_MAP_PROFDATA"], "show", "--covered", str(raw)], capture_output=True, text=True, check=False)
            names.update(shown.stdout.split())
    if done.returncode == 0:
        record = where / f"{hashlib.sha256(row.encode()).hexdigest()[:24]}.reached"
        record.write_text("\n".join([row, *sorted(names)]) + "\n", encoding="utf-8")
    sys.exit(done.returncode if done.returncode >= 0 else 128 - done.returncode)


def compiled(rustc, args):
    """このリポジトリの crate だけに計測を入れてコンパイルする (cargo が rustc の代わりに起動する)。表に要るのはその関数だけで、依存の wasmi にも
    入れると、sake-linux の照合の試験が 10 秒から 10 分を超えた。"""
    os.execvp(rustc, [rustc, *args, "-C", "instrument-coverage"])


def join(out, folders):
    sources = affected.Sources()
    keys, reached = {}, {}
    for folder in folders:
        for record in Path(folder).rglob("*.reached"):
            row, *names = record.read_text(encoding="utf-8").splitlines()
            for name in names:
                if name not in keys:
                    keys[name] = sources.key(name)
            reached[row] = {keys[name] for name in names} - {None}
    listed = {line for line in (ROOT / affected.TESTS).read_text(encoding="utf-8").splitlines() if line}
    wanted = {row for row in listed if not row.startswith(("sake-lint ", "sake-lint::", f"{affected.NODE_TESTS} ", f"{affected.NODE_TESTS}::"))}
    missing = sorted(wanted - set(reached))
    print(f"記録の無い試験 {len(missing)} 件: {missing[:MOST_MISSING]}")
    if len(missing) > MOST_MISSING:
        sys.exit(f"通った関数の記録の無い試験が {len(missing)} 件 (上限 {MOST_MISSING})")
    # 何も通らない試験は、計測が効いていないしるし。
    empty = sorted(row for row in wanted if not reached.get(row, True))
    print(f"試験 {len(reached)} 件、関数の記録の空の試験 {len(empty)} 件")
    affected.write_map(out, reached, affected.git("rev-parse", "HEAD").strip())


def main(argv):
    match argv:
        case ["run", part, where]:
            run(part, where)
        case ["trace", *command] if command:
            trace(command)
        case ["join", out, *folders] if folders:
            join(out, folders)
        case [rustc, *args] if Path(rustc).stem == "rustc":
            compiled(rustc, args)
        case _:
            sys.exit("使い方: test_map.py run PART/PARTS DIR | join OUT DIR...")


if __name__ == "__main__":
    main(sys.argv[1:])
