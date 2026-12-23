// 性能のゲート: node node/bench.mjs <sake_node.wasm> <ゲストのディレクトリ> [--against <変更前のリポジトリ>] [--update]
//
// 試験のゲストを Node のホストで、翻訳したブロック (V8) と参照実行器で何度か動かし、
// 数 (命令・翻訳・呼び返し・記憶) を docs/bench.json の基準と比べる。
// - 数は決まった入力から決まるので、基準と違えば落ちる (増えたら退行、減ったら基準を書き直す)。
// - 時間は記録した機械の時間と比べない: CI のランナーは CPU の種類も混み具合も毎回違い、記録した機械の時間との
//   比は 1.5 倍以上揺れる (同じコードで 436〜733 ms)。基準の時間は書き直すときの参考として残す。
// - 時間の退行は、同じ機械・同じプロセスで変更の前と後を交互に測って比べる (`--against`、レビュー 4db864a F02)。
//   変更前のリポジトリ (node/sake.mjs と、そこで作った sake_node.wasm) を交互に動かし、組ごとの
//   「後 / 前」の比の中央値が `ab.max_ratio` を超えたら落ちる。CI のランナーは隣の仕事に CPU を取られ、
//   20 ms ほどの実行の壁時計は 1.6 倍まで揺れた (コードを変えない PR と main で落ちた)。そこで前後の比較は:
//   - 壁時計ではなく、このプロセスの CPU 時間 (process.cpuUsage) を測る (待たされた時間を数えない)。
//   - `--single-threaded` の子プロセスで測る (V8 の背景のコンパイル・GC の CPU 時間と、それが終わる時機の
//     揺れを、測る実行の中へ決まった順で入れる)。
//   - 各側の sake_node.wasm の module は比べ終わるまで持ち続ける (`Side`)。Sake を毎回作り直すと、GC が module を片付けた
//     側だけ V8 が次の実行の中で訳し直し、変えていない側と比べて 2 倍の CPU 時間が何十組も続いた (GC の時機は
//     割り当てたバイト数で決まるので、測り直しても同じ側が遅いまま)。
//   - 組を測る前に各側を `ab.warm` 回ずつ動かす。初めの 20 回ほどは V8 が sake_node.wasm の関数を最適化し直す時間が、
//     関数ごとに違う回に入り、同じ速さでも比が 1.4 まで揺れる。温める回が 12 回だった頃は、420 組の中央値が 1.00 の
//     変更でも初めの 3 組の中央値が 1.15 になり、CI が二度とも上限を超えた。`SETTLED` 回より少なくしない。
//   - 組ごとに各側を `ab.runs` 回ずつ交互に動かし、各側の最小を取る (割り込まれた回を捨てる)。
//   - 中央値が上限を超えたら組を測り直し、二度とも超えたときだけ落ちる (本当の退行は二度とも超える)。
//   CPU 時間は実行の全体 (翻訳したブロックの Module・Instance・初回呼び出しを含む) を数える。翻訳した Wasm の
//   バイト数と命令の並びは数のゲート (wasm_bytes・engine_bytes・sake bench の生成物の一覧) が決まった値で確かめる。速度の比 (`speedups`) は翻訳したブロックが
//   参照実行器より何倍速いかで、前後の比較とは別に確かめる (両方が同じだけ遅くなると比は変わらない)。隣の仕事は
//   時間を延ばすだけなので、比には各側の回の最小の実行時間 (`run_ms`) を使い、シナリオは一回ずつ交互に動かす
//   (一つのシナリオの全ての回が混んだ間に入ると、中央値の比はコードを変えなくても 4 から 2.64 まで落ちた)。
// - 記憶は docs/memory-budget.json の内訳ごとの上限を超えたら落ちる。内訳はどれも測る (測らない内訳を予算に
//   書かない)。process はシナリオごとに別の Node のプロセスで一度動かしたときの最大の RSS (V8 が作った機械語、
//   Module・Instance、JavaScript のオブジェクト、GC 待ちを含む実際のプロセスの記憶)。記憶の値は繰り返した回の最大。
// `--update` なら、記憶の予算・速度の比・前後の比較 (`--against` があれば) を確かめてから、測った値で
// docs/bench.json の基準を書き直す (契約が破れていれば書き直さない。上限と比は変えない)。

