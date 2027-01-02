// 静的リンクの Linux のコマンド (kernels.c) を headless Chrome の Worker で動かして、出力を並べる (README.md)。
// 使い方: node crates/sake-bench/speed/chrome.mjs <sake_node.wasm> <実行ファイル>。Playwright とその chromium が要る。
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";

const { chromium } = createRequire(import.meta.url)("playwright");
const [wasm, elf] = process.argv.slice(2);
if (!elf) {
  console.error("使い方: node crates/sake-bench/speed/chrome.mjs <sake_node.wasm> <実行ファイル>");
  process.exit(2);
}
const node = new URL("../../../node/", import.meta.url);
const files = new Map([["/", [Buffer.from("<!doctype html><meta charset=utf-8>"), "text/html"]], ["/sake_node.wasm", [await readFile(wasm), "application/wasm"]], ["/app", [await readFile(elf), "application/octet-stream"]]]);
for (const p of ["browser/run", "browser/worker", "browser/files", "browser/paths", "runtime/execution", "runtime/jit", "runtime/storage"]) files.set(`/${p}.mjs`, [await readFile(new URL(`${p}.mjs`, node)), "text/javascript"]);
const server = createServer((q, r) => {
  const f = files.get(q.url);
  r.writeHead(f ? 200 : 404, { "Content-Type": f?.[1] ?? "text/plain", "Cross-Origin-Opener-Policy": "same-origin", "Cross-Origin-Embedder-Policy": "require-corp" });
  r.end(f?.[0]);
}).listen(0, "127.0.0.1");
await new Promise((ok) => server.once("listening", ok));
const browser = await chromium.launch();
const page = await browser.newPage();
await page.goto(`http://127.0.0.1:${server.address().port}/`);
const out = await page.evaluate(async () => {
  const { runGuest } = await import("/browser/run.mjs");
  const module = await WebAssembly.compileStreaming(fetch("/sake_node.wasm"));
  const image = await (await fetch("/app")).blob();
  const r = await runGuest(module, image, { os: "linux", args: ["/app"], stepLimit: 1000000000000n });
  return { code: r.code, end: r.report.end ?? r.report.error, stdout: new TextDecoder().decode(r.stdout), version: navigator.userAgent };
});
console.log(out.version, out.code, out.end);
process.stdout.write(out.stdout);
process.exitCode = out.code;
await browser.close();
server.close();
server.closeAllConnections();
