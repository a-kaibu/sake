#!/usr/bin/env bash
# 全ての試験を動かし、時間の予算と試験の数を確かめる。
#
# - cargo nextest で一度だけビルドし、並べて動かす。一つの試験の上限は .config/nextest.toml。
# - 試験を外す属性は sake-lint の no-skipped-tests が拒否し、ここでは飛ばした試験が 0 である
#   ことを結果 (JUnit) と照合する。
# - Node のホストの試験のため、先に sake_node.wasm を作る (wasm32-unknown-unknown)。
# - 走った試験の数は docs/test-count.txt の数を下回ってはならない (試験を減らして速くしない)。
#   増えたら、その数へ書き換える。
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
floor="$(tr -d '[:space:]' < docs/test-count.txt)"
if [ "$tests" -lt "$floor" ]; then
    echo "試験が $tests 件で、docs/test-count.txt の $floor 件より少ない (試験を減らさない)" >&2
    exit 1
fi
if [ "$tests" -gt "$floor" ]; then
    echo "試験が $floor 件から $tests 件に増えた。docs/test-count.txt を $tests にする" >&2
    exit 1
fi
if [ "$elapsed" -gt "$TOTAL_SECONDS" ]; then
    echo "試験の時間が予算を超えた: ${elapsed} 秒 > ${TOTAL_SECONDS} 秒" >&2
    exit 1
fi
