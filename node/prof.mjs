// sake を Node (V8) で計測して動かす: node node/prof.mjs <sake_node.wasm> <実行ファイル> <記憶域の根> [-o <記録>] [--every N|--no-guest] [--reference|--baseline] [--speakers none] [--codepage 932|1252] [--steps N] [--bench] [--args <モジュール!名前,…>] [--args-limit N]
//        [--fonts <ディレクトリ>] [--stdin <ファイル|->] [--screen <大きさ>] [--compat <互換設定>] [--measured-font-list] [--input <台本>] [--virtual-clock] [-- 引数…]
// 同じディレクトリの DLL を添えて、ファイルの名前で動かす。
// --input <台本> は時刻を決めた入力 (sake の記録の input の行) を届け、--virtual-clock は時刻を仕事と眠りでだけ進める。
// --baseline は最適化の段へ上げない翻訳 (ネイティブの --engine baseline)。
// --record <記録> はホストとのやり取りも記録する。--replay <記録> [--cross] は実行の代わりに記録を再生して計測する (記録と違えば終了コード 3。
// --cross は sake record や --reference の記録を、違う実行器で再生する)。
//
// 段 (翻訳・持ち上げ・生成・V8 の読み込みと初回呼び出し・実行)・Win32 API・kome の操作・ゲストの関数の枠の
// 記録と、出来事 (画面・入力・音・資源の量・停止)・熱いブロック・翻訳の数・実装していない import の記録
// ("sake-prof 2" の形) を書く (既定は sake.sakeprof)。--args の型に合う API は引数と戻り値も記録する。
// 読むのはネイティブの sake-prof (top・folded・flame・report・summary・diff)。ゲストの標準出力はそのまま標準出力へ出し、終了コードはゲストの終了コード (終了しなかったら 1)。

import fs from "node:fs";

import { PROGRAM_FLAGS, PROGRAM_VALUED, chosen, given, read, refuse } from "./program.mjs";
import { Sake } from "./sake.mjs";

const usage = "使い方: node node/prof.mjs <sake_node.wasm> <実行ファイル> <記憶域の根> [-o <記録>] [--every N|--no-guest] [--reference|--baseline] [--speakers none] [--codepage 932|1252] [--steps N] [--bench] [--args <モジュール!名前,…>] [--args-limit N]\n";
const [wasm, exe, root, ...words] = process.argv.slice(2);
// ゲストの引数は -- の後。
const dashes = words.indexOf("--");
const [rest, guestWords] = dashes === -1 ? [words, []] : [words.slice(0, dashes), words.slice(dashes + 1)];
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
const sake = new Sake(root);
await sake.load(wasm);
const named = chosen(rest, PROGRAM_VALUED, PROGRAM_FLAGS);
if (named.has("--compat") && rest.includes("--speakers")) refuse("--compat と --speakers は一緒に使えない (互換設定が音の装置を決める)");
const image = fs.readFileSync(exe);
const program = given(exe, named, guestWords);
const translate = !rest.includes("--reference");
const baseline = rest.includes("--baseline");
if (baseline && !translate) refuse("--reference と --baseline は一緒に使えない");
const meter = { every, args: value("--args") ?? "", argsLimit };
const traced = value("--record") ?? value("--replay");
if (rest.includes("--record") && rest.includes("--replay")) refuse("--record と --replay は一緒に使えない");
if (rest.includes("--cross") && !rest.includes("--replay")) refuse("--cross は --replay と一緒に使う");
if ((rest.includes("--record") || rest.includes("--replay")) && traced === undefined) refuse("--record と --replay には記録のファイルが要る");
const inputs = value("--input");
const virtualClock = rest.includes("--virtual-clock");
if (rest.includes("--input") && (inputs === undefined || rest.includes("--bench"))) refuse("--input には入力の台本のファイルが要り、--bench と一緒には使えない");
if (rest.includes("--replay") && (inputs !== undefined || virtualClock)) refuse("--input と --virtual-clock は --replay と一緒には使えない (記録の入力と時刻で動く)");
const script = inputs === undefined ? undefined : read(inputs);
if (traced !== undefined) {
  const recording = rest.includes("--record");
  const done = recording
    ? sake.record(image, program, { translate, baseline, script, virtualClock, speakers: value("--speakers") ?? "virtual", codepage: Number(value("--codepage") ?? 932), stepLimit, bench: rest.includes("--bench"), meter })
    : sake.replay(image, program, read(traced), { translate, baseline, cross: rest.includes("--cross"), meter });
  process.stderr.write(done.message);
  // 指定が使えなかったか、記録と違ったら、計測の記録は書かない (違えば終了コード 3)。
  if (done.code === 2 || (!recording && done.code !== 0)) process.exit(done.code === 2 ? 2 : 3);
  if (recording) fs.writeFileSync(traced, done.trace);
  fs.writeFileSync(out, done.profile);
  process.stderr.write(`sake-prof: 記録を ${out} に書いた\n`);
  process.exit(done.code);
}
const result = sake.run(image, {
  given: program,
  script,
  virtualClock,
  translate,
  baseline,
  speakers: value("--speakers") ?? "virtual",
  codepage: Number(value("--codepage") ?? 932),
  stepLimit,
  bench: rest.includes("--bench"),
  record: true,
  every,
  args: meter.args,
  argsLimit,
});
fs.writeFileSync(out, result.record);
process.stderr.write(`sake-prof: 記録を ${out} に書いた (${result.report.steps} 命令、${result.report.end})\n`);
if (rest.includes("--bench") && result.report.end === "Halted") process.exit(0);
process.exit(result.report.end.startsWith("Exited") ? result.code : 1);
