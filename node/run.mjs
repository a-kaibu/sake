// sake を Node で動かす: node node/run.mjs <sake_node.wasm> <実行ファイル> <記憶域の根> [--fonts <ディレクトリ>] [--stdin <ファイル|->] [--screen <大きさ>] [--compat <互換設定>] [--measured-font-list] [--undrawn-menus] [--opengl-driver] [-- 引数…] [--reference] [--baseline] [--speakers none] [--codepage 932|1252] [--repeat N] [--steps N] [--bench] [--cache ファイル] [--first <実行ファイル> <命令の数>]
// Windows の実行ファイルは、同じディレクトリの DLL を添えて、ファイルの名前で動かす。
//      node node/run.mjs <sake_node.wasm> <実行ファイル> <記憶域の根> [--reference] [--speakers none] [--codepage 932|1252] [--steps N] --save <保存のファイル> <命令の数>
//      node node/run.mjs <sake_node.wasm> <保存のファイル> <記憶域の根> [--reference] --open
//      node node/run.mjs <sake_node.wasm> <Mac の実行ファイル> <記憶域の根> [--reference] [--eager] [--steps N] --mac [引数…]
//      node node/run.mjs <sake_node.wasm> <Linux の実行ファイル> <記憶域の根> [--reference] [--eager] [--steps N] [--env 名前=値] [--mount ゲストの名前=ホストの名前] [--cache ファイル] --linux [引数…]
//
// ゲストの標準出力はそのまま標準出力へ出す。終了コードはゲストの終了コード (終了しなかったら 1)。
// --mac なら Mac のコマンド (静的リンクの x86-64) として、--linux なら Linux のコマンド (i386・x86-64・Arm64) として、残りの引数を
// 渡して動かす。--mount はホストのファイルかディレクトリをゲストの木に写し (動的リンカと共有ライブラリなど。何度でも指定できる)、
// --env はゲストの環境変数を足す (どちらも Linux だけ)。--cache F (Windows と Linux) は翻訳の結果を F に保存し、次の実行で使う。Linux のコマンドの標準入力は、このコマンドの標準入力の全て。--eager は初めて実行するときから訳す。
// --save F N は、N 命令まで実行した所の実行の全体をファイル F に保存して、そこで止める。--open はその保存の続きを終わるまで動かす。
// 環境変数 SAKE_METRICS にファイルの名前があれば、測った値 (起動・実行の時間、翻訳の量、
// 記憶の大きさ) を JSON で書く。--repeat N なら同じ実行を同じ Sake で N 回繰り返し (翻訳した
// module を返し、空いた番号を使い直すことを確かめる)、最後の実行の値を書く。--first E N なら、先に同じ Sake で
// 実行ファイル E を N 命令で止め (結果は使わない)、その後で <実行ファイル> を実行する (前の実行の翻訳が次の実行
// から届かないことを確かめる)。

import { createHash } from "node:crypto";
import fs from "node:fs";

import { entries, parseMount } from "./mount.mjs";
import { PROGRAM_FLAGS, PROGRAM_VALUED, chosen, given, refuse } from "./program.mjs";
import { Sake } from "./sake.mjs";

