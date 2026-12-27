// 体験版を場面の台本に従って Node (V8) で動かし、台本の報告を書く:
//      node node/stage.mjs <sake_node.wasm> <実行ファイル> <機械のフォントのディレクトリ> <場面の台本> <932|1252> <1024x768|1280x720> <報告>
//
// 台本と報告の形は crates/sake-drive/src/scenes.rs。時計は仮想の時計で、`sake prof run --virtual-clock --scenes` と同じ時刻に同じ画面が出る。
// 記憶域の根は実行ファイルのディレクトリ。画面の絵は書かない (体験版の画面には公開できないものがある)。

import fs from "node:fs";
import path from "node:path";

import { Sake } from "./sake.mjs";

const [wasm, exe, fonts, program, codepage, screen, report, ...extra] = process.argv.slice(2);
if (report === undefined || extra.length > 0) {
  process.stderr.write("使い方: node node/stage.mjs <sake_node.wasm> <実行ファイル> <機械のフォントのディレクトリ> <場面の台本> <932|1252> <1024x768|1280x720> <報告>\n");
  process.exit(2);
}
// ディレクトリ `dir` の、拡張子が `kinds` のどれかのファイルの [名前, 中身] を名前の順に。
const files = (dir, kinds) =>
  fs
    .readdirSync(dir, { withFileTypes: true })
    .filter((entry) => entry.isFile() && kinds.test(entry.name))
    .map((entry) => entry.name)
    .sort()
    .map((name) => [name, fs.readFileSync(path.join(dir, name))]);
const root = path.dirname(exe);
const sake = new Sake(root, { quiet: true });
await sake.load(wasm);
const played = sake.runScenes(fs.readFileSync(exe), {
  name: path.basename(exe),
  codepage,
  screen,
  program: fs.readFileSync(program, "utf8"),
  libraries: files(root, /\.dll$/i),
  fonts: files(fonts, /\.(ttc|ttf|fon)$/i),
});
fs.writeFileSync(report, played.report);
