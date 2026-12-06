// sake を Node (V8) で計測して動かす: node node/prof.mjs <sake_node.wasm> <実行ファイル> <記憶域の根> [-o <記録>] [--every N|--no-guest] [--reference] [--speakers none] [--steps N] [--bench] [--fresh-blocks] [--args <モジュール!名前,…>] [--args-limit N]
//
// 段 (翻訳・持ち上げ・生成・V8 の読み込みと初回呼び出し・実行)・Win32 API・kome の操作・ゲストの関数の枠の
// 記録と、出来事 (画面・入力・音・資源の量・停止)・熱いブロック・翻訳の数・実装していない import の記録
// ("sake-prof 2" の形) を書く (既定は sake.sakeprof)。--args の型に合う API は引数と戻り値も記録する。
// 読むのはネイティブの sake-prof (top・folded・flame・report・summary・diff)。ゲストの標準出力はそのまま標準出力へ出し、終了コードはゲストの終了コード (終了しなかったら 1)。
// 新しいゲームの読み込みの費用を測るなら --fresh-blocks (V8 が同じバイト列の機械語を使い回さない)。

import fs from "node:fs";

import { Sake } from "./sake.mjs";

const usage = "使い方: node node/prof.mjs <sake_node.wasm> <実行ファイル> <記憶域の根> [-o <記録>] [--every N|--no-guest] [--reference] [--speakers none] [--steps N] [--bench] [--fresh-blocks] [--args <モジュール!名前,…>] [--args-limit N]\n";
const [wasm, exe, root, ...rest] = process.argv.slice(2);
if (wasm === undefined || exe === undefined || root === undefined) {
  process.stderr.write(usage);
  process.exit(2);
}
const value = (flag) => (rest.includes(flag) ? rest[rest.indexOf(flag) + 1] : undefined);
if (rest.includes("--every") && rest.includes("--no-guest")) {
  process.stderr.write(`--every と --no-guest は一緒に使えない\n${usage}`);
  process.exit(2);
}
const every = rest.includes("--no-guest") ? 0n : BigInt(value("--every") ?? "10000");
if (every < 0n || (rest.includes("--every") && every === 0n)) {
  process.stderr.write(`--every の値は 1 以上の整数\n${usage}`);
  process.exit(2);
}
const argsLimit = Number(value("--args-limit") ?? "16");
if (!Number.isInteger(argsLimit) || argsLimit < 1 || (rest.includes("--args-limit") && !rest.includes("--args"))) {
  process.stderr.write(`--args-limit は --args と一緒に、1 以上の整数で\n${usage}`);
  process.exit(2);
}
const out = value("-o") ?? "sake.sakeprof";
const stepLimit = value("--steps") === undefined ? undefined : BigInt(value("--steps"));
const sake = new Sake(root, { freshBlocks: rest.includes("--fresh-blocks") });
await sake.load(wasm);
const result = sake.run(fs.readFileSync(exe), {
  translate: !rest.includes("--reference"),
  speakers: value("--speakers") ?? "virtual",
  stepLimit,
  bench: rest.includes("--bench"),
  record: true,
  every,
  args: value("--args") ?? "",
  argsLimit,
});
fs.writeFileSync(out, result.record);
process.stderr.write(`sake-prof: 記録を ${out} に書いた (${result.report.steps} 命令、${result.report.end})\n`);
if (rest.includes("--bench") && result.report.end === "Halted") process.exit(0);
process.exit(result.report.end.startsWith("Exited") ? result.code : 1);
