#!/usr/bin/env bash
# 配る sake_node.wasm を作って確かめる。できたものは target/wasm32-unknown-unknown/ship/sake_node.wasm。
#
# 作り方は Cargo.toml の [profile.ship] (全体を一つに最適化し、関数の名前とデバッグ情報を外す) と、番号と番地を短く書く
# --compress-relocations。--compress-relocations は名前の無い wasm にしか使えないので、release には付けられない。
#
# 確かめること: 実行に使わない節 (名前とデバッグ情報) が無い、大きさが上限を超えない、試験のゲスト headless が release と同じ
# golden (guest/headless.golden) を書く。
set -euo pipefail
cd "$(dirname "$0")/../.."

# バイト数の上限。API を足せば大きくなるので余裕を持たせてある。超えたら、上げる前に何が増えたかを調べる
# (docs/measurements.md「配る wasm の大きさ」)。
limit=20000000

rustup target add wasm32-unknown-unknown
cargo rustc -p sake-node --lib --target wasm32-unknown-unknown --profile ship --locked -- -C link-arg=--compress-relocations
wasm=target/wasm32-unknown-unknown/ship/sake_node.wasm
node --input-type=module - "$wasm" "$limit" << 'EOF'
import fs from "node:fs";
import zlib from "node:zlib";

const [path, limit] = process.argv.slice(2);
const bytes = fs.readFileSync(path);
const module = new WebAssembly.Module(bytes);
const unused = ["name", "producers", ".debug_info", ".debug_line", ".debug_str"].filter((section) => WebAssembly.Module.customSections(module, section).length > 0);
const line = `配る sake_node.wasm: ${bytes.length} バイト (Brotli で ${zlib.brotliCompressSync(bytes, { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 9 } }).length} バイト、上限 ${limit} バイト)`;
console.log(line);
if (process.env.GITHUB_STEP_SUMMARY) fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${line}\n`);
if (unused.length > 0) throw new Error(`実行に使わない節が残っている: ${unused.join(", ")}`);
if (bytes.length > Number(limit)) throw new Error("配る wasm が上限より大きい");
EOF

guests=target/ship-guest
cargo run -q --locked -p sake-testkit --bin sake-guest -- "$guests"
# headless.exe の終了コードは 42 (crates/sake-testkit の HEADLESS_EXIT)。
code=0
node node/run.mjs "$wasm" "$guests/headless.exe" "$guests" --codepage 1252 > "$guests/headless.out" || code=$?
cmp "$guests/headless.out" guest/headless.golden
[ "$code" -eq 42 ] || { echo "headless.exe の終了コードが $code" >&2; exit 1; }
echo "headless は golden と同じ"
