#!/usr/bin/env bash
# 性能のゲート (B5)。Node のホストで試験のゲストを動かし、docs/bench.json の基準と
# docs/memory-budget.json の記憶の予算に比べる (node/bench.mjs)。
#
# ゲートの効き目は最後に確かめる。
set -euo pipefail

cd "$(dirname "$0")/../.."

node node/bench.mjs --test-ab

cargo build -p sake-node --target wasm32-unknown-unknown --release --locked
guests=target/bench/guest
cargo run -q --locked -p sake-testkit --bin sake-guest -- "$guests"
wasm=target/wasm32-unknown-unknown/release/sake_node.wasm

# 変更前 (scripts/ci/bench-base.sh) を別の作業木に出し、同じ機械で交互に測って時間の退行を確かめる (レビュー 4db864a F02)。
base="$(scripts/ci/bench-base.sh)"
before=target/bench/before
git worktree remove --force "$before" 2>/dev/null || rm -rf "$before"
git worktree prune
git worktree add --detach "$before" "$base"

# 変更前の sake_node.wasm と sake は、main の bench が自分のコミットの成果物として残したもの (CI のキャッシュ
# sake-bench-built-<sha>) があれば使い、無ければ作業木で作る (作ると 2 分ほどかかる)。このコミットの成果物は、後の PR
# の変更前として同じ置き場へ残す (CI は main への push のときだけ保存する)。置き場には一つのコミットの分だけを置く。
built="${SAKE_BENCH_BUILT:-$HOME/.cache/sake-bench-built}"
before_wasm="$before/target/wasm32-unknown-unknown/release/sake_node.wasm"
before_sake="$before/target/release/sake"
if [ -f "$built/$base/sake_node.wasm" ] && [ -x "$built/$base/sake" ]; then
    echo "変更前 ($base) の成果物をキャッシュから使う"
    mkdir -p "$(dirname "$before_wasm")" "$(dirname "$before_sake")"
    cp "$built/$base/sake_node.wasm" "$before_wasm"
    cp "$built/$base/sake" "$before_sake"
else
    echo "変更前 ($base) の成果物がキャッシュに無いので作る"
    (cd "$before" && CARGO_TARGET_DIR="$PWD/target" cargo build -p sake-cli --release --locked)
    (cd "$before" && CARGO_TARGET_DIR="$PWD/target" cargo build -p sake-node --target wasm32-unknown-unknown --release --locked)
fi
cargo build --release --locked -p sake-cli
head="$(git rev-parse HEAD)"
rm -rf "$built"
mkdir -p "$built/$head"
cp "$wasm" "$built/$head/sake_node.wasm"
cp target/release/sake "$built/$head/sake"

node node/bench.mjs "$wasm" "$guests" --against "$before"

# 数のゲート (sake-bench): 試験のゲストを偽のホストで動かし、ホストの CPU の命令 (Cachegrind)・確保・翻訳・
# 参照実行器へ落ちた理由・ホストの境界・段の回数を、変更前の作業木で同じ機械が測った数と照らす。表はリポジトリに
# 置かない (PR ごとに書き直す表が衝突の元だった)。増えた数があれば落ち、減った数などは CI の要約に書く。
# 増えるのを認める PR にはラベル perf-increase を付ける (ジョブを再実行すれば読み直す)。main への push は合流済み
# なので、増えた数も報告だけにする。
before_counts="$PWD/target/bench/before-counts"
rm -rf "$before_counts"
(cd "$before" && target/release/sake bench --update --table "$before_counts")
# 表を docs/perf-counts に置いていた頃の変更前は、生成物の一覧を作業木の docs/codegen に書く。
if [ ! -d "$before_counts/codegen" ] && [ -d "$before/docs/codegen" ]; then
    cp -r "$before/docs/codegen" "$before_counts/codegen"
fi
gate=(--table "$before_counts")
if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
    gate+=(--summary "$GITHUB_STEP_SUMMARY")
fi
if [ "${GITHUB_EVENT_NAME:-}" = "push" ]; then
    gate+=(--allow-increase)
elif [ -n "${PR_NUMBER:-}" ] && gh api "repos/$GITHUB_REPOSITORY/issues/$PR_NUMBER/labels" --jq '.[].name' | grep -qx perf-increase; then
    echo "PR にラベル perf-increase がある: 増えた数も報告だけにする"
    gate+=(--allow-increase)
fi
target/release/sake bench "${gate[@]}"

# ゲートが退行を検出できることも確かめる: 呼び返しの数の基準を一つ減らした写し、実行時間の比の
# 下限を測った比より上げた写し、記憶の予算を測った値より下げた写しでは、その理由で落ちなければならない。
# シナリオは動かし直さず、上で測った値 (target/bench/result.json) で確かめる (--measured)。
result=target/bench/result.json
broken="$(mktemp)"
why="$(mktemp)"
trap 'rm -f "$broken" "$why"' EXIT
# 写しを渡した実行 ("$@") が落ち、その理由に $1 を含むことを確かめる。
refused() {
    local reason="$1"
    shift
    if "$@" > /dev/null 2> "$why"; then
        return 1
    fi
    grep -qF -- "$reason" "$why"
}
for change in \
    'bench.scenarios.headless_v8.baseline.helper_calls -= 1|headless_v8.helper_calls' \
    'bench.scenarios.compute_v8.baseline.modules -= 1|compute_v8.modules' \
    'bench.speedups[0].min = 1000|下限 1000' \
    'bench.scenarios.headless_v8.baseline.engine_bytes += 1|headless_v8.engine_bytes'; do
    node -e '
