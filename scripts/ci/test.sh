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
# - 全体の時間 (ビルドを除く) が TOTAL_SECONDS を超えたら、遅い試験を名前つきで出して失敗する。
set -euo pipefail

cd "$(dirname "$0")/../.."

TOTAL_SECONDS=60

# Node のホストの試験 (crates/sake-node/tests/node.rs) が動かす sake_node.wasm。
cargo build -p sake-node --target wasm32-unknown-unknown --release --locked
cargo nextest run --workspace --locked --no-run
started=$SECONDS
cargo nextest run --workspace --locked --profile ci
elapsed=$((SECONDS - started))
cargo test --workspace --locked --doc

junit="target/nextest/ci/junit.xml"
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
echo "試験 $tests 件、飛ばした試験 $skipped 件、${elapsed} 秒 (予算 ${TOTAL_SECONDS} 秒)"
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
if [ "$elapsed" -gt "$TOTAL_SECONDS" ]; then
    echo "試験の時間が予算を超えた: ${elapsed} 秒 > ${TOTAL_SECONDS} 秒" >&2
    exit 1
fi
