// Node のコマンド (run.mjs・prof.mjs・trace.mjs) が、Windows の実行ファイルに添えるものをファイルから読む。

import fs from "node:fs";
import path from "node:path";

// 使えない指定の理由を標準エラーへ書いて終了コード 2 で終わる。
export const refuse = (why) => {
  process.stderr.write(`sake: ${why}\n`);
  process.exit(2);
};

export const read = (file) => {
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

// 実行ファイル `exe` に添えるもの (Execution.give の形)。同じディレクトリの DLL と、指定 `options` (Map。--fonts・--stdin・
// --measured-font-list・--screen・--undrawn-menus・--opengl-driver・--compat・--keep-output)、ゲストの引数 `guest`。
export const given = (exe, options, guest) => {
  let fonts = [];
  if (options.has("--fonts")) {
    fonts = files(options.get("--fonts"), [".ttc", ".ttf", ".fon"]);
    if (fonts.length === 0) refuse(`${options.get("--fonts")}: フォントのファイルがありません`);
  }
  const from = options.get("--stdin");
  const stdin = from === undefined ? undefined : read(from === "-" ? 0 : from);
  const marked = (value) => (value === undefined ? "" : `=${value}`);
  const compat = options.has("--compat") ? read(options.get("--compat")).toString("utf8") : undefined;
  return {
    name: path.basename(exe),
    libraries: files(path.dirname(exe), [".dll"]),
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
};

// `words` のうち、値を取る指定 `valued` と取らない指定 `flags` を Map にして返す (他の語は見ない)。
export const chosen = (words, valued, flags) => {
  const options = new Map();
  for (const name of valued) {
    const at = words.indexOf(name);
    if (at === -1) continue;
    if (at + 1 === words.length) refuse(`${name} の値がありません`);
    options.set(name, words[at + 1]);
  }
  for (const name of flags) if (words.includes(name)) options.set(name, "");
  return options;
};

// run.mjs と prof.mjs が添えるものに使う指定 (値を取るもの、取らないもの)。
export const PROGRAM_VALUED = ["--fonts", "--stdin", "--screen", "--compat"];
export const PROGRAM_FLAGS = ["--measured-font-list", "--undrawn-menus", "--opengl-driver"];
