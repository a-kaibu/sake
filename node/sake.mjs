// sake の Node (V8) のホスト。sake_node.wasm (crates/sake-node) を読み込み、その import
// (記憶域・時計・コンソール・ブロックの読み込みと呼び出し) を Node の機能で与える。
//
// 記憶域はディレクトリ `root` の中だけ。名前は大文字と小文字を区別せずに探す
// (crates/sake-host-native と同じ振る舞い)。要求は受けた時点で終わる。

import crypto from "node:crypto";
import fs from "node:fs";
import { Execution } from "./runtime/execution.mjs";
import { Namespace, storageError } from "./runtime/namespace.mjs";
import { NOT_FOUND } from "./runtime/storage.mjs";

// ブロックの module のバイト列を違える通し番号。プロセスの全ての Sake で一つ (Sake ごとに数え直すと、作り直した Sake が前の
// Sake と同じバイト列を読み込み、V8 が機械語を使い回す)。この module の写しが一つのプロセスに幾つあっても
// (node/bench.mjs の前後の比較は変更前のリポジトリの sake.mjs も読み込む) 同じ数を数えるよう、globalThis の
// Symbol.for の欄に置く。写しごとの変数に置くと、変更前の Sake が変更後の Sake の訳したバイト列と同じものを
// 読み込み、V8 が変更後の機械語を使い回して、変更前だけが速く測れる。
const FRESH_SERIAL = Symbol.for("sake.freshSerial");
globalThis[FRESH_SERIAL] ??= { next: 0 };
const freshSerial = globalThis[FRESH_SERIAL];

export class Sake extends Execution {
  // `quiet` なら出力を捨てる。`profile` ならブロックの compile・Instance・リンクも別々に測る。
  // 頻繁なリンクへの時計の追加は、計測を頼まれたときだけにする。
  // ブロックの module には、いつも末尾に通し番号の custom section を足して、バイト列を毎回違える (fresh)。
  // V8 は同じプロセスの中で同じバイト列の module の機械語を使い回す (二度目からは Module の Liftoff の
  // コンパイルも初回呼び出しの遅延コンパイルも起きず、背景で最適化した機械語がすぐ走る)。同じゲストを
  // 繰り返し動かしても、新しいゲームで初めて訳したブロックと同じ費用で測る (性能のゲート・計測・試験で選べない。
  // docs/measurements.md「V8 の初回呼び出しと同じバイト列の使い回し」)。
  constructor(root, { quiet = false, profile = false } = {}) {
    super(process.hrtime.bigint, profile);
    this.disk = new Namespace(this, root);
    this.blockBytes = this.fresh;
    this.quiet = quiet;
  }

  // 通し番号の custom section (名前 `sake.fresh:<番号>`、中身なし) を足した module の写し。
  // 名前は 11 文字と 16 桁以下の番号なので、節の長さ (名前の長さの 1 バイトと名前) は LEB128 の 1 バイトに収まる。
  // 区切りの `:` は、写しごとに数えていた頃の名前 (`sake.fresh.<番号>`) と重ならないためのもの (前後の比較の
  // 変更前がその頃の sake.mjs でも、両方の番号が同じ名前にならない)。
  fresh(bytes) {
    const name = new TextEncoder().encode(`sake.fresh:${freshSerial.next++}`);
    const section = [0, name.length + 1, name.length];
    const out = new Uint8Array(bytes.length + section.length + name.length);
    out.set(bytes);
    out.set(section, bytes.length);
    out.set(name, bytes.length + section.length);
    return out;
  }

  // 0 で区切った名前 (WTF-8) の並び (host.rs の joined)。各々の Buffer は Wasm のメモリの写し。
  names(ptr, len) {
    const bytes = this.bytes(ptr, len);
    const names = [];
    let start = 0;
    for (let at = 0; at <= len; at++) {
      if (at === len || bytes[at] === 0) {
        names.push(Buffer.from(bytes.subarray(start, at)));
        start = at + 1;
      }
    }
    return names;
  }