import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import v8 from "node:v8";
import vm from "node:vm";
import { execFileSync } from "node:child_process";
import { pathToFileURL } from "node:url";

import { Sake } from "./sake.mjs";

const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
};

// 回の最小: 割り込まれて延びた回を捨てる。
const least = (values) => Math.min(...values);

// 全てのシナリオを `repeat` 回ずつ、一回ごとに交互に動かす順 (混んだ間を一つのシナリオに偏らせない)。
const interleaved = (names, repeat) => Array.from({ length: repeat }, () => names).flat();

// 前後の比較の一組: 各側の回の CPU 時間 (マイクロ秒) の最小の比 (後 / 前)。どちらも 0 なら 1。
function pairRatio(after, before) {
  const [a, b] = [least(after), least(before)];
  return b === 0 ? (a === 0 ? 1 : Infinity) : a / b;
}

// 前後の比較の判定: 一度目の組の比の中央値が上限以下なら通る。超えたら二度目の組を測り (`again`)、
// その中央値も超えたときだけ落ちる。返すのは測った中央値の並び。
async function verdict(firstRatios, again, maxRatio) {
  const medians = [median(firstRatios)];
  if (medians[0] > maxRatio) medians.push(median(await again()));
  return { medians, slower: medians.every((value) => value > maxRatio) };
}

// 前後の比較の片側。動かす口は `run` だけで、`open` が compile した module をこの値が持つ間、V8 は同じバイト列を読み込む
// どの Sake にも同じ機械語を使う。`execute(SakeClass, wasmPath)` が一回を動かす。
class Side {
  #module;
  #SakeClass;
  #wasmPath;
  #execute;

  constructor(module, SakeClass, wasmPath, execute) {
    this.#module = module;
    this.#SakeClass = SakeClass;
    this.#wasmPath = wasmPath;
    this.#execute = execute;
  }

  static async open(SakeClass, wasmPath, execute) {
    return new Side(await WebAssembly.compile(fs.readFileSync(wasmPath)), SakeClass, wasmPath, execute);
  }