const fs = require("node:fs");
const bench = JSON.parse(fs.readFileSync("docs/bench.json", "utf8"));
eval(process.argv[2]);
fs.writeFileSync(process.argv[1], JSON.stringify(bench));
' "$broken" "${change%%|*}"
    if ! SAKE_BENCH="$broken" refused "${change##*|}" node node/bench.mjs "$wasm" "$guests" --measured "$result"; then
        echo "基準を変えた写し (${change%%|*}) をゲートが「${change##*|}」で拒まなかった (ゲートが効いていない)" >&2
        cat "$why" >&2
        exit 1
    fi
    echo "ok        退行した写し (${change%%|*}) をゲートが拒んだ"
done
# 写しを変えなければ通る (上の拒みが --measured の読み違いでないこと)。
if ! node node/bench.mjs "$wasm" "$guests" --measured "$result" > /dev/null; then
    echo "測った値をそのまま渡した実行 (--measured) がゲートに落ちた" >&2
    exit 1
fi
echo "ok        測った値をそのまま渡した実行はゲートを通った"
# 前後の比較の効き目: 変更後の実行の時間を 1.5 倍にすると、その比較で落ちなければならない (一つのシナリオで足りる)。
if ! SAKE_BENCH_SLOWDOWN=1.5 refused "二度とも上限" node node/bench.mjs "$wasm" "$guests" --measured "$result" --against "$before" --ab-only headless_v8; then
    echo "変更後を 1.5 倍に遅らせた実行を前後の比較が拒まなかった (時間の退行を検出できない)" >&2
    cat "$why" >&2
    exit 1
fi
echo "ok        変更後を遅らせた実行を前後の比較が拒んだ"
budget="$(mktemp)"
trap 'rm -f "$broken" "$why" "$budget"' EXIT
node -e '
const fs = require("node:fs");
const budget = JSON.parse(fs.readFileSync("docs/memory-budget.json", "utf8"));
budget.parts.engine.max_bytes = 1;
fs.writeFileSync(process.argv[1], JSON.stringify(budget));
' "$budget"
if ! SAKE_BUDGET="$budget" refused "記憶の engine" node node/bench.mjs "$wasm" "$guests" --measured "$result"; then
    echo "Wasm の実行器の予算を 1 バイトにした写しをゲートが拒まなかった (予算が効いていない)" >&2
    cat "$why" >&2
    exit 1
fi
echo "ok        予算を超えた写しをゲートが拒んだ"
# 契約が破れたら --update は基準を書き直さない (--update は測り直す)。
cp docs/bench.json "$broken"
if SAKE_BENCH="$broken" SAKE_BUDGET="$budget" node node/bench.mjs "$wasm" "$guests" --update > /dev/null 2>&1 || ! cmp -s docs/bench.json "$broken"; then
    echo "予算を超えたのに --update が通った、または基準を書き直した" >&2
    exit 1
fi
echo "ok        予算を超えた --update は基準を書き直さなかった"

# 数のゲートの効き目: 変更後を測った表の写しの数を一つ減らす (確保・翻訳・生成した命令の数) か、ホストの CPU の命令
# の数を 1 割減らすと、変更後は増えたことになり、落ちなければならない。写しそのままと、増えたのを認めたときは通る。
counts="$(mktemp -d)"
probed="$(mktemp -d)"
trap 'rm -f "$broken" "$why" "$budget"; rm -rf "$counts" "$probed"' EXIT
for scenario in headless.optimizing codegen.cmp-jb codegen.ram-loop; do
    target/release/sake bench --update --table "$probed" --only "$scenario" > /dev/null
done
for scenario in headless.optimizing codegen.cmp-jb; do
    if ! target/release/sake bench --table "$probed" --only "$scenario" > /dev/null 2>&1; then
        echo "同じ木を測った表 ($scenario) を数のゲートが拒んだ (数が測るたびに変わる)" >&2
        exit 1
    fi
done
echo "ok        同じ木を測った表を数のゲートが通した"
for change in \
    'headless.optimizing allocs -1' \
    'headless.optimizing jit.translated -1' \
    'headless.optimizing instructions *0.9' \
    'codegen.cmp-jb path.total -1' \
    'codegen.ram-loop ssa.flags -1'; do
    rm -rf "$counts" && cp -r "$probed" "$counts"
    python3 -I - "$counts" "$change" <<'PY'
import sys
directory, change = sys.argv[1:]
scenario, name, edit = change.split(" ")
path = f"{directory}/{scenario}.tsv"
lines = []
found = False
for line in open(path, encoding="utf-8"):
    fields = line.rstrip("\n").split("\t")
    if len(fields) == 2 and fields[0] == name:
        value = int(fields[1])
        if value == 0:
            sys.exit(f"{scenario} の {name} が 0 で減らせない (別の数を選び直す)")
        fields[1] = str(int(value * float(edit[1:])) if edit[0] == "*" else value + int(edit))
        found = True
    lines.append("\t".join(fields) + "\n")
if not found:
    sys.exit(f"{scenario} の {name} が表に無い")
open(path, "w", encoding="utf-8").writelines(lines)
PY
    if target/release/sake bench --table "$counts" --only "${change%% *}" > /dev/null 2>&1; then
        echo "変更後が増えたことになる写し ($change) を数のゲートが通した (ゲートが効いていない)" >&2
        exit 1
    fi
    echo "ok        変更後が増えたことになる写し ($change) を数のゲートが拒んだ"
done
if ! target/release/sake bench --table "$counts" --only codegen.ram-loop --allow-increase > /dev/null 2>&1; then
    echo "増えたのを認めた (--allow-increase) のに数のゲートが落ちた" >&2
    exit 1
fi
echo "ok        増えたのを認めた実行を数のゲートが通した"
