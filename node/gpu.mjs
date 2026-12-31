// 使い方: node node/gpu.mjs <命令の並びと CPU の答えの JSON>
//
// 一つずつ Chrome の WebGPU で実行して CPU の答えと比べる。違いがあれば 1 で終わる。
// 数でない値どうしと 0 の符号の違いは、WebGPU の仕様が許すので同じとする。
// ブラウザは SAKE_CHROME (既定は google-chrome)。
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

// CI は 5 分以内。作り直しを招く変更は、ここで時間切れになって気づく。
const LIMIT_MS = 240_000;

// ページの側。関数の中身をそのまま送る。
async function page() {
  const report = (body) => fetch("/done", { method: "POST", body: JSON.stringify(body) });
  try {
    const cases = await (await fetch("/cases")).json();
    const adapter = await navigator.gpu.requestAdapter();
    if (!adapter) throw new Error("WebGPU の装置が無い");
    const device = await adapter.requestDevice();
    const words = 16 * 18;
    const failures = [];
    const nan = (word) => (word & 0x7fffffff) >>> 0 > 0x7f800000;
    const zero = (word) => (word & 0x7fffffff) === 0;
    // 単精度の数の語は、数でない値どうしと 0 の符号の違いを同じとする。
    const differs = (want, got, floats) => want.findIndex((word, i) => word !== got[i] && !(floats && ((nan(word) && nan(got[i])) || (zero(word) && zero(got[i])))));
    const filled = (data, extra = 0) => {
      const made = device.createBuffer({ size: Math.max(data.length, 1) * 4, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST | extra });
      device.queue.writeBuffer(made, 0, new Uint32Array(data));
      return made;
    };
    const textures = (pipeline, pass, one) => {
      if (!one.texels) return;
      const entries = [{ binding: 0, resource: { buffer: filled(one.texels) } }, { binding: 1, resource: { buffer: filled(one.tables) } }];
      pass.setBindGroup(2, device.createBindGroup({ layout: pipeline.getBindGroupLayout(2), entries }));
    };
    // 描くモジュールは画素シェーダーの形ごとに同じなので、一度だけ組み立てる。
    const built = new Map();
    const compiled = (code) => {
      if (!built.has(code)) built.set(code, device.createComputePipeline({ layout: "auto", compute: { module: device.createShaderModule({ code }), entryPoint: "main" } }));
      return built.get(code);
    };
    // 描く命令の一つを実行して、色と深さの面を読み戻す。
    const draw = async (one) => {
      device.pushErrorScope("validation");
      const pipeline = compiled(one.code);
      const color = filled(one.color, GPUBufferUsage.COPY_SRC);
      const deep = filled(one.deep, GPUBufferUsage.COPY_SRC);
      const read = device.createBuffer({ size: Math.max(one.want.length, 1) * 4, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
      const encoder = device.createCommandEncoder();
      const pass = encoder.beginComputePass();
      pass.setPipeline(pipeline);
      // 使わないバッファは、自動の配置に現れない。
      const entry = one.code.split("fn main(")[1];
      const entries = [{ binding: 0, resource: { buffer: filled(one.frame) } }, { binding: 1, resource: { buffer: color } }];
      if (entry.includes("tried_lanes(")) entries.push({ binding: 2, resource: { buffer: deep } });
      pass.setBindGroup(3, device.createBindGroup({ layout: pipeline.getBindGroupLayout(3), entries }));
      textures(pipeline, pass, one);
      pass.dispatchWorkgroups(one.groups);
      pass.end();
      encoder.copyBufferToBuffer(color, 0, read, 0, one.color.length * 4);
      if (one.deep.length > 0) encoder.copyBufferToBuffer(deep, 0, read, one.color.length * 4, one.deep.length * 4);
      device.queue.submit([encoder.finish()]);
      const refused = await device.popErrorScope();
      if (refused) return refused.message.slice(0, 600);
      await read.mapAsync(GPUMapMode.READ);
      const got = new Uint32Array(read.getMappedRange().slice(0));
      for (const made of [color, deep, read]) made.destroy();
      const at = differs(one.want, got, one.floats);
      return at < 0 ? null : `語 ${at}: CPU ${one.want[at].toString(16)}、GPU ${got[at].toString(16)}`;
    };
    // 同じ WGSL の並びは一度だけ作る。組み立てが時間の大半で、テクスチャの 120 件は 2 つの WGSL を使い回す。
    const made = new Map();
    const build = async (code) => {
      device.pushErrorScope("validation");
      const pipeline = device.createComputePipeline({ layout: "auto", compute: { module: device.createShaderModule({ code }), entryPoint: "main" } });
      const refused = await device.popErrorScope();
      return { pipeline, refused };
    };
    for (const [index, one] of cases.entries()) {
      if (one.frame) {
        const why = await draw(one);
        if (why) failures.push({ index, why, steps: one.steps.slice(0, 600) });
        continue;
      }
      const code = `${one.code}
@group(3) @binding(0) var<storage, read> feed: array<u32>;
@group(3) @binding(1) var<storage, read_write> answer: array<u32>;
@compute @workgroup_size(1) fn main(@builtin(global_invocation_id) id: vec3<u32>) {
  let quad = id.x;
  depth = vec4<u32>(0u);
  for (var r = 0u; r < 4u; r++) { for (var p = 0u; p < 4u; p++) { for (var l = 0u; l < 4u; l++) { inputs[r][p][l] = feed[((quad * 4u + l) * 4u + r) * 4u + p]; } } }
  shade();
  for (var l = 0u; l < 4u; l++) {
    let at = (quad * 4u + l) * 18u;
    for (var r = 0u; r < 4u; r++) { for (var p = 0u; p < 4u; p++) { answer[at + r * 4u + p] = outputs[r][p][l]; } }
    answer[at + 16u] = depth[l];
    answer[at + 17u] = kept[l];
  }
}`;
      if (!made.has(code)) made.set(code, await build(code));
      const { pipeline, refused: broken } = made.get(code);
      if (broken) {
        failures.push({ index, why: broken.message.slice(0, 600), steps: one.steps.slice(0, 600) });
        continue;
      }
      device.pushErrorScope("validation");
      const buffer = (size, usage) => device.createBuffer({ size, usage });
      const answer = buffer(words * 4, GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_SRC);
      const read = buffer(words * 4, GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST);
      const encoder = device.createCommandEncoder();
      const pass = encoder.beginComputePass();
      pass.setPipeline(pipeline);
      // 使わない定数のバッファは、自動の配置に現れない。
      const used = [0, 1].filter((slot) => one.code.split("fn shade()")[1].includes(`load_cb${slot}(`));
      if (used.length > 0) {
        const entries = used.map((binding) => ({ binding, resource: { buffer: filled(one.constants[binding]) } }));
        pass.setBindGroup(1, device.createBindGroup({ layout: pipeline.getBindGroupLayout(1), entries }));
      }
      const entries = [{ binding: 0, resource: { buffer: filled(one.inputs) } }, { binding: 1, resource: { buffer: answer } }];
      pass.setBindGroup(3, device.createBindGroup({ layout: pipeline.getBindGroupLayout(3), entries }));
      // 標本する並びは、テクスチャと表のバッファも持つ。
      textures(pipeline, pass, one);
      pass.dispatchWorkgroups(4);
      pass.end();
      encoder.copyBufferToBuffer(answer, 0, read, 0, words * 4);
      device.queue.submit([encoder.finish()]);
      const refused = await device.popErrorScope();
      if (refused) {
        failures.push({ index, why: refused.message.slice(0, 600), steps: one.steps.slice(0, 600) });
        continue;
      }
      await read.mapAsync(GPUMapMode.READ);
      const got = new Uint32Array(read.getMappedRange());
      const at = differs(one.want, got, true);
      if (at >= 0) failures.push({ index, why: `語 ${at}: CPU ${one.want[at].toString(16)}、GPU ${got[at].toString(16)}`, steps: one.steps.slice(0, 600) });
      read.destroy();
      answer.destroy();
    }
    await report({ count: cases.length, failures });
  } catch (error) {
    await report({ error: String(error) });
  }
}

const [casesPath] = process.argv.slice(2);
if (!casesPath) throw new Error("使い方: node node/gpu.mjs <cases.json>");
const cases = await readFile(casesPath);
let finish;
const done = new Promise((resolve) => (finish = resolve));
const server = createServer((request, response) => {
  if (request.url === "/cases") return response.end(cases);
  if (request.url === "/done") {
    let body = "";
    request.on("data", (chunk) => (body += chunk));
    return request.on("end", () => {
      response.end();
      finish(JSON.parse(body));
    });
  }
  response.setHeader("content-type", "text/html; charset=utf-8");
  response.end(`<!doctype html><script>(${page})()</script>`);
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const profile = await mkdtemp(join(tmpdir(), "sake-gpu-"));
const chrome = spawn(
  process.env.SAKE_CHROME ?? "google-chrome",
  ["--headless=new", "--no-sandbox", "--enable-unsafe-webgpu", "--enable-unsafe-swiftshader", "--no-first-run", `--user-data-dir=${profile}`, `http://localhost:${server.address().port}/`],
  { stdio: "ignore" },
);
const ended = new Promise((resolve) => {
  chrome.on("error", (error) => resolve({ error: String(error) }));
  chrome.on("exit", (code) => resolve({ error: `ブラウザが答えの前に終わった (${code})` }));
});
const timer = setTimeout(() => finish({ error: "時間内に終わらない" }), LIMIT_MS);
const result = await Promise.race([done, ended]);
clearTimeout(timer);
chrome.kill();
await ended;
server.close();
await rm(profile, { recursive: true, force: true });
if (result.error) {
  console.error(result.error);
  process.exit(1);
}
for (const failure of result.failures.slice(0, 5)) console.error(`並び ${failure.index}: ${failure.why}\n  ${failure.steps}`);
console.log(`GPU と比べた並び ${result.count}、違い ${result.failures.length}`);
process.exit(result.failures.length === 0 && result.count > 0 ? 0 : 1);
