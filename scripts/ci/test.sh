#!/usr/bin/env bash
# 全ての試験を動かし、時間の予算と試験の数を確かめる。
#
# - cargo nextest で一度だけビルドし、並べて動かす。一つの試験の上限は .config/nextest.toml。
# - 試験を外す属性は sake-lint の no-skipped-tests が拒否し、ここでは飛ばした試験が 0 である
#   ことを結果 (JUnit) と照合する。
# - Node のホストの試験のため、先に sake_node.wasm を作る (wasm32-unknown-unknown)。
# - 走った試験の名前 (binary と試験の名前) の集まりは docs/tests.txt と同じでなければならない。
#   消えた試験があれば失敗し (試験を減らして速くしない。一つ消して別の一つを足しても見つける)、
#   増えた試験は docs/tests.txt に足す。本物の Arm の Linux だけにある試験は docs/tests-arm64.txt にあり、arm64-linux.sh が照合する。
# - 時間で落とすのは、一つの試験の上限 (.config/nextest.toml の terminate-after、止まった試験を見つける)
#   だけ。全体の時間は遅い試験と一緒に出すが、正しさの試験を全体の時間で落とさない: 走る機械の混み具合で
#   変わる時間で正しさの判定が揺れ、試験を足せなくなる (レビュー c874c9f §4)。速さの退行は、比べる条件を
#   揃えた測り方 (scripts/ci/bench.sh の、呼び返しの数と同じ機械での実行時間の比) で判定する。
#
# CHECK_BASE に変更前のコミットがあれば、変えた所に関わる試験だけを走らせる (scripts/ci/affected.py)。PR と main の push が
# 使い、毎朝の run (.github/workflows/nightly.yml) は空のまま全てを走らせる。選んだ試験は全て走らなければならない。
set -euo pipefail

cd "$(dirname "$0")/../.."

# 引数なしは全ての試験。CI は、リンターの試験 (lint) をリンターを作るジョブで、残り (product) を試験のジョブで動かす。
part="${1:-all}"
packages=(--workspace)
case "$part" in
    all) ;;
    lint) packages=(-p sake-lint) ;;
    product) packages=(--workspace --exclude sake-lint) ;;
    *) echo 'usage: scripts/ci/test.sh [lint|product]' >&2; exit 2 ;;
esac
# 走らせる試験の行、絞り込みの引数、走らせる doctest の crate。作る crate と試験の binary は packages に入れる。
listed="docs/tests.txt"
filters=()
documented=("${packages[@]}")
if [[ -n "${CHECK_BASE:-}" && "$part" == product ]]; then
    chosen="target/chosen"
    python3 -B scripts/ci/affected.py tests "$CHECK_BASE" "$chosen"
    listed="$chosen/tests.txt"
    mapfile -t packages < "$chosen/packages"
    mapfile -t filters < "$chosen/filters"
    mapfile -t documented < "$chosen/documented"
    if [[ ! -s "$listed" ]]; then
        echo "変えた所に関わる試験は無い"
        exit 0
    fi
fi
# リンターの自己試験は、変えたファイルに触れる壊し方だけを確かめる (crates/sake-lint/src/tests.rs)。
if [[ -n "${CHECK_BASE:-}" && "$part" == lint ]]; then
    python3 -B scripts/ci/affected.py lint "$CHECK_BASE" target/lint-changed.txt
    SAKE_LINT_CHANGED="$PWD/target/lint-changed.txt"
    export SAKE_LINT_CHANGED
fi
# sake-guestbuild は doctest では通常のライブラリとしても作る。先に作るビルド用と行番号情報をそろえ、ゲストと依存する
# ライブラリの作り直しを避ける。
cargo_profile=(--config 'profile.test.package.sake-guestbuild.debug="line-tables-only"')

if [[ "$part" != lint ]]; then
    # 機械のフォント (リポジトリに入れない msgothic.ttc と meiryo.ttc) を target/fonts に置く (システムのフォントの層が読む)。
    scripts/ci/fonts.sh
    # 本物の Linux と比べる試験 (crates/sake-linux/tests/native.rs) は、musl を結合したゲストを rustc で作る。
    if grep -q '^sake-linux::native ' "$listed"; then
        rustup target add i686-unknown-linux-musl
    fi
    # Node のホストの試験 (crates/sake-node/tests/node.rs) が動かす sake_node.wasm。
    if grep -q '^sake-node::node ' "$listed"; then
        cargo build -p sake-node --target wasm32-unknown-unknown --release --locked
    fi
fi
junit="target/nextest/ci/junit.xml"
# 今回の nextest が新しく作った結果だけを読む。
rm -f -- "$junit"
cargo nextest run "${packages[@]}" --locked --no-run "${cargo_profile[@]}"
started=$SECONDS
cargo nextest run "${packages[@]}" --locked --profile ci "${cargo_profile[@]}" "${filters[@]}"
elapsed=$((SECONDS - started))
if [[ "${#documented[@]}" -gt 0 ]]; then
    cargo test "${documented[@]}" --locked --doc "${cargo_profile[@]}"
fi

read -r tests skipped < <(python3 -I - "$junit" <<'PY'
import sys, xml.etree.ElementTree as ET
root = ET.parse(sys.argv[1]).getroot()
cases = root.iter("testcase")
total = skipped = 0
for case in cases:
    total += 1
    if case.find("skipped") is not None:
        skipped += 1
print(total, skipped)
PY
)
echo "試験 $tests 件、飛ばした試験 $skipped 件、${elapsed} 秒 (ビルドを除く)"
python3 -I - "$junit" <<'PY'
import sys, xml.etree.ElementTree as ET
root = ET.parse(sys.argv[1]).getroot()
cases = sorted(root.iter("testcase"), key=lambda c: -float(c.get("time", "0")))
print("遅い試験:")
for case in cases[:10]:
    print(f"  {float(case.get('time', '0')):7.2f} 秒  {case.get('classname')} {case.get('name')}")
PY

if [ "$skipped" -ne 0 ]; then
    echo "走らなかった試験がある" >&2
    exit 1
fi
python3 -I - "$junit" "$listed" "$part" <<'PY'
import sys, xml.etree.ElementTree as ET
root = ET.parse(sys.argv[1]).getroot()
ran = {f"{case.get('classname')} {case.get('name')}" for case in root.iter("testcase")}
with open(sys.argv[2], encoding="utf-8") as listed_file:
    listed = {line.strip() for line in listed_file if line.strip()}
# 分けて動かすときは、受け持つ crate の行とだけ照合する (どの行も lint か product のちょうど一方が受け持つ)。
if sys.argv[3] != "all":
    listed = {name for name in listed if name.startswith(("sake-lint ", "sake-lint::")) == (sys.argv[3] == "lint")}
gone = sorted(listed - ran)
new = sorted(ran - listed)
for name in gone:
    print(f"走らせるはずの試験が走らなかった (消した・名前を変えた): {name}", file=sys.stderr)
for name in new:
    print(f"docs/tests.txt に無い試験が走った (足す): {name}", file=sys.stderr)
sys.exit(1 if gone or new else 0)
PY
