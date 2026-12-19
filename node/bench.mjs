// 性能のゲート: node node/bench.mjs <sake_node.wasm> <ゲストのディレクトリ> [--against <変更前のリポジトリ>] [--update]
//
// 試験のゲストを Node のホストで、翻訳したブロック (V8) と参照実行器で何度か動かし、
// 時間は中央値を、数 (命令・翻訳・呼び返し・記憶) はそのままを、docs/bench.json の基準と比べる。
// - 数は決まった入力から決まるので、基準と違えば落ちる (増えたら退行、減ったら基準を書き直す)。
// - 時間は記録した機械の時間と比べない: CI のランナーは CPU の種類も混み具合も毎回違い、記録した機械の時間との
//   比は 1.5 倍以上揺れる (同じコードで 436〜733 ms)。基準の時間は書き直すときの参考として残す。
// - 時間の退行は、同じ機械・同じプロセスで変更の前と後を交互に測って比べる (`--against`、レビュー 4db864a F02)。
//   変更前のリポジトリ (node/sake.mjs と、そこで作った sake_node.wasm) を一回ずつ交互に動かし、組ごとの
//   「後 / 前」の比の中央値が `ab.max_ratio` を超えたら落ちる。速度の比 (`speedups`) は翻訳したブロックが
//   参照実行器より何倍速いかで、前後の比較とは別に確かめる (両方が同じだけ遅くなると比は変わらない)。
// - 記憶は docs/memory-budget.json の内訳ごとの上限を超えたら落ちる。内訳はどれも測る (測らない内訳を予算に
//   書かない)。process はシナリオごとに別の Node のプロセスで一度動かしたときの最大の RSS (V8 が作った機械語、
//   Module・Instance、JavaScript のオブジェクト、GC 待ちを含む実際のプロセスの記憶)。記憶の値は繰り返した回の最大。
// `--update` なら、記憶の予算・速度の比・前後の比較 (`--against` があれば) を確かめてから、測った値で
// docs/bench.json の基準を書き直す (契約が破れていれば書き直さない。上限と比は変えない)。

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { pathToFileURL } from "node:url";

import { Sake } from "./sake.mjs";

// instantiateNanos は遅延コンパイルを起こす初回呼び出しも含む (sake.mjs)。
const abNanos = (result, metric) =>
  ({ run_ms: result.runNanos, load_ms: result.loadNanos, compile_ms: result.instantiateNanos })[metric];

if (process.argv[2] === "--test-ab-timers") {
  const observation = { runNanos: 80n, loadNanos: 50n, instantiateNanos: 20n, firstCallNanos: 7n };
  assert.equal(abNanos(observation, "run_ms"), 80n);
  assert.equal(abNanos(observation, "load_ms"), 50n);
  assert.equal(abNanos(observation, "compile_ms"), 20n);
  process.exit(0);
}