  async run() {
    if (!(this.#module instanceof WebAssembly.Module)) throw new Error(`${this.#wasmPath} の module を持っていない`);
    return this.#execute(this.#SakeClass, this.#wasmPath);
  }
}

// V8 が sake_node.wasm の関数を最適化し終えるまでに各側を動かす回数。
const SETTLED = 40;

// 比べる前に温める回数が足りているか。
function settled({ warm }) {
  return warm >= SETTLED;
}

// 前後の比較: 各側を `warm` 回ずつ動かしてから、`pairs` 組の CPU 時間の比 (後 / 前) を測る。順は回ごとに入れ替える。
async function compare(sides, { warm, pairs, runs }) {
  const order = (at) => (at % 2 === 0 ? ["after", "before"] : ["before", "after"]);
  for (let run = 0; run < warm; run++) for (const side of order(run)) await sides[side].run();
  const ratios = [];
  for (let pair = 0; pair < pairs; pair++) {
    const got = { after: [], before: [] };
    for (let run = 0; run < runs; run++) for (const side of order(pair + run)) got[side].push((await sides[side].run()).cpuMicros);
    ratios.push(pairRatio(got.after, got.before));
  }
  return ratios;
}

v8.setFlagsFromString("--expose-gc");
const collect = vm.runInNewContext("gc");

// sake を作って読み込み、読み込みのごみ (読んだ sake_node.wasm の約 20 MB のバイト列など) を片付けてから渡す。片付けずに渡すと、
// V8 が実行の途中でそれを解放し、その時間が実行の CPU 時間に入る。解放の時間は malloc が大きさごとに選ぶ置き場で変わるので、
// 前と後で wasm の大きさが違うだけで、いつも同じ側が 2 ms ほど遅く出る。
async function loaded(SakeClass, guests, wasmPath) {
  const sake = new SakeClass(guests, { quiet: true, freshBlocks: true });
  await sake.load(wasmPath);
  // 読み込んだ job の間は、その job で触れたものが片付かないので、次の job まで待つ。
  await new Promise((resolve) => setTimeout(resolve, 0));
  collect();
  return sake;
}

if (process.argv[2] === "--test-ab") {
  // V8 が落ち着く前の回を比べない。
  assert.ok(settled({ warm: SETTLED }));
  assert.ok(!settled({ warm: SETTLED - 1 }));
  assert.ok(settled(JSON.parse(fs.readFileSync(new URL("../docs/bench.json", import.meta.url), "utf8")).ab));
  // 割り込まれた回 (大きい値) は最小で捨てる。
  assert.equal(pairRatio([100, 300, 100], [100, 100, 400]), 1);
  assert.equal(pairRatio([150, 160], [100, 120]), 1.5);
  assert.equal(pairRatio([0], [0]), 1);
  assert.equal(pairRatio([1], [0]), Infinity);
  // 一度だけ超えた揺れは通り、二度とも超えた退行は落ちる。超えなければ測り直さない。
  let measuredAgain = 0;
  const again = (ratios) => async () => { measuredAgain += 1; return ratios; };
  assert.deepEqual(await verdict([1.0, 1.1, 1.0], again([9]), 1.15), { medians: [1.0], slower: false });
  assert.equal(measuredAgain, 0);
  assert.deepEqual(await verdict([1.3, 1.4, 1.2], again([1.0, 1.05, 0.98]), 1.15), { medians: [1.3, 1.0], slower: false });
  assert.deepEqual(await verdict([1.5, 1.5, 1.5], again([1.5, 1.4, 1.6]), 1.15), { medians: [1.5, 1.5], slower: true });
  assert.equal(measuredAgain, 2);
  // 回の半分より多くが割り込まれても、最小は割り込まれない回の時間のまま。
  assert.equal(least([48, 47, 20, 49, 50]), 20);
  assert.deepEqual(interleaved(["a", "b"], 3), ["a", "b", "a", "b", "a", "b"]);
  // 側が生きている間は、実行と実行の間に GC が走っても module が残る (側を捨てれば片付くことも確かめ、試験が GC を起こせて
  // いることを示す)。温める回は比に入らない (遅い初めの 2 回を比べない)。
  const empty = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "sake-ab-")), "empty.wasm");
  fs.writeFileSync(empty, Uint8Array.of(0, 0x61, 0x73, 0x6d, 1, 0, 0, 0));
  const compile = WebAssembly.compile;
  const modules = [];
  WebAssembly.compile = async (bytes) => {
    const module = await compile(bytes);
    modules.push(new WeakRef(module));
    return module;
  };
  // WeakRef の指す値は、作ったか読んだ job の間は片付かないので、次の job まで待ってから集める。
  const alive = async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
    collect();
    return modules.map((module) => module.deref() !== undefined);
  };
  // 読み込みのごみは、実行の時間を測り始める前に片付いている。読み込んだ sake 自身は残る。
  const garbage = await loaded(class {
    async load() { this.bytes = new WeakRef(new Uint8Array(1 << 20)); }
  }, undefined, empty);
  assert.ok(garbage.bytes.deref() === undefined, "読み込みのごみが残っている");
  const calls = { after: 0, before: 0 };
  const fake = (name) => async () => ({ cpuMicros: ++calls[name] <= 2 ? 1000 : { after: 150, before: 100 }[name] });
  let sides = { after: await Side.open(undefined, empty, fake("after")), before: await Side.open(undefined, empty, fake("before")) };
  assert.deepEqual(await alive(), [true, true]);
  assert.deepEqual(await compare(sides, { warm: 2, pairs: 2, runs: 1 }), [1.5, 1.5]);
  assert.deepEqual(calls, { after: 4, before: 4 });
  sides = undefined;
  assert.deepEqual(await alive(), [false, false]);
  WebAssembly.compile = compile;
  fs.rmSync(path.dirname(empty), { recursive: true });
  process.exit(0);
}

