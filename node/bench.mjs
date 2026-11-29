// 性能のゲート: node node/bench.mjs <sake_node.wasm> <ゲストのディレクトリ> [--update]
//
// 試験のゲストを Node のホストで、翻訳したブロック (V8) と参照実行器で何度か動かし、
// 時間は中央値を、数 (命令・翻訳・呼び返し・記憶) はそのままを、docs/bench.json の基準と比べる。
// - 数は決まった入力から決まるので、基準と違えば落ちる (増えたら退行、減ったら基準を書き直す)。
// - 時間は機械で揺れるので、基準の `time_ratio` 倍と基準 + `time_slack_ms` の大きい方を超えたら落ちる。
// - 機械に依らない比べ方として、同じ機械で測った二つのシナリオの実行時間の比 (`speedups` の
//   slow / fast) が `min` を下回ったら落ちる (翻訳したブロックが参照実行器より何倍速いか)。
// - 記憶は docs/memory-budget.json の内訳ごとの上限を超えたら落ちる。合計は他の内訳に含まれない
//   内訳 (within の無いもの) だけを足す (ゲストのメモリとコードキャッシュは sake の線形メモリの中)。
// `--update` なら、測った値で docs/bench.json の基準を書き直す (上限と比は変えない)。

import fs from "node:fs";
import path from "node:path";

import { Sake } from "./sake.mjs";

const [wasm, dir, ...rest] = process.argv.slice(2);
if (wasm === undefined || dir === undefined) {
  process.stderr.write("使い方: node node/bench.mjs <sake_node.wasm> <ゲストのディレクトリ> [--update]\n");
  process.exit(2);
}
const repository = path.join(path.dirname(new URL(import.meta.url).pathname), "..");
// SAKE_BENCH で基準のファイルを差し替えられる (scripts/ci/bench.sh がゲートの効き目を確かめるのに使う)。
const benchPath = process.env.SAKE_BENCH ?? path.join(repository, "docs/bench.json");
// SAKE_BUDGET で記憶の予算のファイルを差し替えられる (同じく予算の効き目を確かめる)。
const budgetPath = process.env.SAKE_BUDGET ?? path.join(repository, "docs/memory-budget.json");
const bench = JSON.parse(fs.readFileSync(benchPath, "utf8"));
const budget = JSON.parse(fs.readFileSync(budgetPath, "utf8"));

const COUNTS = ["steps", "translated", "invalidated", "blocks", "wasm_bytes", "engine_bytes", "peak_guest_bytes", "memory_calls", "helper_calls", "block_calls"];
const TIMES = ["load_ms", "run_ms", "instantiate_ms", "first_call_ms"];

const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
};

// 読み込みを含めて測るので、Sake は毎回作り直す。順に一つずつ動かす。ブロックは毎回違うバイト列にして
// (freshBlocks)、V8 が前の回の機械語を使い回さない、新しいゲームで初めて訳したときの条件で測る。
async function measure(exe, translate) {
  const results = [];
  for (let at = 0; at < bench.repeat; at++) {
    const sake = new Sake(dir, { quiet: true, freshBlocks: true });
    await sake.load(wasm);
    results.push(sake.run(fs.readFileSync(path.join(dir, exe)), { translate }));
  }
  return results;
}

const measured = {};
for (const [name, scenario] of Object.entries(bench.scenarios)) {
  const results = await measure(scenario.exe, scenario.translate);
  for (const result of results) {
    if (!result.report.end.startsWith("Exited")) throw new Error(`${name}: ${result.report.end}`);
  }
  const last = results[results.length - 1];
  const ms = (nanos) => Number(nanos) / 1e6;
  measured[name] = {
    steps: Number(last.report.steps),
    translated: Number(last.report.translated ?? 0),
    invalidated: Number(last.report.invalidated ?? 0),
    blocks: Number(last.report.blocks ?? 0),
    wasm_bytes: Number(last.report.wasm_bytes ?? 0),
    engine_bytes: last.engineBytes,
    peak_guest_bytes: Number(last.report.peak_guest_bytes),
    memory_calls: last.counts.memory,
    helper_calls: last.counts.helper,
    block_calls: last.counts.call,
    sake_memory_bytes: last.memoryBytes,
    load_ms: median(results.map((result) => ms(result.loadNanos))),
    run_ms: median(results.map((result) => ms(result.runNanos))),
    instantiate_ms: median(results.map((result) => ms(result.instantiateNanos))),
    first_call_ms: median(results.map((result) => ms(result.firstCallNanos))),
  };
}

