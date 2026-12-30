import { GuestApp, runGuest } from "./run.mjs";

const status = document.querySelector("#status");
const button = document.querySelector("button");
const body = document.querySelector("tbody");
const encode = (text) => new TextEncoder().encode(text);

async function bytes(file) {
  const response = await fetch("/" + file);
  if (!response.ok) throw new Error(file + " を読み込めない");
  return new Uint8Array(await response.arrayBuffer());
}

async function cases() {
  const input = Uint8Array.of(0, 1, 2, 127, 128, 255, 10);
  const answer = new TextDecoder().decode(await bytes("plain.answer")).trim().match(/^exit (\d+) ((?:[0-9a-f]{2})+)$/);
  if (!answer) throw new Error("Mac の期待値が読めない");
  return [
    ["Windows 計算", "compute.exe", { codepage: 1252 }, 42, await bytes("compute.golden")],
    ["Windows 入出力", "headless.exe", { codepage: 1252, files: [["DATA.TXT", await bytes("data.txt")]] }, 42, await bytes("headless.golden")],
    ["Linux i386", "echo.elf", { os: "linux", args: ["/echo", "hello", "日本語"], eager: true }, 0, encode("hello 日本語\n")],
    ["Linux Arm64", "arm64-cat.elf", { os: "linux", args: ["/cat"], input, eager: true }, 0, input],
    ["Mac x86-64", "plain.macho", { os: "mac", args: ["/private/tmp/plain"], eager: true }, Number(answer[1]), Uint8Array.from(answer[2].match(/../g), (n) => parseInt(n, 16))],
  ];
}

function match(label, bytes, expected) {
  const at = bytes.findIndex((n, i) => n !== expected[i]);
  if (at !== -1 || bytes.length !== expected.length) throw new Error(`${label} の ${at < 0 ? bytes.length : at} バイト目が異なる`);
}

async function check(module, file, options, code, stdout) {
  const image = await bytes(file);
  const reference = await runGuest(module, image, { ...options, translate: false, signal: AbortSignal.timeout(60_000) });
  function verify(result) {
    const { report, firstCalls, changes } = result;
    if (!report.end?.startsWith("Exited") || result.code !== code) throw new Error(`終了 ${report.end ?? report.error} (${result.code})`);
    match("標準出力", result.stdout, stdout);
    match("標準エラー", result.stderr, new Uint8Array());
    if (file === "headless.exe") {
      if (changes.length !== 1) throw new Error("変更されたファイル数が違う");
      match("名前", changes[0][0], encode("written.txt"));
      match("書いた内容", changes[0][1], encode("sake-wrote-this-file"));
    }
    if (result.liveBlocks || result.linkedSlots) throw new Error("解放されていないブロックがある");
    if (result !== reference) {
      if (!reference.report.steps || report.steps !== reference.report.steps) throw new Error(`実行命令数が違う ${reference.report.steps} / ${report.steps}`);
      if (!firstCalls || firstCalls !== Number(report.translated)) throw new Error(`初回呼び出し ${firstCalls}、翻訳 ${report.translated}`);
    }
  }
  verify(reference);
  const start = performance.now();
  const app = new GuestApp(module, new Blob([image]));
  try {
    const first = await app.run({ ...options, signal: AbortSignal.timeout(60_000) });
    const coldMs = performance.now() - start;
    verify(first);
    const again = performance.now();
    const second = await app.run({ ...options, signal: AbortSignal.timeout(60_000) });
    const warmMs = performance.now() - again;
    verify(second);
    return {
      coldMs, warmMs, runMs: Number(first.runNanos) / 1e6, memoryMiB: first.memoryBytes / 1048576,
      wasmKiB: Number(first.report.wasm_bytes) / 1024, steps: first.report.steps, firstCalls: first.firstCalls,
    };
  } finally {
    app.close();
  }
}

async function run() {
  button.disabled = true;
  body.replaceChildren();
  delete status.dataset.error;
  status.textContent = "Wasm をコンパイル中…";
  const result = { cases: [] };
  try {
    const start = performance.now();
    const module = await WebAssembly.compileStreaming(fetch("/sake_node.wasm"));
    result.loadMs = performance.now() - start;
    for (const [name, ...args] of await cases()) {
      status.textContent = name + " を照合中…";
      const record = await check(module, ...args);
      result.cases.push({ name, ...record });
      const row = body.insertRow();
      const heading = document.createElement("th");
      heading.scope = "row";
      heading.textContent = name;
      row.append(heading);
      for (const number of [record.coldMs, record.warmMs, record.memoryMiB]) row.insertCell().textContent = number.toFixed(1);
    }
    status.textContent = `${result.cases.length} 件すべて一致しました`;
  } catch (error) {
    status.dataset.error = "";
    result.error = status.textContent + " " + error;
    status.textContent = result.error;
  } finally {
    button.disabled = false;
    await fetch("/result", { method: "POST", body: JSON.stringify(result) });
  }
}
button.addEventListener("click", run);
await run();