// `--probe <wasm> <dir> <exe> <translate>`: 一度だけ動かし、このプロセスの記憶を JSON で出す (記憶の予算の process)。
if (process.argv[2] === "--probe") {
  const [wasm, dir, exe, translate] = process.argv.slice(3);
  const sake = new Sake(dir, { quiet: true });
  await sake.load(wasm);
  const result = sake.run(fs.readFileSync(path.join(dir, exe)), { translate: translate === "1" });
  if (!result.report.end.startsWith("Exited")) throw new Error(`${exe}: ${result.report.end}`);
  const heap = process.memoryUsage();
  process.stdout.write(`${JSON.stringify({ rss: process.resourceUsage().maxRSS * 1024, heap: heap.heapUsed })}\n`);
  process.exit(0);
}

const args = process.argv.slice(2);
const option = (name) => {
  const at = args.indexOf(name);
  return at < 0 ? undefined : args[at + 1];
};
const VALUED = ["--against", "--measured", "--ab-only"];
const positional = args.filter((arg, at) => !arg.startsWith("--") && !VALUED.includes(args[at - 1]));
const [wasm, dir] = positional;
const against = option("--against");
// `--measured <result.json>`: シナリオを動かさず、前の実行が書いた target/bench/result.json の値で契約と基準を確かめる
// (scripts/ci/bench.sh がゲートの効き目を、基準や予算を変えた写しで確かめるのに使う。測り直すと一回 7 秒かかる)。
const measuredPath = option("--measured");
// `--ab-only <シナリオ>`: 前後の比較をこのシナリオだけで測る (前後の比較の効き目を確かめるのに使う)。
const abOnly = option("--ab-only");
if (wasm === undefined || dir === undefined || VALUED.some((name) => args.includes(name) && option(name) === undefined) || (measuredPath !== undefined && args.includes("--update"))) {
  process.stderr.write("使い方: node node/bench.mjs <sake_node.wasm> <ゲストのディレクトリ> [--against <変更前のリポジトリ> [--ab-only <シナリオ>]] [--measured <result.json> | --update]\n");
  process.exit(2);
}
const update = args.includes("--update");
const repository = path.join(path.dirname(new URL(import.meta.url).pathname), "..");
// SAKE_BENCH で基準のファイルを差し替えられる (scripts/ci/bench.sh がゲートの効き目を確かめるのに使う)。
const benchPath = process.env.SAKE_BENCH ?? path.join(repository, "docs/bench.json");
// SAKE_BUDGET で記憶の予算のファイルを差し替えられる (同じく予算の効き目を確かめる)。
const budgetPath = process.env.SAKE_BUDGET ?? path.join(repository, "docs/memory-budget.json");
// SAKE_BENCH_SLOWDOWN (試験だけ): 変更後の実行の時間をこの倍にする (前後の比較の効き目を確かめる)。
const slowdown = Number(process.env.SAKE_BENCH_SLOWDOWN ?? 1);
const bench = JSON.parse(fs.readFileSync(benchPath, "utf8"));
const budget = JSON.parse(fs.readFileSync(budgetPath, "utf8"));

