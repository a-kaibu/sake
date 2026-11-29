// 翻訳・V8 の費用を、sake_run export の呼び出し区間だけの CPU サンプルで調べる。
// node node/profile-cpu.mjs <sake_node.wasm> <guest-dir> <guest> <output-dir>
//   [--runs N] [--host /path/to/node/sake.mjs] [--interval 100]
// 同一 process の繰り返しには V8 のコードキャッシュが効く。cold は --runs 1 で
// process を作り直す。時間の比較には profile-load.mjs の非プロファイル実行を使う。
import fs from "node:fs";
import path from "node:path";
import inspector from "node:inspector";
import assert from "node:assert/strict";
import { pathToFileURL } from "node:url";

const [wasm, dir, guest, out, ...rest] = process.argv.slice(2);
if ([wasm, dir, guest, out].some((value) => value === undefined)) {
  throw new Error("usage: profile-cpu.mjs <wasm> <guest-dir> <guest> <output-dir> [--runs N] [--host path] [--interval us]");
}
const option = (name, fallback) => rest.includes(name) ? rest[rest.indexOf(name) + 1] : fallback;
const runs = Number(option("--runs", "30"));
const interval = Number(option("--interval", "100"));
if (!Number.isInteger(runs) || runs < 1 || !Number.isInteger(interval) || interval < 50) {
  throw new Error("runs must be positive and interval must be at least 50 us");
}
const host = option("--host", new URL("./sake.mjs", import.meta.url).pathname);
const { Sake } = await import(pathToFileURL(path.resolve(host)).href);
fs.mkdirSync(out, { recursive: true });
const session = new inspector.Session();
session.connect();
const post = (method, params = {}) => new Promise((resolve, reject) => {
  session.post(method, params, (error, value) => error ? reject(error) : resolve(value));
});
const image = fs.readFileSync(path.join(dir, `${guest}.exe`));
const golden = fs.readFileSync(path.join(path.dirname(host), "../guest", `${guest}.golden`));
let output = [];
class CheckedSake extends Sake {
  imports() {
    return { ...super.imports(), host_console: (_stream, ptr, len) => {
      output.push(Buffer.from(this.bytes(ptr, len)));
      return 0;
    } };
  }
}
const sake = new CheckedSake(dir, { quiet: true });
await sake.load(wasm);
const runtimeExports = sake.exports;
sake.exports = { ...runtimeExports, sake_run: function profiledSakeRun(...args) {
  return runtimeExports.sake_run(...args);
} };
await post("Profiler.enable");
await post("Profiler.setSamplingInterval", { interval });
const totals = new Map();
const records = [];
let sampleCount = 0;
let measuredMicros = 0;
let translationMicros = 0;
let loaderMicros = 0;
for (let run = 0; run < runs; run++) {
  output = [];
  await post("Profiler.start");
  const result = sake.run(image);
  const { profile } = await post("Profiler.stop");
  if (!result.report.end.startsWith("Exited")) throw new Error(result.report.end);
  assert.equal(result.code, 42);
  assert.deepEqual(Buffer.concat(output), golden);
  assert.equal(sake.liveBlocks(), 0);
  fs.writeFileSync(path.join(out, `${run}.cpuprofile`), JSON.stringify(profile));
  const record = { run, phase: run === 0 ? "first" : "warm", report: result.report,
    run_ms: Number(result.runNanos) / 1e6, sampled_run_us: 0, samples: 0, translation_us: 0, loader_us: 0 };
  records.push(record);
  const nodes = new Map(profile.nodes.map((node) => [node.id, node]));
  const parents = new Map();
  for (const node of profile.nodes) for (const child of node.children ?? []) parents.set(child, node.id);
  const stack = (id) => {
    const frames = [];
    for (let at = id; at !== undefined; at = parents.get(at)) frames.push(nodes.get(at).callFrame);
    return frames;
  };
  for (let at = 0; at < (profile.samples ?? []).length; at++) {
    const frames = stack(profile.samples[at]);
    // export を呼んでいる区間だけ。Sake.run の入力コピー・結果の整形や inspector の時間は含めない。
    if (!frames.some((frame) => frame.functionName === "profiledSakeRun" && frame.url === import.meta.url)) continue;
    const micros = profile.timeDeltas[at];
    const name = frames[0].functionName || "(anonymous)";
    totals.set(name, (totals.get(name) ?? 0) + micros);
    measuredMicros += micros;
    sampleCount++;
    record.sampled_run_us += micros;
    record.samples++;
    // 子の allocation/encoding も含める。カテゴリは重複しない。
    const translation = frames.some((frame) => /sake_ssa|sake_wasm.*(?:tier|emit|body|head|translate|dispatch.*(?:lift|Heads.*new))/.test(frame.functionName));
    const loader = frames.some((frame) => /^(?:jit_instantiate|jit_link|jit_unlink)$/.test(frame.functionName));
    if (translation) { translationMicros += micros; record.translation_us += micros; }
    else if (loader) { loaderMicros += micros; record.loader_us += micros; }
  }
  assert.ok(record.samples > 0 && record.sampled_run_us > 0, "No samples in profiledSakeRun; check the profiler frame filter");
}
session.disconnect();
const phases = {};
for (const phase of ["first", "warm"]) {
  const selected = records.filter((record) => record.phase === phase);
  if (selected.length === 0) continue;
  const sum = (key) => selected.reduce((total, record) => total + record[key], 0);
  phases[phase] = { runs: selected.length, samples: sum("samples"), sampled_run_us: sum("sampled_run_us"),
    translation_us: sum("translation_us"), loader_us: sum("loader_us"),
    translation_percent: 100 * sum("translation_us") / sum("sampled_run_us"),
    loader_percent: 100 * sum("loader_us") / sum("sampled_run_us") };
}
const summary = {
  node: process.version, v8: process.versions.v8, guest, runs, interval_us: interval,
  mode: runs === 1 ? "first run in a fresh process" : "one process; first plus code-cache-warm runs",
  sampled_run_us: measuredMicros, samples: sampleCount,
  translation_us: translationMicros, translation_percent: 100 * translationMicros / measuredMicros,
  loader_us: loaderMicros, loader_percent: 100 * loaderMicros / measuredMicros,
  phases, golden_verified: true,
  notes: ["Sampling estimates inside the sake_run export call, not exact timers. Profiling can change compilation behavior.",
    "Loader includes module/instance/link callbacks. Call-time lazy compilation is not separately identified here; use profile-trace.mjs.",
    "Background compiler threads are not sampled by the JavaScript CPU profiler."],
  top_self_us: [...totals].sort((a, b) => b[1] - a[1]).slice(0, 60),
  records,
};
fs.writeFileSync(path.join(out, "summary.json"), `${JSON.stringify(summary, null, 2)}\n`);
process.stdout.write(`${JSON.stringify(summary, null, 2)}\n`);
