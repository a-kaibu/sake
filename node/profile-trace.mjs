// 初回呼び出しまで遅らされた V8 のコンパイルを測る。
// node node/profile-trace.mjs <sake_node.wasm> <guest-dir> [--host node/sake.mjs]
//   [--scenario compute] [--runs 3] [--out target/profile/v8-trace.json]
//
// Module/Instance のタイマだけでは CompileLazy が実行時間へ紛れ込む。この記録は新しい
// Node の初回から同じ Sake の再実行までを追い、sake_run の窓の中のイベントを数える。
// 背景の TopTierCompilation は並列に動くので、主スレッドの停止時間へ足さない。
// CompileLazy は module ID を出さないため、sake 自身・受け口・翻訳したブロックを区別しない。

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const here = path.dirname(fileURLToPath(import.meta.url));
const { values, positionals } = parseArgs({ allowPositionals: true, options: {
  host: { type: "string", default: path.join(here, "sake.mjs") },
  scenario: { type: "string", default: "compute" }, runs: { type: "string", default: "3" },
  out: { type: "string", default: path.join(here, "../target/profile/v8-trace.json") },
  worker: { type: "string" },
} });
const micros = () => Number(process.hrtime.bigint() / 1000n);

async function worker(config) {
  const { Sake } = await import(pathToFileURL(config.host));
  let output = [];
  class CheckedSake extends Sake {
    imports() {
      return { ...super.imports(), host_console: (_stream, ptr, len) => {
        output.push(Buffer.from(this.bytes(ptr, len)));
        return 0;
      } };
    }
  }
  const sake = new CheckedSake(config.dir, { quiet: true });
  const loadStart = micros();
  await sake.load(config.wasm);
  const loadEnd = micros();
  const windows = [];
  const original = sake.exports;
  // Wasm の中へ入る直前から、戻った直後まで。hrtime と V8 trace の ts は同じ単調時計。
  sake.exports = { ...original, sake_run: (...args) => {
    const start = micros();
    const code = original.sake_run(...args);
    windows.push({ start, end: micros() });
    return code;
  } };
  const image = fs.readFileSync(path.join(config.dir, `${config.scenario}.exe`));
  const golden = fs.readFileSync(path.join(path.dirname(config.host), "../guest", `${config.scenario}.golden`));
  const measurements = [];
  for (let run = 0; run < config.runs; run++) {
    output = [];
    const result = sake.run(image);
    assert.equal(result.code, 42);
    assert.deepEqual(Buffer.concat(output), golden);
    assert.equal(sake.liveBlocks(), 0);
    measurements.push({ run, ...windows[run], host_run_ms: Number(result.runNanos) / 1e6, steps: Number(result.report.steps) });
  }
  process.stdout.write(JSON.stringify({ load: { start: loadStart, end: loadEnd }, runs: measurements }));
}

// 入れ子と異なるスレッドの重なりを二重に数えない、時間区間の和集合。
function unionMicros(intervals) {
  const ordered = [...intervals].sort(([a], [b]) => a - b);
  let result = 0;
  let end = -Infinity;
  for (const [from, to] of ordered) {
    if (to > end) result += to - Math.max(from, end);
    end = Math.max(end, to);
  }
  return result;
}

if (values.worker !== undefined) {
  await worker(JSON.parse(values.worker));
} else {
  assert.equal(positionals.length, 2, "<sake_node.wasm> <guest-dir> を指定する");
  assert.ok(["compute", "headless"].includes(values.scenario), "--scenario は compute または headless");
  const runs = Number(values.runs);
  assert.ok(Number.isSafeInteger(runs) && runs >= 2, "--runs は 2 以上の整数");
  const out = path.resolve(values.out);
  fs.mkdirSync(path.dirname(out), { recursive: true });
  const tracePath = `${out}.trace.json`;
  const config = { wasm: path.resolve(positionals[0]), dir: path.resolve(positionals[1]), host: path.resolve(values.host), scenario: values.scenario, runs };
  const child = spawnSync(process.execPath, [
    "--trace-event-categories=v8.wasm,v8.wasm.detailed", `--trace-event-file-pattern=${tracePath}`,
    fileURLToPath(import.meta.url), "--worker", JSON.stringify(config),
  ], { encoding: "utf8" });
  if (child.error) throw child.error;
  assert.equal(child.status, 0, child.stderr);
  const measured = JSON.parse(child.stdout);
  const events = JSON.parse(fs.readFileSync(tracePath, "utf8")).traceEvents;
  const mainThread = events.find((event) => event.name === "thread_name" && event.args?.name === "JavaScriptMainThread")?.tid;
  assert.notEqual(mainThread, undefined, "JavaScriptMainThread の trace が無い");
  assert.ok(events.some((event) => event.name === "wasm.CompileLazy"), "V8 CompileLazy の trace が無い");
  const total = (window, names, main = true) => {
    const selected = events.filter((event) => event.ph === "X" && names.includes(event.name) && (event.tid === mainThread) === main
      && event.ts < window.end && event.ts + event.dur > window.start);
    const intervals = selected.map((event) => [Math.max(window.start, event.ts), Math.min(window.end, event.ts + event.dur)]);
    return { count: selected.length, wall_ms: unionMicros(intervals) / 1000 };
  };
  const summarize = (window) => {
    const compile = total(window, ["wasm.SyncCompile", "wasm.AsyncCompile"]);
    const instantiate = total(window, ["wasm.SyncInstantiate", "wasm.AsyncInstantiate"]);
    const lazy = total(window, ["wasm.CompileLazy"]);
    const blocking = total(window, ["wasm.SyncCompile", "wasm.AsyncCompile", "wasm.SyncInstantiate", "wasm.AsyncInstantiate", "wasm.CompileLazy"]);
    const background = total(window, ["wasm.TopTierCompilation"], false);
    return {
      ...window, elapsed_ms: (window.end - window.start) / 1000,
      sync_compile_ms: compile.wall_ms, sync_instantiate_ms: instantiate.wall_ms,
      lazy_compile_ms: lazy.wall_ms, lazy_functions: lazy.count,
      blocking_compile_instantiate_ms: blocking.wall_ms,
      blocking_compile_instantiate_share: blocking.wall_ms / ((window.end - window.start) / 1000),
      background_top_tier_wall_union_ms: background.wall_ms,
    };
  };
  const report = {
    environment: { node: process.version, v8: process.versions.v8, platform: process.platform, arch: process.arch },
    method: {
      fresh_process: true, golden_verified: true,
      lazy_scope: "all Wasm modules: runtime, adapters and generated JIT blocks; CompileLazy events have no module ID",
      blocking_scope: "union of main-thread CompileLazy and Compile/Instantiate API events; excludes Table.set and JS bookkeeping",
      background_scope: "wall-time union across worker threads, reported separately; do not add to main-thread time",
      instrumentation: "V8 tracing adds overhead; use profile-load.mjs for normal wall-clock comparisons",
    },
    config, trace_file: tracePath, load: summarize(measured.load), runs: measured.runs.map(summarize),
  };
  fs.writeFileSync(out, `${JSON.stringify(report, null, 2)}\n`);
  process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
}
