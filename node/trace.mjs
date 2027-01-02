// 実行の記録・再生・縮小を Node で行う (sake record・replay・minimize と同じ指定・終了コード・記録の形):
//   node node/trace.mjs <sake_node.wasm> record <実行ファイル> <記録> [--root <ディレクトリ>] [--steps <上限>] [--speakers <virtual|none>] [--codepage <932|1252>] [--screen <大きさ>] [--compat <互換設定>] [--bench] [--undrawn-menus] [--opengl-driver]
//   node node/trace.mjs <sake_node.wasm> replay <実行ファイル> <記録>
//   node node/trace.mjs <sake_node.wasm> minimize <実行ファイル> <記録> <出力> [--keep-output <文字列>]
// どれも [--fonts <ディレクトリ>]・[--stdin <ファイル|->]・[--measured-font-list]・[-- <引数>…] を渡せる。実行ファイルと同じディレクトリの
// DLL を添える。record はゲストの終了コード (終了しなければ 125)、replay と minimize は記録と同じなら 0、違えば 1。指定が使えなければ 2。

import fs from "node:fs";
import path from "node:path";

import { Sake } from "./sake.mjs";

const USAGE = "使い方: node node/trace.mjs <sake_node.wasm> record|replay <実行ファイル> <記録> / minimize <実行ファイル> <記録> <出力>\n";

const refuse = (why) => {
  process.stderr.write(`sake: ${why}\n`);
  process.exit(2);
};

// 値を取る指定と、取らない指定。
const VALUED = ["--root", "--steps", "--speakers", "--codepage", "--screen", "--compat", "--keep-output", "--fonts", "--stdin"];
const FLAGS = ["--bench", "--undrawn-menus", "--opengl-driver", "--measured-font-list"];
// 記録する実行の指定 (再生と縮小は記録の設定で実行する)。
const RECORDING = ["--root", "--steps", "--speakers", "--codepage", "--screen", "--compat", "--bench", "--undrawn-menus", "--opengl-driver"];

const parse = (words) => {
  const end = words.indexOf("--");
  const [ours, guest] = end === -1 ? [words, []] : [words.slice(0, end), words.slice(end + 1)];
  const positional = [];
  const options = new Map();
  for (let at = 0; at < ours.length; at += 1) {
    const word = ours[at];
    if (VALUED.includes(word)) {
      at += 1;
      if (at === ours.length) refuse(`${word} の値がありません`);
      options.set(word, ours[at]);
    } else if (FLAGS.includes(word)) options.set(word, "");
    else if (word.startsWith("--")) refuse(`知らない指定: ${word}`);
    else positional.push(word);
  }
  return { positional, options, guest };
};

const { positional, options, guest } = parse(process.argv.slice(2));
const [wasm, command, exe, trace, out] = positional;
const wanted = { record: 4, replay: 4, minimize: 5 }[command];
if (wanted === undefined || positional.length !== wanted) {
  process.stderr.write(USAGE);
  process.exit(2);
}
if (command !== "record" && RECORDING.some((option) => options.has(option))) refuse(`${command} は記録の設定で実行する (${RECORDING.join("・")} は使えない)`);
if (command !== "minimize" && options.has("--keep-output")) refuse("--keep-output は minimize だけで使う");
if (options.has("--compat") && options.has("--speakers")) refuse("--compat と --speakers は一緒に使えない (互換設定が音の装置を決める)");

const read = (file) => {
  try {
    return fs.readFileSync(file);
  } catch (error) {
    return refuse(`${file}: ${error.message}`);
  }
};

// ディレクトリ `dir` の、拡張子が `extensions` のどれか (大文字と小文字は区別しない) のファイルの [名前, 中身] を名前の順に。
const files = (dir, extensions) => {
  let names;
  try {
    names = fs.readdirSync(dir);
  } catch (error) {
    return refuse(`${dir}: ${error.message}`);
  }
  return names
    .filter((name) => extensions.some((extension) => name.toLowerCase().endsWith(extension)) && fs.statSync(path.join(dir, name), { throwIfNoEntry: false })?.isFile())
    .sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)))
    .map((name) => [name, read(path.join(dir, name))]);
};

const number = (option, fallback) => {
  const value = options.get(option) ?? fallback;
  if (!/^\d+$/.test(value) || BigInt(value) >= 1n << 64n) refuse(`${option} の値 ${value}`);
  return value;
};
const speakers = options.get("--speakers") ?? "virtual";
if (speakers !== "virtual" && speakers !== "none") refuse(`--speakers の値 ${speakers}: virtual か none`);

const image = read(exe);
const libraries = files(path.dirname(exe), [".dll"]);
let fonts = [];
if (options.has("--fonts")) {
  fonts = files(options.get("--fonts"), [".ttc", ".ttf", ".fon"]);
  if (fonts.length === 0) refuse(`${options.get("--fonts")}: フォントのファイルがありません`);
}
const stdinFrom = options.get("--stdin");
const stdin = stdinFrom === undefined ? undefined : read(stdinFrom === "-" ? 0 : stdinFrom);
const marked = (value) => (value === undefined ? "" : `=${value}`);
const compat = options.has("--compat") ? read(options.get("--compat")).toString("utf8") : undefined;

const sake = new Sake(options.get("--root") ?? path.dirname(exe));
await sake.load(wasm);
const given = {
  name: path.basename(exe),
  libraries,
  fonts,
  stdin,
  words: [
    options.has("--measured-font-list") ? "measured" : "supplied",
    stdin === undefined ? "nul" : "pipe",
    marked(options.get("--screen")),
    options.has("--undrawn-menus") ? "undrawn" : "unsupported",
    options.has("--opengl-driver") ? "driver" : "generic",
    marked(compat),
    marked(options.get("--keep-output")),
    ...guest,
  ],
};
let result;
if (command === "record") {
  result = sake.record(image, given, {
    stepLimit: BigInt(number("--steps", "1000000000")),
    speakers,
    codepage: Number(number("--codepage", "932")),
    bench: options.has("--bench"),
  });
} else if (command === "replay") result = sake.replay(image, given, read(trace));
else result = sake.minimize(image, given, read(trace));
process.stderr.write(result.message);
if (result.trace !== undefined) {
  const to = command === "record" ? trace : out;
  try {
    fs.writeFileSync(to, result.trace);
  } catch (error) {
    refuse(`${to}: ${error.message}`);
  }
}
process.exitCode = result.code;
