// V8 の読み込みを初回と同じプロセスの再実行に分けて測る。
// node node/profile-load.mjs <sake_node.wasm> <guest-dir> [--samples 7] [--runs 3]
//   [--host node/sake.mjs] [--compare <other.wasm>] [--compare-host <other.mjs>] [--out <json>]
//
// sample ごとに新しい Node を起動する。同じプロセスでは V8 が同じ Wasm のコンパイル結果を
// 使い直せるため、二回目以降を初回の短縮として扱わない。比較は sample ごとに順を入れ替える。
// constructor の外側から同じ計器を付けるので、計器の無い以前のホストとも比べられる。
// ここで測るのは同期の API の壁時計時間。遅延コンパイル・背景の tier-up は profile-trace.mjs で区別する。

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const here = path.dirname(fileURLToPath(import.meta.url));
const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    samples: { type: "string", default: "7" }, runs: { type: "string", default: "3" },
    "outer-load": { type: "boolean", default: false },
    host: { type: "string", default: path.join(here, "sake.mjs") },
    compare: { type: "string" }, "compare-host": { type: "string" },
    scenario: { type: "string" }, out: { type: "string" }, worker: { type: "string" },
  },
});
const ms = (nanos) => Number(nanos) / 1e6;
const median = (numbers) => {
  const ordered = [...numbers].sort((a, b) => a - b);
  const mid = Math.floor(ordered.length / 2);
  return ordered.length % 2 ? ordered[mid] : (ordered[mid - 1] + ordered[mid]) / 2;
};

async function worker(config) {
  const { Sake } = await import(pathToFileURL(config.host));
  let active = null;
  // この二つの同期 API の中だけを測る。入力バイトの複製や import callback の後処理は
  // block_load_ms に含み、block_compile_ms / block_instance_ms には含めない。
  for (const [name, key] of [["Module", "compile"], ["Instance", "instance"]]) {
    WebAssembly[name] = new Proxy(WebAssembly[name], {
      construct(target, args) {
        const started = process.hrtime.bigint();
        try {
          return Reflect.construct(target, args);
        } finally {
          if (active !== null) {
            active[key] += process.hrtime.bigint() - started;
            if (name === "Module") {
              active.modules++;
              active.wasmBytes += args[0].byteLength;
            }
          }
        }
      },
    });
  }
  let output = [];
  class MeasuredSake extends Sake {
    imports() {
      const imports = super.imports();
      imports.host_console = (_stream, ptr, len) => {
        output.push(Buffer.from(this.bytes(ptr, len)));
        return 0;
      };
      for (const [name, key] of [["jit_instantiate", "load"], ["jit_link", "link"], ["jit_unlink", "link"]]) {
        const original = imports[name];
        imports[name] = (...args) => {
          const started = process.hrtime.bigint();
          try { return original(...args); }
          finally { if (active !== null) active[key] += process.hrtime.bigint() - started; }
        };
      }
      const call = imports.jit_call;
      imports.jit_call = (...args) => {
        if (active !== null) active.calls++;
        return call(...args);
      };
      return imports;
    }
  }
  const root = config.outerLoad ? fs.mkdtempSync(path.join(os.tmpdir(), "sake-outer-load-")) : config.dir;
  if (config.outerLoad) {
    process.once("exit", () => fs.rmSync(root, { recursive: true, force: true }));
    if (config.scenario === "headless") {
      fs.copyFileSync(path.join(config.dir, "data.txt"), path.join(root, "data.txt"));
    }
  }
  const sake = new MeasuredSake(root, { quiet: true });
  const image = fs.readFileSync(path.join(config.dir, `${config.scenario}.exe`));
  const golden = fs.readFileSync(path.join(path.dirname(config.host), "../guest", `${config.scenario}.golden`));
  await sake.load(config.wasm);
  const runs = [];
  for (let run = 0; run < config.runs; run++) {
    output = [];
    active = { compile: 0n, instance: 0n, load: 0n, link: 0n, modules: 0, wasmBytes: 0, calls: 0 };
    const result = sake.run(image);
    const timings = active;
    active = null;
    assert.equal(result.code, 42, `${config.scenario}: exit`);
    assert.match(result.report.end, /^Exited/, `${config.scenario}: end`);
    assert.deepEqual(Buffer.concat(output), golden, `${config.scenario}: Windows golden`);
    assert.equal(sake.liveBlocks(), 0, `${config.scenario}: released modules`);
    assert.ok(timings.modules > 0, `${config.scenario}: translated modules`);
    let outer = {};
    if (config.outerLoad) {
      assert.equal(result.report.end, "Exited { code: 42, exception: None }");
      if (config.scenario === "headless") {
        assert.deepEqual(fs.readFileSync(path.join(root, "written.txt")), Buffer.from("sake-wrote-this-file"));
      }
      const phases = {
        runtime_load_read_ms: result.loadReadNanos,
        runtime_load_compile_ms: result.loadCompileNanos,
        runtime_load_instance_ms: result.loadInstanceNanos,
        runtime_load_adapters_ms: result.loadAdaptersNanos,
      };
      const nanos = Object.values(phases);
      assert.ok(nanos.every((value) => typeof value === "bigint" && value >= 0n), "outer load phases");
      assert.equal(nanos.reduce((sum, value) => sum + value, 0n), result.loadNanos, "outer load partition");
      outer = { ...Object.fromEntries(Object.entries(phases).map(([key, value]) => [key, ms(value)])),
        runtime_load_plus_run_ms: ms(result.loadNanos + result.runNanos) };
    }
    const core = timings.compile + timings.instance + timings.link;
    runs.push({
      run, phase: run === 0 ? "cold" : "warm",
      run_ms: ms(result.runNanos), runtime_load_ms: ms(result.loadNanos), ...outer,
      block_load_ms: ms(timings.load), block_compile_ms: ms(timings.compile),
      block_instance_ms: ms(timings.instance), link_ms: ms(timings.link),
      v8_sync_ms: ms(core), v8_sync_share: Number(core) / Number(result.runNanos),
      loader_share: Number(timings.load + timings.link) / Number(result.runNanos),
      modules: timings.modules, generated_wasm_bytes: timings.wasmBytes,
      block_calls: timings.calls,
      steps: Number(result.report.steps), translated: Number(result.report.translated),
      peak_engine_wasm_bytes: result.engineBytes, runtime_memory_bytes: result.memoryBytes,
    });
  }
  process.stdout.write(JSON.stringify(runs));
}