// `--probe <wasm> <dir> <exe> <translate>`: 一度だけ動かし、このプロセスの記憶を JSON で出す (記憶の予算の process)。
if (process.argv[2] === "--probe") {
  const [wasm, dir, exe, translate] = process.argv.slice(3);
  const sake = new Sake(dir, { quiet: true, freshBlocks: true });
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
const positional = args.filter((arg, at) => !arg.startsWith("--") && args[at - 1] !== "--against");
const [wasm, dir] = positional;
const against = option("--against");
if (wasm === undefined || dir === undefined || (args.includes("--against") && against === undefined)) {
  process.stderr.write("使い方: node node/bench.mjs <sake_node.wasm> <ゲストのディレクトリ> [--against <変更前のリポジトリ>] [--update]\n");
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

const COUNTS = ["steps", "translated", "invalidated", "blocks", "wasm_bytes", "engine_bytes", "peak_guest_bytes", "memory_calls", "helper_calls", "block_calls"];
const TIMES = ["load_ms", "run_ms", "instantiate_ms", "first_call_ms"];

const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
};
const ms = (nanos) => Number(nanos) / 1e6;
const busy = (millis) => {
  const until = process.hrtime.bigint() + BigInt(Math.round(millis * 1e6));
  while (process.hrtime.bigint() < until);
};

// 読み込みを含めて一度動かす。Sake は毎回作り直す。ブロックは毎回違うバイト列にして (freshBlocks)、V8 が前の回の
// 機械語を使い回さない、新しいゲームで初めて訳したときの条件で測る。
async function once(SakeClass, wasmPath, scenario, factor) {
  const sake = new SakeClass(dir, { quiet: true, freshBlocks: true });
  await sake.load(wasmPath);
  const result = sake.run(fs.readFileSync(path.join(dir, scenario.exe)), { translate: scenario.translate });
  if (factor > 1) {
    const started = process.hrtime.bigint();
    busy(ms(result.runNanos) * (factor - 1));
    result.runNanos += process.hrtime.bigint() - started;
  }
  return result;
}

// シナリオを別の Node のプロセスで一度動かしたときの最大の RSS と V8 のヒープ。
function probe(scenario) {
  const out = execFileSync(process.execPath, [new URL(import.meta.url).pathname, "--probe", wasm, dir, scenario.exe, scenario.translate ? "1" : "0"], { encoding: "utf8" });
  return JSON.parse(out.trim().split("\n").pop());
}

const measured = {};
for (const [name, scenario] of Object.entries(bench.scenarios)) {
  const results = [];
  for (let at = 0; at < bench.repeat; at++) results.push(await once(Sake, wasm, scenario, slowdown));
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
    sake_memory_bytes: most((result) => result.memoryBytes),
    process_rss_bytes: memory.rss,
    v8_heap_bytes: memory.heap,
    load_ms: median(results.map((result) => ms(result.loadNanos))),
    run_ms: median(results.map((result) => ms(result.runNanos))),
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

// 前後の比較: 変更前のリポジトリの sake.mjs と sake_node.wasm を、変更後と一回ずつ交互に動かす (順は組ごとに入れ替える)。
if (against !== undefined) {
  const { Sake: Before } = await import(pathToFileURL(path.join(against, "node/sake.mjs")).href);
  const beforeWasm = path.join(against, "target/wasm32-unknown-unknown/release/sake_node.wasm");
  for (const [name, scenario] of Object.entries(bench.scenarios)) {
    const ratios = Object.fromEntries(bench.ab.metrics.map((metric) => [metric, []]));
    for (let pair = 0; pair < bench.ab.pairs; pair++) {
      const order = pair % 2 === 0 ? ["after", "before"] : ["before", "after"];
      const got = {};
      for (const side of order) {
        got[side] = side === "after" ? await once(Sake, wasm, scenario, slowdown) : await once(Before, beforeWasm, scenario, 1);
      }
      const total = (result, metric) => ms(abNanos(result, metric));
      for (const metric of bench.ab.metrics) {
        const before = total(got.before, metric);
        // どちらも 0 (参照実行器は翻訳しない) なら比は 1。
        ratios[metric].push(before === 0 ? (total(got.after, metric) === 0 ? 1 : Infinity) : total(got.after, metric) / before);
      }
    }
    for (const metric of bench.ab.metrics) {
      const ratio = median(ratios[metric]);
      process.stdout.write(`${name}.${metric}: 変更後 / 変更前 の中央値 ${ratio.toFixed(3)} (上限 ${bench.ab.max_ratio})\n`);
      if (!(ratio <= bench.ab.max_ratio)) contracts.push(`${name}.${metric}: 同じ機械で交互に測った 変更後 / 変更前 の中央値が ${ratio.toFixed(3)} で、上限 ${bench.ab.max_ratio} を超えた`);
    }
  }
}

const out = path.join(repository, "target/bench");
fs.mkdirSync(out, { recursive: true });
fs.writeFileSync(path.join(out, "result.json"), `${JSON.stringify(measured, null, 2)}\n`);

if (update) {
  if (contracts.length > 0) {
    process.stderr.write(`契約が破れているので基準を書き直さない:\n${contracts.map((failure) => `  ${failure}`).join("\n")}\n`);
    process.exit(1);
  }
  for (const [name, values] of Object.entries(measured)) {
    bench.scenarios[name].baseline = Object.fromEntries([...COUNTS, ...TIMES].map((key) => [key, values[key]]));
  }
  fs.writeFileSync(benchPath, `${JSON.stringify(bench, null, 2)}\n`);
  process.stdout.write(`基準を書き直した: ${benchPath}\n`);
  process.exit(0);
}

const failures = [...contracts];
for (const [name, values] of Object.entries(measured)) {
  const baseline = bench.scenarios[name].baseline;
  for (const key of [...COUNTS, ...TIMES]) {
    if (typeof baseline[key] !== "number") failures.push(`${name}.${key}: 基準が無い。node node/bench.mjs --update で書く`);
  }
  for (const key of COUNTS) {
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
