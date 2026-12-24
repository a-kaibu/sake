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
# 使い、毎朝の run (.github/workflows/nightly.yml) は空のまま全てを走らせる。選んだ試験は全て走らなければならない。多ければ、いくつかの
# runner に分ける: TEST_SHARE (`番目/数`) の組だけを走らせる (affected.py jobs が組の一覧を出す)。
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
# 走らせる試験の行、絞り込みの引数、作り方の引数 (どの cargo にも同じものを渡す。違うと sake をもう一度作る)、走らせる doctest の crate。作る crate と試験の binary は packages に入れる。変えた所だけのときは、
# 単体試験 (lib) と名前のある binary (test) の二組を順に作って走らせる。
listed="docs/tests.txt"
groups=(whole)
filters=()
# Cargo.toml の表は sake を最適化しない (作り直しを速くする)。全ての試験を走らせるときは最適化する。
profile=(--config 'profile.test.package.sake.opt-level=2')
documented=("${packages[@]}")
if [[ -n "${CHECK_BASE:-}" && "$part" == product ]]; then
    chosen="target/chosen"
    python3 -B scripts/ci/affected.py tests "$CHECK_BASE" "$chosen" "${TEST_SHARE:-0/1}"
    listed="$chosen/tests.txt"
    # sake の単体試験は、sake のライブラリの中に作って一度にコンパイルする (crates/sake-unit)。
    export RUSTC_WRAPPER="$PWD/scripts/ci/rustc-parallel.sh"
    # 変えた所の作り直しでは、LLVM が sake を最適化するのが一番長い (PR 370 で全体 42 秒のうち 24 秒)。LLVM の最適化を外し、小さい関数の展開だけを
    # rustc がする (rustc-parallel.sh)。作り直しは 42 秒から 22 秒になり、試験は 200 本で 35 秒から 55 秒になる。選ぶ試験は多くの PR で 150 本より
    # 少ない。全ての試験を走らせる毎朝の run は最適化する。
    profile=(--config 'profile.test.package.sake.opt-level=0')
    groups=()
    for group in lib test; do
        if [[ -s "$chosen/$group.packages" ]]; then groups+=("$group"); fi
    done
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
# build.rs の依存 (sake-guestbuild・toml など) は、試験も使う同じ crate と別のものとして作る。分けないと、cargo は両方が使う run でだけ作り方
# (LTO の渡し方と行番号の情報) を変え、選んだ試験の crate に sake-guestbuild があるか、doctest かで、ゲストを作る build.rs から sake の全てまで
# もう一度作っていた (2026-12-22、PR ごとに 48〜77 秒)。コードの分け方の数は、分けるためだけに既定 (256) と違う値にする。
export CARGO_PROFILE_TEST_BUILD_OVERRIDE_CODEGEN_UNITS=255

if [[ "$part" != lint ]]; then
    # 機械のフォント (リポジトリに入れない msgothic.ttc と meiryo.ttc) を target/fonts に置く (システムのフォントの層が読む)。
    scripts/ci/fonts.sh
    # 本物の Linux と比べる試験 (crates/sake-linux/tests/native.rs) は、musl を結合したゲストを rustc で作る。
    if grep -q '^sake-linux::native ' "$listed"; then
        rustup target add i686-unknown-linux-musl
    fi
    # Node のホストの試験 (crates/sake-node/tests/node.rs) が動かす sake_node.wasm。
    if grep -q '^sake-node::' "$listed"; then
        cargo build -p sake-node --target wasm32-unknown-unknown --release --locked
    fi
fi
# 組 $1 の、作る crate と絞り込みの引数を入れる。
take() {
    if [[ "$1" == whole ]]; then return 0; fi
    mapfile -t packages < "$chosen/$1.packages"
    mapfile -t filters < "$chosen/$1.filters"
}
for group in "${groups[@]}"; do
    take "$group"
    cargo nextest run "${packages[@]}" --locked --no-run "${profile[@]}"
done
junit="target/nextest/ci/junit.xml"
results=()
failed=0
started=$SECONDS
for group in "${groups[@]}"; do
    take "$group"
    # 今回の nextest が新しく作った結果だけを読む。
    rm -f -- "$junit" "$junit.$group"
    cargo nextest run "${packages[@]}" --locked --profile ci "${profile[@]}" "${filters[@]}" || failed=$?
    if [[ -f "$junit" ]]; then
        mv -- "$junit" "$junit.$group"
        results+=("$junit.$group")
    fi
done
elapsed=$((SECONDS - started))
if [[ "$failed" -ne 0 ]]; then exit "$failed"; fi
if [[ "${#documented[@]}" -gt 0 ]]; then
    cargo test "${documented[@]}" --locked --doc "${profile[@]}"
fi

read -r tests skipped < <(python3 -I - "${results[@]}" <<'PY'
import sys, xml.etree.ElementTree as ET
cases = [case for path in sys.argv[1:] for case in ET.parse(path).getroot().iter("testcase")]
total = skipped = 0
for case in cases:
    total += 1
    if case.find("skipped") is not None:
        skipped += 1
print(total, skipped)
PY
)
echo "試験 $tests 件、飛ばした試験 $skipped 件、${elapsed} 秒 (ビルドを除く)"
python3 -I - "${results[@]}" <<'PY'
import sys, xml.etree.ElementTree as ET
cases = [case for path in sys.argv[1:] for case in ET.parse(path).getroot().iter("testcase")]
cases = sorted(cases, key=lambda c: -float(c.get("time", "0")))
print("遅い試験:")
for case in cases[:10]:
    print(f"  {float(case.get('time', '0')):7.2f} 秒  {case.get('classname')} {case.get('name')}")
PY

if [ "$skipped" -ne 0 ]; then
    echo "走らなかった試験がある" >&2
    exit 1
fi
python3 -I - "$listed" "$part" "${results[@]}" <<'PY'
import sys, xml.etree.ElementTree as ET
# 一覧では、sake の単体試験は、どちらの実行ファイルで走っても crate の名前で書く。
binaries = {"sake-unit::unit": "sake"}
cases = [case for path in sys.argv[3:] for case in ET.parse(path).getroot().iter("testcase")]
ran = {f"{binaries.get(case.get('classname'), case.get('classname'))} {case.get('name')}" for case in cases}
with open(sys.argv[1], encoding="utf-8") as listed_file:
    listed = {line.strip() for line in listed_file if line.strip()}
# 分けて動かすときは、受け持つ crate の行とだけ照合する (どの行も lint か product のちょうど一方が受け持つ)。
if sys.argv[2] != "all":
    listed = {name for name in listed if name.startswith(("sake-lint ", "sake-lint::")) == (sys.argv[2] == "lint")}
gone = sorted(listed - ran)
new = sorted(ran - listed)
for name in gone:
    print(f"走らせるはずの試験が走らなかった (消した・名前を変えた): {name}", file=sys.stderr)
for name in new:
    print(f"docs/tests.txt に無い試験が走った (足す): {name}", file=sys.stderr)
sys.exit(1 if gone or new else 0)
PY