const out = path.join(repository, "target/bench");
fs.mkdirSync(out, { recursive: true });
fs.writeFileSync(path.join(out, "result.json"), `${JSON.stringify(measured, null, 2)}\n`);

if (rest.includes("--update")) {
  for (const [name, values] of Object.entries(measured)) {
    bench.scenarios[name].baseline = Object.fromEntries([...COUNTS, ...TIMES].map((key) => [key, values[key]]));
  }
  fs.writeFileSync(benchPath, `${JSON.stringify(bench, null, 2)}\n`);
  process.stdout.write(`基準を書き直した: ${benchPath}\n`);
  process.exit(0);
}

const failures = [];
for (const [name, values] of Object.entries(measured)) {
  const baseline = bench.scenarios[name].baseline;
  for (const key of [...COUNTS, ...TIMES]) {
    if (typeof baseline[key] !== "number") failures.push(`${name}.${key}: 基準が無い。node node/bench.mjs --update で書く`);
  }
  for (const key of COUNTS) {
    if (values[key] > baseline[key]) failures.push(`${name}.${key}: ${values[key]} (基準 ${baseline[key]}) に増えた`);
    if (values[key] < baseline[key]) failures.push(`${name}.${key}: ${values[key]} (基準 ${baseline[key]}) に減った。node node/bench.mjs --update で基準を書き直す`);
  }
  for (const key of TIMES) {
    const limit = Math.max(baseline[key] * bench.time_ratio, baseline[key] + bench.time_slack_ms);
    if (values[key] > limit) failures.push(`${name}.${key}: ${values[key].toFixed(1)} ms > 上限 ${limit.toFixed(1)} ms (基準 ${baseline[key].toFixed(1)} ms)`);
  }
  // 記憶の予算: 内訳ごとの上限と、全体の上限。測らない内訳 (image・audio・trace) は上限だけ。
  const used = { runtime: values.sake_memory_bytes, engine: values.engine_bytes, guest: values.peak_guest_bytes, jit: values.wasm_bytes };
  let total = 0;
  for (const [part, { max_bytes: limit, within }] of Object.entries(budget.parts)) {
    const bytes = used[part];
    if (bytes === undefined) continue;
    if (bytes > limit) failures.push(`${name}: 記憶の ${part} が ${bytes} バイトで上限 ${limit} を超えた`);
    if (within === undefined) total += bytes;
    else if (bytes > used[within]) failures.push(`${name}: 記憶の ${part} (${bytes}) が含まれるはずの ${within} (${used[within]}) より大きい`);
  }
  for (const part of Object.keys(used)) {
    if (budget.parts[part] === undefined) failures.push(`docs/memory-budget.json に ${part} の上限が無い`);
  }
  if (total > budget.total_max_bytes) failures.push(`${name}: 記憶の合計 ${total} バイトが上限 ${budget.total_max_bytes} を超えた`);
  process.stdout.write(`${name}: ${JSON.stringify(values)}\n`);
}
for (const { fast, slow, min } of bench.speedups) {
  const ratio = measured[slow].run_ms / measured[fast].run_ms;
  if (!(ratio >= min)) failures.push(`${slow}.run_ms / ${fast}.run_ms が ${ratio.toFixed(2)} で、下限 ${min} を下回った`);
  else process.stdout.write(`${slow} / ${fast} の実行時間の比: ${ratio.toFixed(2)} (下限 ${min})\n`);
}
if (failures.length > 0) {
  process.stderr.write(`性能のゲートに落ちた:\n${failures.map((failure) => `  ${failure}`).join("\n")}\n`);
  process.exitCode = 1;
} else {
  process.stdout.write("性能のゲートを通った\n");
}
