// Diagnostic only. Compare exactly the same guests in distinct fresh hosts.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { Sake } from "./sake.mjs";

const [stock, diagnostic, dir] = process.argv.slice(2);
assert.ok(stock && diagnostic && dir);
for (const name of ["compute", "headless", "crt"]) {
  const image = fs.readFileSync(path.join(dir, name + ".exe"));
  const golden = fs.readFileSync(new URL("../guest/" + name + ".golden", import.meta.url));
  const readout = [];
  for (const [side, wasm, translate] of [
    ["stock", stock, true], ["traced", diagnostic, true], ["reference", diagnostic, false],
  ]) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "sake-loop-attribution-"));
    try {
      if (name === "headless") fs.copyFileSync(path.join(dir, "data.txt"), path.join(root, "data.txt"));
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
      const host = new Observed(root, { quiet: true, freshBlocks: true });
      await host.load(wasm);
      const memory = new DataView(host.stateMemory.buffer);
      assert.equal(memory.getBigUint64(512, true), 0n);
      assert.equal(memory.getBigUint64(520, true), 0n);
      const result = host.run(image, { translate });
      assert.equal(result.code, 42, name + " " + side);
      assert.equal(result.report.end, "Exited { code: 42, exception: None }");
      assert.deepEqual(Buffer.concat(stdout), golden, name + " " + side + " Windows stdout");
      if (name === "headless") {
        assert.deepEqual(fs.readFileSync(path.join(root, "written.txt")), Buffer.from("sake-wrote-this-file"));
      }
      assert.equal(host.liveBlocks(), 0);
      const steps = BigInt(result.report.steps);
      const backedgeSteps = memory.getBigUint64(512, true);
      const takenBackedges = memory.getBigUint64(520, true);
      assert.ok(steps > 0n && takenBackedges <= backedgeSteps && backedgeSteps <= steps);
      if (side !== "traced") assert.deepEqual([backedgeSteps, takenBackedges], [0n, 0n]);
      readout.push({ side, steps: steps.toString(), backedgeSteps: backedgeSteps.toString(),
                     takenBackedges: takenBackedges.toString() });
    } finally {
      fs.rmSync(root, { recursive: true, force: true });
    }
  }
  assert.equal(readout[0].steps, readout[1].steps);
  assert.equal(readout[0].steps, readout[2].steps);
  console.log("sake_backedge_attribution " + JSON.stringify({ name, readout }));
}