  async load(wasmPath) {
    const started = process.hrtime.bigint();
    const bytes = fs.readFileSync(wasmPath);
    const read = process.hrtime.bigint();
    const module = await WebAssembly.compile(bytes);
    await this.attach(module, started, read);
  }

  imports() {
    return {
      ...super.imports(),
      host_open: (ptr, len, how, out) => this.disk.open(this.names(ptr, len), how, out),
      host_change: (ptr, len, change) => this.disk.change(this.names(ptr, len), change),
      host_relocate: (fromPtr, fromLen, toPtr, toLen, how) => this.disk.relocate(this.names(fromPtr, fromLen), this.names(toPtr, toLen), how),
      host_hard_link: (ptr, len, namePtr, nameLen) => this.disk.hardLink(this.names(ptr, len), this.names(namePtr, nameLen)),
      host_identify: (ptr, len, out) => this.disk.identify(this.names(ptr, len), out),
      host_list: (ptr, len, out, cap) => this.disk.list(len === 0 ? [] : this.names(ptr, len), out, cap),
      host_close: (token) => {
        const fd = this.disk.files.get(token);
        if (fd !== undefined) fs.closeSync(fd);
        this.disk.files.delete(token);
      },
      host_read: (token, offset, len, out) => {
        const fd = this.disk.files.get(token);
        if (fd === undefined) return -BigInt(NOT_FOUND);
        try {
          let done = 0;
          while (done < len) {
            const got = fs.readSync(fd, this.bytes(out + done, len - done), 0, len - done, Number(offset) + done);
            if (got === 0) break;
            done += got;
          }
          return BigInt(done);
        } catch (error) {
          return -BigInt(storageError(error));
        }
      },
      host_write: (token, offset, data, len) => {
        const fd = this.disk.files.get(token);
        if (fd === undefined) return -BigInt(NOT_FOUND);
        try {
          let done = 0;
          while (done < len) done += fs.writeSync(fd, this.bytes(data + done, len - done), 0, len - done, Number(offset) + done);
          return BigInt(done);
        } catch (error) {
          return -BigInt(storageError(error));
        }
      },
      host_resize: (token, len) => {
        const fd = this.disk.files.get(token);
        if (fd === undefined) return NOT_FOUND;
        try {
          fs.ftruncateSync(fd, Number(len));
          return 0;
        } catch (error) {
          return storageError(error);
        }
      },
      host_random: (ptr, len) => {
        try {
          crypto.randomFillSync(this.bytes(ptr, len));
          return 0;
        } catch {
          return 1;
        }
      },
      host_console: (stream, ptr, len) => {
        if (this.quiet) return 0;
        try {
          fs.writeSync(stream === 0 ? 1 : 2, this.bytes(ptr, len));
          return 0;
        } catch {
          return 1;
        }
      },
    };
  }

  // 実行ファイル `exe` を `at` 個の命令まで実行し、そこの実行の全体の保存 (Buffer) を返す。指定は run と同じ。保存する前に終われば投げる。
  save(exe, at, { translate = true, stepLimit = 1_000_000_000n, speakers = "virtual", codepage = 932, given } = {}) {
    if (given !== undefined) this.give(given);
    this.bytes(this.exports.sake_input(exe.length), exe.length).set(exe);
    this.resetRunMetrics();
    const status = this.exports.sake_save(translate ? 1 : 0, stepLimit, speakers === "none" ? 1 : 0, codepage, at) >>> 0;
    if (status !== 0) throw new Error(this.output());
    return Buffer.from(this.bytes(this.exports.sake_output(), this.exports.sake_output_len()));
  }

  // 保存 `saved` の続きを終わるまで実行する。結果は run と同じ。
  resume(saved, { translate = true } = {}) {
    return this.measure(saved, () => this.exports.sake_open(translate ? 1 : 0));
  }