// ゲストのメモリの量は、差がこれ以下なら基準と同じとみなす (scripts/ci/trial_bench.py の MEMORY_SLACK と同じ)。sake が作る DLL は全ての
// プロセスに載り、関数を足す変更のどれでもページの単位で増える。照らす相手はいつも基準の数なので、少しずつ増えても合わせてこれを超えれば落ちる。
const MEMORY_SLACK = 64 * 1024;
const COUNTS = ["steps", "translated", "invalidated", "blocks", "wasm_bytes", "engine_bytes", "peak_guest_bytes", "memory_calls", "helper_calls", "block_calls", "modules"];
// 基準に書き、基準に無ければ落とす値: 数と、測った全ての時間 (名前が `_ms` で終わる値。測る時間を足せば基準にも入る)。
const recorded = (values) => [...COUNTS, ...Object.keys(values).filter((key) => key.endsWith("_ms"))];

const ms = (nanos) => Number(nanos) / 1e6;
const busy = (millis) => {
  const until = process.hrtime.bigint() + BigInt(Math.round(millis * 1e6));
  while (process.hrtime.bigint() < until);
};

// 読み込みを含めて一度動かす。Sake は毎回作り直す。ブロックは毎回違うバイト列で (sake.mjs はいつもそうする)、V8 が
// 前の回の機械語を使い回さない、新しいゲームで初めて訳したときの条件で測る。前後の比較の変更前の sake.mjs が、まだ
// 選べた版 (既定は使い回す) でも同じ条件にするため freshBlocks を渡す (今の sake.mjs は受けずに捨てる)。
// `cpuMicros` は実行 (と遅らせた分) のこのプロセスの CPU 時間。
async function once(SakeClass, wasmPath, scenario, factor) {
  const sake = await loaded(SakeClass, dir, wasmPath);
  const exe = fs.readFileSync(path.join(dir, scenario.exe));
  const cpu = process.cpuUsage();
  const result = sake.run(exe, { translate: scenario.translate });
  if (factor > 1) {
    const started = process.hrtime.bigint();
    busy(ms(result.runNanos) * (factor - 1));
    result.runNanos += process.hrtime.bigint() - started;
  }
  const used = process.cpuUsage(cpu);
  result.cpuMicros = used.user + used.system;
  return result;
}

// `--ab <wasm> <dir> <変更前のリポジトリ> <シナリオ> <組の数>`: 前後の比較の組を測り、組ごとの比を JSON で出す。
// 親が `--single-threaded` の子プロセスとして動かす。
if (process.argv[2] === "--ab") {
  // 背景のスレッドのある Node で測ると、背景のコンパイル・GC の終わる時機で比が揺れ、変えていない PR が落ちる。
  if (!process.execArgv.includes("--single-threaded")) throw new Error("--ab は node --single-threaded の子プロセスとして動かす");
  const [, , , abWasm, , against, name, pairs] = process.argv;
  const { Sake: Before } = await import(pathToFileURL(path.join(against, "node/sake.mjs")).href);
  const beforeWasm = path.join(against, "target/wasm32-unknown-unknown/release/sake_node.wasm");
  const scenario = bench.scenarios[name];
  const execute = (factor) => async (SakeClass, wasmPath) => {
    const result = await once(SakeClass, wasmPath, scenario, factor);
    if (!result.report.end.startsWith("Exited")) throw new Error(`${name} (${wasmPath}): ${result.report.end}`);
    return result;
  };
  const sides = { after: await Side.open(Sake, abWasm, execute(slowdown)), before: await Side.open(Before, beforeWasm, execute(1)) };
  const ratios = await compare(sides, { warm: bench.ab.warm, pairs: Number(pairs), runs: bench.ab.runs });
  process.stdout.write(`${JSON.stringify(ratios)}\n`);
  process.exit(0);
}

// シナリオを別の Node のプロセスで一度動かしたときの最大の RSS と V8 のヒープ。
function probe(scenario) {
  const out = execFileSync(process.execPath, [new URL(import.meta.url).pathname, "--probe", wasm, dir, scenario.exe, scenario.translate ? "1" : "0"], { encoding: "utf8" });
  return JSON.parse(out.trim().split("\n").pop());
}

