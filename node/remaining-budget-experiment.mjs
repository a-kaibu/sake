// Benchmark-only candidate. No changes to the normal statistics or policy.
import assert from "node:assert/strict";
import fs from "node:fs";
import { execFileSync } from "node:child_process";
import os from "node:os";
import path from "node:path";
import { Sake } from "./sake.mjs";
const [stock, candidate, dir, guestList] = process.argv.slice(2);
assert.ok(stock && candidate && dir && guestList);
const guests = new Map(execFileSync(guestList, ["--list"], { encoding: "utf8" }).trim().split("\n")
  .map(line => line.split("\t")).map(([id, executable, exit]) => [id, { executable, exit: Number(exit) }]));

async function run(name, wasm, image, golden, exit) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "sake-loop-budget-ab-"));
  const stdout = [];
  class Observed extends Sake {
    imports() {
      const imports = super.imports();
      imports.host_console = (_stream, ptr, len) => {
        stdout.push(Buffer.from(this.bytes(ptr, len)));
        return 0;
      };
      return imports;
    }
  }
  try {
    if (name === "headless") fs.copyFileSync(path.join(dir, "data.txt"), path.join(root, "data.txt"));
    const host = new Observed(root, { quiet: true, freshBlocks: true });
    await host.load(wasm);
    const started = process.cpuUsage();
    const result = host.run(image);
    const used = process.cpuUsage(started);
    assert.equal(result.code, exit);
    assert.equal(result.report.end, "Exited { code: 42, exception: None }");
    assert.deepEqual(Buffer.concat(stdout), golden);
    if (name === "headless") {
      assert.deepEqual(fs.readFileSync(path.join(root, "written.txt")), Buffer.from("sake-wrote-this-file"));
    }
    assert.equal(host.liveBlocks(), 0);
    return {
      cpu_us: used.user + used.system, wall_us: Math.round(Number(result.runNanos) / 1000),
      block_load_us: Math.round(Number(result.instantiateNanos) / 1000),
      outer_load_us: Math.round(Number(result.loadNanos) / 1000),
      peak_engine_bytes: result.engineBytes, wasm_memory_bytes: result.memoryBytes,
      modules: result.moduleCount, steps: result.report.steps, calls: result.counts,
    };
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

for (const name of ["compute", "headless", "crt"]) {
  const fixture = guests.get(name);
  assert.ok(fixture?.executable && fixture.exit === 42);
  const image = fs.readFileSync(path.join(dir, fixture.executable));
  const golden = fs.readFileSync(new URL("../guest/" + name + ".golden", import.meta.url));
  for (const [test, b, pairs] of [["aa", stock, 6], ["ab", candidate, 9]]) {
    for (let i = 0; i < pairs; i++) {
      let a, other;
      if (i % 2 === 0) {
        a = await run(name, stock, image, golden, fixture.exit);
        other = await run(name, b, image, golden, fixture.exit);
      } else {
        other = await run(name, b, image, golden, fixture.exit);
        a = await run(name, stock, image, golden, fixture.exit);
      }
      assert.equal(a.steps, other.steps);
      assert.deepEqual(a.calls, other.calls);
      assert.equal(a.modules, other.modules);
      console.log("sake_remaining_budget_pair " + JSON.stringify({ name, test, i, a, b: other }));
    }
  }
}
