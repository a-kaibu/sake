// Windows の同じ実行ファイルを前後の V8 のホストで交互に動かす。手順は docs/measurements.md。
// 速さに加えて、翻訳した量と実行器を呼んだ回数をゲストごとに比べる。CI の判定は node/bench.mjs。
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { setImmediate } from "node:timers/promises";
import { fileURLToPath, pathToFileURL } from "node:url";

const [guests, before, repeat = "7", ...extra] = process.argv.slice(2);
const samples = Number(repeat);
if (!guests || !before || extra.length || !Number.isSafeInteger(samples) || samples < 1 || samples % 2 !== 1 ||
    !process.execArgv.includes("--single-threaded") || !globalThis.gc) {
  console.error("使い方: node --single-threaded --expose-gc node/compare.mjs <sake-guest の出力先> <変更前の木> [回数（正の奇数）]");
  process.exit(2);
}

// 標準入力を使わず、コードページ 1252、終了コード 42、標準エラーなしの実機記録を持つゲスト。
const programs = [
  "headless", "window", "gdi", "audio", "input", "gui", "ddraw", "compute", "tls", "critsec",
  "x87", "crt", "clock", "heap", "folders", "sse", "findfile", "setend", "movecopy", "hardlink",
];

async function open(tree, root) {
  // 前後それぞれの本体に、その版の受け口とホストを組み合わせる。実行のたびに本体を読み直すと、
  // V8 が機械語を作り直す時間が片方にだけ入ることがある。
  const { Sake } = await import(pathToFileURL(path.resolve(tree, "node/sake.mjs")));
  class Host extends Sake {
    imports() {
      const imports = super.imports();
      imports.host_console = (stream, ptr, len) => {
        this.streams[stream].push(Buffer.from(this.bytes(ptr, len)));
        return 0;
      };
      return imports;
    }
  }
  const host = new Host(root, { quiet: true });
  await host.load(path.resolve(tree, "target/wasm32-unknown-unknown/release/sake_node.wasm"));
  return host;
}

async function measure(host, root, app) {
  // 同じゲストの次の回にも、前の回が作ったファイルを渡さない。
  fs.mkdirSync(root);
  fs.copyFileSync(path.join(guests, "data.txt"), path.join(root, "data.txt"));
  host.streams = [[], []];
  await setImmediate();
  globalThis.gc();
  const start = process.cpuUsage();
  const result = host.run(app.image, { codepage: 1252 });
  const { user, system } = process.cpuUsage(start);
  const { report } = result;
  assert.equal(result.code, 42, app.name + " の終了 " + report.end);
  assert.ok(Buffer.concat(host.streams[0]).equals(app.golden), app.name + " の標準出力が記録と違う");
  assert.equal(Buffer.concat(host.streams[1]).length, 0, app.name + " の標準エラー");
  assert.equal(host.liveBlocks(), 0, app.name + " のブロックが残った");
  assert.equal(host.linkedSlots(), 0, app.name + " のつなぎが残った");
  // 音と入力の二つは、待機時間で命令数が変わる。
  if (app.name !== "audio" && app.name !== "input") {
    app.steps ??= report.steps;
    assert.equal(report.steps, app.steps, app.name + " の命令数が違う");
  }
  fs.rmSync(root, { recursive: true });
  const stats = [
    user + system, Number(result.runNanos) / 1000, Number(result.instantiateNanos) / 1000,
    Number(report.translated), Number(report.wasm_bytes), Number(report.block_calls),
  ];
  assert.ok(stats.every(Number.isFinite), app.name + " の計測値が無い");
  return stats;
}

// 一組ごとに先に動かす側を入れ替える。初めの一巡は測定から外す。
async function compare(temp) {
  const after = fileURLToPath(new URL("../", import.meta.url));
  const roots = ["before", "after"].map((name) => path.join(temp, name));
  const hosts = [await open(before, roots[0]), await open(after, roots[1])];
  const apps = programs.map((name) => ({
    name, runs: [[], []],
    image: fs.readFileSync(path.join(guests, name + ".exe")),
    golden: fs.readFileSync(path.join(after, "guest", name + ".golden")),
  }));
  for (let round = -1; round < samples; round++) {
    for (const [index, app] of apps.entries()) {
      const first = (index + round) & 1;
      for (const side of [first, 1 - first]) {
        const values = await measure(hosts[side], roots[side], app);
        if (round >= 0) app.runs[side].push(values);
      }
    }
  }
  return apps;
}

function table(apps) {
  const columns = ["CPU (ms)", "経過 (ms)", "翻訳後の読込 (ms)", "翻訳数", "生成 (B)", "呼出し数"];
  const totals = columns.map(() => [0, 0]);
  function row(name, pairs) {
    const cells = pairs.map(([a, b], i) => {
      const show = (x) => i < 3 ? (x / 1000).toFixed(2) : String(x);
      const ratio = i === 0 && a ? " (" + ((b / a - 1) * 100).toFixed(1) + "%)" : "";
      return show(a) + " → " + show(b) + ratio;
    });
    console.log("| " + [name, ...cells].join(" | ") + " |");
  }
  console.log("Node " + process.version + " / V8 " + process.versions.v8 + " / " + process.platform + " " + process.arch);
  console.log("\n各 " + samples + " 回の中央値（変更前 → 変更後）\n");
  console.log("| Windows | " + columns.join(" | ") + " |");
  console.log("|---|" + "---:|".repeat(columns.length));
  for (const { name, runs } of apps) {
    const pairs = columns.map((_, i) => runs.map((side, j) => {
      const median = side.map((r) => r[i]).sort((a, b) => a - b)[Math.floor(samples / 2)];
      totals[i][j] += median;
      return median;
    }));
    row(name, pairs);
  }
  row("各中央値の合計", totals);
}

const temp = fs.mkdtempSync(path.join(os.tmpdir(), "sake-compare-"));
try {
  table(await compare(temp));
} finally {
  fs.rmSync(temp, { recursive: true, force: true });
}