const measured = measuredPath === undefined ? {} : JSON.parse(fs.readFileSync(measuredPath, "utf8"));
for (const name of Object.keys(bench.scenarios)) {
  if (measuredPath !== undefined && measured[name] === undefined) throw new Error(`${measuredPath} に ${name} の値が無い`);
}
const names = measuredPath === undefined ? Object.keys(bench.scenarios) : [];
const runs = new Map(names.map((name) => [name, []]));
for (const name of interleaved(names, bench.repeat)) runs.get(name).push(await once(Sake, wasm, bench.scenarios[name], slowdown));
for (const [name, results] of runs) {
  const scenario = bench.scenarios[name];
  for (const result of results) {
    if (!result.report.end.startsWith("Exited")) throw new Error(`${name}: ${result.report.end}`);
  }
  const last = results[results.length - 1];
  const most = (pick) => Math.max(...results.map(pick));
  const memory = probe(scenario);
  measured[name] = {
    steps: Number(last.report.steps),
    translated: Number(last.report.translated ?? 0),
    invalidated: Number(last.report.invalidated ?? 0),
    blocks: Number(last.report.blocks ?? 0),
    wasm_bytes: most((result) => Number(result.report.wasm_bytes ?? 0)),
    engine_bytes: most((result) => result.engineBytes),
    peak_guest_bytes: most((result) => Number(result.report.peak_guest_bytes)),
    memory_calls: last.counts.memory,
    helper_calls: last.counts.helper,
    block_calls: last.counts.call,
    // V8 に読み込ませた module の数 (まとめた module は一つ。ブロックごとに読み込むと増える)。
    modules: last.moduleCount,
    sake_memory_bytes: most((result) => result.memoryBytes),
    process_rss_bytes: memory.rss,
    v8_heap_bytes: memory.heap,
    load_ms: median(results.map((result) => ms(result.loadNanos))),
    run_ms: least(results.map((result) => ms(result.runNanos))),
    instantiate_ms: median(results.map((result) => ms(result.instantiateNanos))),
    first_call_ms: median(results.map((result) => ms(result.firstCallNanos))),
  };
}

// 契約 (記憶の予算・速度の比・前後の比較)。基準を書き直す前にも確かめる。
const contracts = [];
for (const [name, values] of Object.entries(measured)) {
  // 記憶の予算: 内訳ごとの上限と、全体の上限。予算の内訳はどれも測った値を持つ。
  const used = {
    process: values.process_rss_bytes,
    v8_heap: values.v8_heap_bytes,
    runtime: values.sake_memory_bytes,
    engine: values.engine_bytes,
    guest: values.peak_guest_bytes,
    jit: values.wasm_bytes,
  };
  for (const [part, { max_bytes: limit, within }] of Object.entries(budget.parts)) {
    const bytes = used[part];
    if (bytes === undefined) {
      contracts.push(`docs/memory-budget.json の ${part} を性能のゲートが測っていない (測らない内訳を予算に書かない)`);
      continue;
    }
    if (bytes > limit) contracts.push(`${name}: 記憶の ${part} が ${bytes} バイトで上限 ${limit} を超えた`);
    if (within !== undefined && bytes > used[within]) contracts.push(`${name}: 記憶の ${part} (${bytes}) が含まれるはずの ${within} (${used[within]}) より大きい`);
  }
  for (const part of Object.keys(used)) {
    if (budget.parts[part] === undefined) contracts.push(`docs/memory-budget.json に ${part} の上限が無い`);
  }
  if (values.process_rss_bytes > budget.total_max_bytes) contracts.push(`${name}: プロセスの記憶 ${values.process_rss_bytes} バイトが全体の上限 ${budget.total_max_bytes} を超えた`);
}
for (const { fast, slow, min } of bench.speedups) {
  const ratio = measured[slow].run_ms / measured[fast].run_ms;
  if (!(ratio >= min)) contracts.push(`${slow}.run_ms / ${fast}.run_ms が ${ratio.toFixed(2)} で、下限 ${min} を下回った`);
  else process.stdout.write(`${slow} / ${fast} の実行時間の比: ${ratio.toFixed(2)} (下限 ${min})\n`);
}

