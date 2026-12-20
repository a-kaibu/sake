#!/usr/bin/env bash
# 全ての試験を動かし、時間の予算と試験の数を確かめる。
#
# - cargo nextest で一度だけビルドし、並べて動かす。一つの試験の上限は .config/nextest.toml。
# - 試験を外す属性は sake-lint の no-skipped-tests が拒否し、ここでは飛ばした試験が 0 である
#   ことを結果 (JUnit) と照合する。
# - Node のホストの試験のため、先に sake_node.wasm を作る (wasm32-unknown-unknown)。
# - 走った試験の名前 (binary と試験の名前) の集まりは docs/tests.txt と同じでなければならない。
#   消えた試験があれば失敗し (試験を減らして速くしない。一つ消して別の一つを足しても見つける)、
#   増えた試験は docs/tests.txt に足す。
# - 時間で落とすのは、一つの試験の上限 (.config/nextest.toml の terminate-after、止まった試験を見つける)
#   だけ。全体の時間は遅い試験と一緒に出すが、正しさの試験を全体の時間で落とさない: 走る機械の混み具合で
#   変わる時間で正しさの判定が揺れ、試験を足せなくなる (レビュー c874c9f §4)。速さの退行は、比べる条件を
#   揃えた測り方 (scripts/ci/bench.sh の、呼び返しの数と同じ機械での実行時間の比) で判定する。
set -euo pipefail

cd "$(dirname "$0")/../.."

# 機械のフォント (リポジトリに入れない msgothic.ttc) を target/fonts に置く (システムのフォントの層が読む)。
scripts/ci/fonts.sh

# 引数なしは常に従来と同じ全試験。CI の分割だけが追加のターゲットを渡す。
shard=""
selectors=()
require_tests=()
cargo_profile=()
if (( $# )); then
    if [[ $# != 2 || $1 != --shard || ! $2 =~ ^[0-3]$ ]]; then
        echo 'usage: scripts/ci/test.sh [--shard 0|1|2|3]' >&2
        exit 2
    fi
    shard=$2
    selected=$(python3 -I scripts/ci/test_shards.py select "$shard")
    mapfile -t selectors <<<"$selected"
    require_tests=(--no-tests fail)
fi

# Node のホストの試験 (crates/sake-node/tests/node.rs) が動かす sake_node.wasm。
if [[ -z "$shard" || "$shard" == 2 ]]; then
    cargo build -p sake-node --target wasm32-unknown-unknown --release --locked
fi
# 全対象を指定しない nextest が通常ビルドする example を分割でも落とさない。
if [[ "$shard" == 0 ]]; then
    # sake-guestbuild は doctest では通常のライブラリとしても作る。先に作るビルド用と
    # 行番号情報をそろえ、ゲストと依存するライブラリの作り直しを避ける。
    cargo_profile=(--config 'profile.test.package.sake-guestbuild.debug="line-tables-only"')
    cargo build --workspace --examples --profile test --locked "${cargo_profile[@]}"
fi
junit="target/nextest/ci/junit.xml"
if [[ -n "$shard" ]]; then
    # 分割では今回の nextest が新しく作った結果だけを受け付ける。
    rm -f -- "$junit"
fi
cargo nextest run --workspace --locked --no-run "${cargo_profile[@]}" "${selectors[@]}"
started=$SECONDS
cargo nextest run --workspace --locked --profile ci "${cargo_profile[@]}" "${selectors[@]}" "${require_tests[@]}"
elapsed=$((SECONDS - started))
if [[ -z "$shard" || "$shard" == 0 ]]; then
    cargo test --workspace --locked --doc "${cargo_profile[@]}"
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
if [[ -n "$shard" ]]; then
    # 全工程が成功してから、CI の集計用に試験名だけを渡す。
    python3 -I scripts/ci/test_shards.py write "$shard"
    exit 0
fi
python3 -I - "$junit" docs/tests.txt <<'PY'
import sys, xml.etree.ElementTree as ET
root = ET.parse(sys.argv[1]).getroot()
ran = {f"{case.get('classname')} {case.get('name')}" for case in root.iter("testcase")}
with open(sys.argv[2], encoding="utf-8") as listed_file:
    listed = {line.strip() for line in listed_file if line.strip()}
gone = sorted(listed - ran)
new = sorted(ran - listed)
for name in gone:
    print(f"docs/tests.txt にある試験が走らなかった (消した・名前を変えた): {name}", file=sys.stderr)
for name in new:
    print(f"docs/tests.txt に無い試験が走った (足す): {name}", file=sys.stderr)
sys.exit(1 if gone or new else 0)
PY