  // 実行ファイル `exe` (名前 `name`) を、体験版の場面の台本 `program` (crates/sake-trials の書くテキスト) に従って、仮想の
  // 時計で動かし、台本の報告を結果の `report` に返す。`libraries` と `fonts` は、同じディレクトリの DLL と機械のフォントの [名前, 中身] の並び。
  // 台本か指定が使えなければ、その理由を投げる。画面の絵は返さない。
  runScenes(exe, { name, codepage, screen, program, libraries, fonts, stepLimit = (1n << 63n) - 1n }) {
    this.beside(libraries, fonts);
    const words = new TextEncoder().encode([name, String(codepage), screen, program].join("\0"));
    this.bytes(this.exports.sake_arguments(words.length), words.length).set(words);
    this.bytes(this.exports.sake_input(exe.length), exe.length).set(exe);
    this.resetRunMetrics();
    const status = this.exports.sake_run_scenes(stepLimit) >>> 0;
    const report = this.output();
    if (status !== 0) throw new Error(report);
    return { report };
  }

  // 記録・再生・縮小の実行するもの `given` (give の形) と、読む記録 `recorded` を置いて `start` を呼び、
  // 終了コード `code` と標準エラーに書く文 `message` を返す。
  traced(exe, given, recorded, start) {
    this.give(given);
    this.bytes(this.exports.sake_input(exe.length), exe.length).set(exe);
    if (recorded !== undefined) this.bytes(this.exports.sake_recorded(recorded.length), recorded.length).set(recorded);
    this.resetRunMetrics();
    const code = start() >>> 0;
    return { code, message: this.output() };
  }

  // 書かれた記録 (Buffer)。書かれていなければ undefined。
  takeTrace() {
    const length = this.exports.sake_trace() >>> 0;
    return length === 0 ? undefined : Buffer.from(this.bytes(this.exports.sake_output(), length));
  }

  // `meter` ({ every, args, argsLimit }。run の record と同じ) があれば、次の記録か再生を計測して `start` を呼び、記録を結果の `profile` に返す。
  metered(meter, start) {
    if (meter === undefined) return start();
    const patterns = new TextEncoder().encode(meter.args);
    this.bytes(this.exports.sake_capture(patterns.length, meter.argsLimit), patterns.length).set(patterns);
    this.exports.sake_metered(meter.every);
    const result = start();
    this.exports.sake_profile();
    return { ...result, profile: this.output() };
  }

  // 実行ファイル `exe` を実行して記録する (`translate` は run と同じ。既定はネイティブの sake record と同じ参照実行器)。結果の
  // `trace` は記録 (指定が使えなければ undefined)。
  record(exe, given, { translate = false, baseline = false, stepLimit = 1_000_000_000n, speakers = "virtual", codepage = 932, bench = false, script, virtualClock = false, meter } = {}) {
    const flags = [translate ? (baseline ? 2 : 1) : 0, stepLimit, speakers === "none" ? 1 : 0, codepage, bench ? 1 : 0];
    return this.metered(meter, () => {
      this.drive(script, virtualClock);
      const result = this.traced(exe, given, undefined, () => this.exports.sake_record(...flags));
      return { ...result, trace: this.takeTrace() };
    });
  }

  // 記録 `recorded` を実行ファイル `exe` で再生する。`cross` なら記録と違う実行器の記録を再生する。
  replay(exe, given, recorded, { translate = false, baseline = false, cross = false, meter } = {}) {
    return this.metered(meter, () => this.traced(exe, given, recorded, () => this.exports.sake_replay(translate ? (baseline ? 2 : 1) : 0, cross ? 1 : 0)));
  }

  // 記録 `recorded` を縮める。結果の `trace` は縮めた記録 (縮められなければ undefined)。
  minimize(exe, given, recorded) {
    const result = this.traced(exe, given, recorded, () => this.exports.sake_minimize());
    return { ...result, trace: this.takeTrace() };
  }
}
