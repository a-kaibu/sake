// Chrome の Worker で実際にゲストを動かす。--serve なら手元の端末で同じページを開ける。
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [wasm, directory, mode, given, ...extra] = process.argv.slice(2);
const port = Number(given);
if (!directory || (mode && (mode !== "--serve" || !Number.isInteger(port) || port < 1 || port > 65535)) || extra.length) {
  console.error("使い方: node node/browser/check.mjs <sake_node.wasm> <sake-guest --browser の出力先> [--serve ポート]");
  process.exit(2);
}

// 使うファイルだけを先に読む。URL からホストのパスは作らない。
const files = new Map();
async function add(url, path, type = "application/octet-stream") {
  files.set(url, { body: await readFile(path), type });
}
await add("/", new URL("./check.html", import.meta.url), "text/html; charset=utf-8");
await add("/sake_node.wasm", wasm, "application/wasm");
for (const path of ["browser/page", "browser/run", "browser/worker", "browser/files", "browser/paths", "runtime/execution", "runtime/jit", "runtime/storage"]) {
  await add(`/${path}.mjs`, new URL(`../${path}.mjs`, import.meta.url), "text/javascript; charset=utf-8");
}
for (const name of ["headless.exe", "headless.golden", "data.txt", "compute.exe", "compute.golden", "echo.elf", "arm64-cat.elf", "plain.macho", "plain.answer"]) {
  await add("/" + name, join(directory, name));
}

let finish;
const answer = new Promise((resolve) => { finish = resolve; });
const server = createServer((request, response) => {
  response.setHeader("Cross-Origin-Opener-Policy", "same-origin");
  response.setHeader("Cross-Origin-Embedder-Policy", "require-corp");
  response.setHeader("Cross-Origin-Resource-Policy", "same-origin");
  response.setHeader("Cache-Control", "no-store");
  const file = files.get(request.url);
  if (request.method === "GET" && file) {
    response.writeHead(200, { "Content-Type": file.type });
    response.end(file.body);
  } else if (request.method === "POST" && request.url === "/result" && request.headers.origin === origin) {
    let result = "";
    request.setEncoding("utf8");
    request.on("data", (text) => {
      result += text;
      if (result.length > 16384) request.destroy();
    });
    request.on("end", () => {
      response.writeHead(204).end();
      console.log(result);
      finish(result);
    });
  } else {
    response.writeHead(404).end();
  }
});
server.listen(mode ? port : 0, "127.0.0.1");
await once(server, "listening");
const origin = `http://127.0.0.1:${server.address().port}`;
console.log(origin);

async function check() {
  const profile = await mkdtemp(join(tmpdir(), "sake-browser-"));
  const chrome = spawn(process.env.SAKE_CHROME || "google-chrome", [
    "--headless=new", "--no-first-run", "--disable-background-networking", "--disable-dev-shm-usage",
    "--user-data-dir=" + profile, origin,
  ], { stdio: ["ignore", "ignore", "pipe"] });
  let errors = "";
  chrome.stderr.setEncoding("utf8").on("data", (text) => { errors = (errors + text).slice(-2048); });
  const closed = new Promise((resolve) => chrome.once("close", resolve));
  chrome.once("error", (error) => finish(JSON.stringify({ error: error.message })));
  const timer = setTimeout(() => finish('{"error":"Chrome の結果待ちが時間切れ"}'), 120_000);
  try {
    const result = await Promise.race([answer, closed.then((code) => {
      throw new Error(`Chrome が結果を返さずに終了 (${code})\n${errors}`);
    })]);
    const { error, cases } = JSON.parse(result);
    if (error || cases?.length !== 5) throw new Error(error || "結果の件数が違う");
  } finally {
    clearTimeout(timer);
    chrome.kill();
    const stop = setTimeout(() => chrome.kill("SIGKILL"), 5000);
    await closed;
    clearTimeout(stop);
    await rm(profile, { force: true, recursive: true, maxRetries: 4 });
  }
}

if (!mode) {
  try {
    await check();
  } finally {
    server.close();
    server.closeAllConnections();
  }
}