const [wasm, exe, root, ...words] = process.argv.slice(2);
// --mac か --linux より後ろはゲストの引数で、ホストの指定ではない。
const command = words.findIndex((word) => word === "--mac" || word === "--linux");
// Windows の実行ファイルの引数は -- の後。
const dashes = command === -1 ? words.indexOf("--") : -1;
const end = command !== -1 ? command : dashes !== -1 ? dashes : words.length;
const [rest, guestWords] = [words.slice(0, end), words.slice(end + 1)];
if (wasm === undefined || exe === undefined || root === undefined) {
  process.stderr.write("使い方: node node/run.mjs <sake_node.wasm> <実行ファイル> <記憶域の根> [--reference] [--baseline] [--speakers none] [--codepage 932|1252] [--repeat N] [--steps N] [--bench] [--first <実行ファイル> <命令の数>]\n");
  process.exit(2);
}
const translate = !rest.includes("--reference");
// --baseline は全てのブロックを baseline で訳す (演算の import と受け口の jit_high を通る)。
const baseline = rest.includes("--baseline");
const sake = new Sake(root, { profile: Boolean(process.env.SAKE_METRICS) });
await sake.load(wasm);
const speakers = rest.includes("--speakers") ? rest[rest.indexOf("--speakers") + 1] : "virtual";
const codepage = rest.includes("--codepage") ? Number(rest[rest.indexOf("--codepage") + 1]) : 932;
const repeat = rest.includes("--repeat") ? Number(rest[rest.indexOf("--repeat") + 1]) : 1;
// --steps N は命令の数の上限 (既定は sake.mjs の 10 億)、--bench は BENCH-WAIT の行に答えてクリックする。
const stepLimit = rest.includes("--steps") ? BigInt(rest[rest.indexOf("--steps") + 1]) : undefined;
const bench = rest.includes("--bench");
const image = fs.readFileSync(exe);
// Windows の実行ファイルに添えるもの (同じディレクトリの DLL と、指定のフォント・標準入力・引数など)。
const named = chosen(rest, PROGRAM_VALUED, PROGRAM_FLAGS);
if (named.has("--compat") && rest.includes("--speakers")) refuse("--compat と --speakers は一緒に使えない (互換設定が音の装置を決める)");
const program = command === -1 && !rest.includes("--open") ? given(exe, named, guestWords) : undefined;
// 終了コードは process.exitCode に置き、module の終わりまで進んで終える。process.exit で終わると、Node 24 は裏の仕事の
// thread を isolate を片付けずに待つので、Sparkplug の翻訳が GC を待っていると終わらない (参照実行器だけの run も数千回に
// 一度止まった)。
function execute() {
  const commandOptions = { translate, eager: rest.includes("--eager"), stepLimit };
  // 繰り返せる選択肢 `name` の値。
  const values = (name) => rest.flatMap((word, at) => (word === name ? [rest[at + 1]] : []));
  if (words[command] === "--linux") {
    commandOptions.input = fs.readFileSync(0);
    commandOptions.environment = values("--env");
  }
  const [cache] = values("--cache");
  const build = cache === undefined ? undefined : createHash("sha256").update(fs.readFileSync(wasm)).digest();
  const mounts = values("--mount").map(parseMount);
  // --cache のファイルがあれば、その翻訳を持たせて `call` を呼び、今の翻訳を書き戻す。
  const cached = (call) => {
    const translations = cache === undefined ? undefined : { build, saved: fs.existsSync(cache) ? fs.readFileSync(cache) : undefined };
    const result = call(translations);
    if (result.translations?.length) fs.writeFileSync(cache, result.translations);
    return result;
  };
  const start = () => {
    if (rest.includes("--open")) return sake.resume(image, { translate });
    if (command === -1) return cached((translations) => sake.run(image, { translate, baseline, speakers, codepage, stepLimit, bench, given: program, translations }));
    if (words[command] === "--mac") return sake.runMac(image, [exe, ...guestWords], commandOptions);
    return cached((translations) => sake.runLinux(image, [exe, ...guestWords], { ...commandOptions, mounts: entries(mounts), translations }));
  };
  if (rest.includes("--first")) {
    const at = rest.indexOf("--first");
    sake.run(fs.readFileSync(rest[at + 1]), { translate, speakers, codepage, stepLimit: BigInt(rest[at + 2]) });
  }
  let result = start();
  for (let more = 1; more < repeat; more += 1) result = start();
  return result;
}

// 実行の結果を書き、終了コードを返す。
function report(result) {
  if (process.env.SAKE_METRICS) {
    const milliseconds = (nanos) => Number(nanos) / 1e6;
    const metrics = {
      translate,
      end: result.report.end,
      steps: Number(result.report.steps),
      time_ns: Number(result.report.time ?? 0),
      load_ms: milliseconds(result.loadNanos),
      run_ms: milliseconds(result.runNanos),
      instantiate_ms: milliseconds(result.instantiateNanos),
      block_compile_ms: milliseconds(result.blockCompileNanos),
      block_instance_ms: milliseconds(result.blockInstanceNanos),
      link_ms: milliseconds(result.linkNanos),
      module_count: result.moduleCount,
      link_writes: result.linkWrites,
      load_read_ms: milliseconds(result.loadReadNanos),
      load_compile_ms: milliseconds(result.loadCompileNanos),
      load_instance_ms: milliseconds(result.loadInstanceNanos),
      load_adapters_ms: milliseconds(result.loadAdaptersNanos),
      first_call_ms: milliseconds(result.firstCallNanos),
      first_calls: result.firstCalls,
      sake_memory_bytes: result.memoryBytes,
      rss_bytes: process.memoryUsage().rss,
      compiled: Number(result.report.compiled ?? 0),
      interpreted: Number(result.report.interpreted ?? 0),
      translated: Number(result.report.translated ?? 0),
      invalidated: Number(result.report.invalidated ?? 0),
      fused: Number(result.report.fused ?? 0),
      blocks: Number(result.report.blocks ?? 0),
      wasm_bytes: Number(result.report.wasm_bytes ?? 0),
      peak_guest_bytes: Number(result.report.peak_guest_bytes ?? 0),
      memory_calls: result.counts.memory,
      helper_calls: result.counts.helper,
      block_calls: result.counts.call,
      live_blocks: sake.liveBlocks(),
      linked_slots: sake.linkedSlots(),
      block_slots: sake.blocks.length,
    };
    fs.writeFileSync(process.env.SAKE_METRICS, `${JSON.stringify(metrics, null, 2)}\n`);
  }
  // ベンチは台本の終わり (BENCH-END) でホストが止める (Halted)。それは成功。
  if (bench && result.report.end === "Halted") {
    process.stderr.write(`sake: ベンチの台本が終わった (${result.report.steps} 命令)\n`);
    return 0;
  }
  if (!/^(Exited|Signaled)/.test(result.report.end)) {
    process.stderr.write(`sake: ${result.report.end ?? `error ${result.report.error}`}\n`);
    return 1;
  }
  return result.code;
}

if (rest.includes("--save")) {
  const at = rest.indexOf("--save");
  fs.writeFileSync(rest[at + 1], sake.save(image, BigInt(rest[at + 2]), { translate, speakers, codepage, stepLimit, given: program }));
} else {
  process.exitCode = report(execute());
}