// 前後の比較: 変更前のリポジトリの sake.mjs と sake_node.wasm を、変更後と交互に `--single-threaded` の子プロセスで
// 動かし、CPU 時間の比を取る (始めの説明)。
if (against !== undefined) {
  const pairs = (name) => async () =>
    JSON.parse(execFileSync(process.execPath, ["--single-threaded", new URL(import.meta.url).pathname, "--ab", wasm, dir, against, name, String(bench.ab.pairs)], { encoding: "utf8" }).trim().split("\n").pop());
  if (abOnly !== undefined && bench.scenarios[abOnly] === undefined) throw new Error(`--ab-only: 知らないシナリオ ${abOnly}`);
  for (const name of abOnly === undefined ? Object.keys(bench.scenarios) : [abOnly]) {
    const { medians, slower } = await verdict(await pairs(name)(), pairs(name), bench.ab.max_ratio);
    const shown = medians.map((value) => value.toFixed(3)).join(" → 測り直して ");
    process.stdout.write(`${name}.cpu: 変更後 / 変更前 の CPU 時間の比の中央値 ${shown} (上限 ${bench.ab.max_ratio})\n`);
    if (slower) contracts.push(`${name}.cpu: 同じ機械で交互に測った 変更後 / 変更前 の CPU 時間の比の中央値が二度とも上限 ${bench.ab.max_ratio} を超えた (${shown})`);
  }
}

if (measuredPath === undefined) {
  const out = path.join(repository, "target/bench");
  fs.mkdirSync(out, { recursive: true });
  fs.writeFileSync(path.join(out, "result.json"), `${JSON.stringify(measured, null, 2)}\n`);
}

if (update) {
  if (contracts.length > 0) {
    process.stderr.write(`契約が破れているので基準を書き直さない:\n${contracts.map((failure) => `  ${failure}`).join("\n")}\n`);
    process.exit(1);
  }
  for (const [name, values] of Object.entries(measured)) {
    bench.scenarios[name].baseline = Object.fromEntries(recorded(values).map((key) => [key, values[key]]));
  }
  fs.writeFileSync(benchPath, `${JSON.stringify(bench, null, 2)}\n`);
  process.stdout.write(`基準を書き直した: ${benchPath}\n`);
  process.exit(0);
}

const failures = [...contracts];
for (const [name, values] of Object.entries(measured)) {
  const baseline = bench.scenarios[name].baseline;
  for (const key of recorded(values)) {
    if (typeof baseline[key] !== "number") failures.push(`${name}.${key}: 基準が無い。node node/bench.mjs --update で書く`);
  }
  for (const key of COUNTS) {
    if (key === "peak_guest_bytes" && Math.abs(values[key] - baseline[key]) <= MEMORY_SLACK) continue;
    if (values[key] > baseline[key]) failures.push(`${name}.${key}: ${values[key]} (基準 ${baseline[key]}) に増えた`);
    if (values[key] < baseline[key]) failures.push(`${name}.${key}: ${values[key]} (基準 ${baseline[key]}) に減った。node node/bench.mjs --update で基準を書き直す`);
  }
  process.stdout.write(`${name}: ${JSON.stringify(values)}\n`);
}
if (failures.length > 0) {
  process.stderr.write(`性能のゲートに落ちた:\n${failures.map((failure) => `  ${failure}`).join("\n")}\n`);
  process.exitCode = 1;
} else {
  process.stdout.write("性能のゲートを通った\n");
}