if (values.worker !== undefined) {
  await worker(JSON.parse(values.worker));
} else {
  if (positionals.length !== 2) {
    process.stderr.write("使い方: node node/profile-load.mjs <sake_node.wasm> <guest-dir> [--samples N] [--runs N] [--compare other.wasm] [--out result.json]\n");
    process.exit(2);
  }
  const samples = Number(values.samples);
  const runs = Number(values.runs);
  assert.ok(Number.isSafeInteger(samples) && samples > 0, "--samples は正の整数");
  const outerLoad = values["outer-load"];
  assert.ok(Number.isSafeInteger(runs) && (outerLoad ? runs === 1 : runs >= 2),
    "--outer-load requires --runs 1; ordinary profiling requires --runs >= 2");
  const dir = path.resolve(positionals[1]);
  const variants = [{ name: "baseline", wasm: path.resolve(positionals[0]), host: path.resolve(values.host) }];
  if (values.compare !== undefined) {
    variants.push({ name: "candidate", wasm: path.resolve(values.compare), host: path.resolve(values["compare-host"] ?? values.host) });
  }
  const scenarios = values.scenario === undefined ? ["headless", "compute"] : [values.scenario];
  for (const scenario of scenarios) assert.ok(["headless", "compute"].includes(scenario), "--scenario は headless または compute");
  const observations = [];
  for (let sample = 0; sample < samples; sample++) {
    const order = sample % 2 ? [...variants].reverse() : variants;
    for (const variant of order) {
      for (const scenario of scenarios) {
        const config = { ...variant, dir, scenario, runs, outerLoad };
        const child = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--worker", JSON.stringify(config)], { encoding: "utf8" });
        if (child.error) throw child.error;
        assert.equal(child.status, 0, `${variant.name} ${scenario}: ${child.stderr}`);
        observations.push(...JSON.parse(child.stdout).map((result) => ({ sample, variant: variant.name, scenario, ...result })));
      }
    }
  }
  const summaries = {};
  for (const { name } of variants) {
    summaries[name] = {};
    for (const scenario of scenarios) {
      summaries[name][scenario] = {};
      for (const phase of outerLoad ? ["cold"] : ["cold", "warm"]) {
        const group = observations.filter((entry) => entry.variant === name && entry.scenario === scenario && entry.phase === phase);
        const numeric = Object.keys(group[0]).filter((key) => typeof group[0][key] === "number" && !["run", "sample"].includes(key));
        summaries[name][scenario][phase] = Object.fromEntries(numeric.map((key) => [key, median(group.map((entry) => entry[key]))]));
        if (outerLoad) {
          const elapsed = group.map((entry) => entry.runtime_load_plus_run_ms);
          summaries[name][scenario][phase].runtime_load_plus_run_min_ms = Math.min(...elapsed);
          summaries[name][scenario][phase].runtime_load_plus_run_max_ms = Math.max(...elapsed);
        }
      }
    }
  }
  const report = {
    environment: { node: process.version, v8: process.versions.v8, platform: process.platform, arch: process.arch, cpu: os.cpus()[0]?.model },
    method: { samples, runs_per_process: runs, separate_process_per_sample: true, alternating_variant_order: true, constructor_timing: "instrumented wall time; excludes lazy/background compilation", golden_verified: true },
    variants, summaries, observations,
  };
  if (values.out !== undefined) fs.writeFileSync(values.out, `${JSON.stringify(report, null, 2)}\n`);
  process.stdout.write(`${JSON.stringify({ environment: report.environment, method: report.method, summaries }, null, 2)}\n`);
}
