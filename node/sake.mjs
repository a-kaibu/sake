// sake の Node (V8) のホスト。sake_node.wasm (crates/sake-node) を読み込み、その import
// (記憶域・時計・コンソール・ブロックの読み込みと呼び出し) を Node の機能で与える。
//
// 記憶域はディレクトリ `root` の中だけ。名前は大文字と小文字を区別せずに探す
// (crates/sake/src/host/native.rs と同じ振る舞い)。要求は受けた時点で終わる。
//
// 翻訳したブロックは V8 が `WebAssembly.Instance` にする。ブロックのメモリと演算の import は
// 受け口の module を通して sake_node.wasm の関数を直に呼ぶ。sake_node.wasm はブロックを、つなぎの module の呼び口
// (chain.rs の call) で JavaScript を通らずに呼ぶ: 呼び口が状態の記憶 (abi.rs の STATE_LEN バイト) をブロックの記憶へ
// 写してから表 blocks の run を呼び、返った後に写し戻す。つなぎの表 (abi.rs の LINK_SLOTS 欄の funcref の表) と
// 欄の印 (状態の記憶の LINK_TAGS から) は jit_link が置き、jit_unlink が全て、jit_unlink_slot が一つだけ空にする。
//
// 状態の記憶・つなぎの表・受け口は番地の幅ごとに一組 (makeSide) あり、実行器が作られるときに自分の組を選ぶ
// (jit_narrow は load が作った 32 ビットの組、jit_wide はその CPU のための新しい 64 ビットの組)。一つの実行が
// 32 ビットと 64 ビットの実行器を持つとき、実行器は使う前に jit_use で自分の組に替える。

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const SCRATCH = 64;
const RUNNING = 96;
const LINK_SLOTS = 4096;
const LINK_TAGS = 1024;
const SCRATCH_LEN = 32;
// 中継ぎの module: import は表 env.callers (funcref、1 欄)、export は jit_call(module i32, state i32, budget i64) -> i32
// = callers[0](module, state, budget) (call_indirect)。sake_node.wasm の import jit_call と同じ型。
const TRAMPOLINE = new Uint8Array([
  0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
  // 型: (i32 i32 i64) -> i32
  0x01, 0x08, 0x01, 0x60, 0x03, 0x7f, 0x7f, 0x7e, 0x01, 0x7f,
  // import: env.callers 表 funcref、最小 1
  0x02, 0x11, 0x01, 0x03, 0x65, 0x6e, 0x76, 0x07, 0x63, 0x61, 0x6c, 0x6c, 0x65, 0x72, 0x73, 0x01, 0x70, 0x00, 0x01,
  // 関数: 型 0
  0x03, 0x02, 0x01, 0x00,
  // export: jit_call = 関数 0
  0x07, 0x0c, 0x01, 0x08, 0x6a, 0x69, 0x74, 0x5f, 0x63, 0x61, 0x6c, 0x6c, 0x00, 0x00,
  // 本体: local.get 0, 1, 2; i32.const 0; call_indirect 型 0 表 0
  0x0a, 0x0f, 0x01, 0x0d, 0x00, 0x20, 0x00, 0x20, 0x01, 0x20, 0x02, 0x41, 0x00, 0x11, 0x00, 0x00, 0x0b,
]);

// StorageError::code と同じ番号。
const NOT_FOUND = 1;
const PATH_NOT_FOUND = 2;
const ACCESS_DENIED = 3;
const IS_DIRECTORY = 4;
const ALREADY_EXISTS = 5;
const FAILED = 6;
const NOT_EMPTY = 7;
const NOT_DIRECTORY = 8;

const KNOWN_ERRORS = { ENOENT: NOT_FOUND, EACCES: ACCESS_DENIED, EPERM: ACCESS_DENIED, EEXIST: ALREADY_EXISTS, EISDIR: IS_DIRECTORY, ENOTDIR: PATH_NOT_FOUND, ENOTEMPTY: NOT_EMPTY };

function storageError(error) {
  return KNOWN_ERRORS[error?.code] ?? FAILED;
}

// 記憶域の名前と道筋は WTF-8 のバイト (Buffer) のまま扱う (crates/sake/src/text.rs の Wtf8)。W 版の関数の名前の対に
// なっていないサロゲートも損なわない: Linux の fs はバッファの名前をそのまま OS へ渡し (実ホストの Unix と同じ
// バイト)、readdir もバイトのまま返す。Windows の Node は名前を UTF-8 として UTF-16 へ変えるので、サロゲートの
// 3 バイトを含む名前は別の名前になる。その名前は開かずに FAILED にする (別のファイルを作らない)。
const SEPARATOR = Buffer.from(path.sep);

// WTF-8 のバイトの UTF-16 の単位の並び (Rust の Wtf8::to_units と同じ)。並びは Rust が確かめた WTF-8 か、
// readdir の名前 (WTF-8 でなければ Rust の parse_listing が拒む)。読めないバイトは一単位ずつ 0xFFFD にする。
function wtf8Units(bytes) {
  const units = [];
  for (let at = 0; at < bytes.length; ) {
    const first = bytes[at];
    const len = first < 0x80 ? 1 : first >= 0xf0 ? 4 : first >= 0xe0 ? 3 : first >= 0xc0 ? 2 : 0;
    if (len === 0 || at + len > bytes.length) {
      units.push(0xfffd);
      at++;
      continue;
    }
    let code = len === 1 ? first : first & (0xff >> (len + 1));
    for (let next = 1; next < len; next++) code = (code << 6) | (bytes[at + next] & 0x3f);
    if (code >= 0x10000) {
      code -= 0x10000;
      units.push(0xd800 + (code >> 10), 0xdc00 + (code & 0x3ff));
    } else {
      units.push(code);
    }
    at += len;
  }
  return units;
}

// 名前に対になっていないサロゲート (0xED 0xA0..0xBF で始まる 3 バイト) があるか。
function hasSurrogate(bytes) {
  for (let at = 0; at + 1 < bytes.length; at++) if (bytes[at] === 0xed && bytes[at + 1] >= 0xa0) return true;
  return false;
}

// 道筋 `dir` (Buffer) の下の名前 `name` (Buffer) の道筋。
function join(dir, name) {
  return Buffer.concat([dir, SEPARATOR, name]);
}

// `dir` の中で、大文字と小文字の違いを除いて `name` に一致する名前。`fold` は名前を畳む関数 (Sake#fold)。
function find(dir, name, fold) {
  if (process.platform === "win32" && hasSurrogate(name)) throw Object.assign(new Error("名前のサロゲート"), { code: "SAKE_SURROGATE" });
  const exact = join(dir, name);
  try {
    fs.lstatSync(exact);
    return exact;
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
  }
  const wanted = fold(name);
  for (const entry of fs.readdirSync(dir, { encoding: "buffer" })) {
    if (fold(entry) === wanted) return join(dir, entry);
  }
  return null;
}

// ブロックの module のバイト列を違える通し番号。プロセスの全ての Sake で一つ (Sake ごとに数え直すと、作り直した Sake が前の
// Sake と同じバイト列を読み込み、V8 が機械語を使い回す)。この module の写しが一つのプロセスに幾つあっても
// (node/bench.mjs の前後の比較は変更前のリポジトリの sake.mjs も読み込む) 同じ数を数えるよう、globalThis の
// Symbol.for の欄に置く。写しごとの変数に置くと、変更前の Sake が変更後の Sake の訳したバイト列と同じものを
// 読み込み、V8 が変更後の機械語を使い回して、変更前だけが速く測れる。
const FRESH_SERIAL = Symbol.for("sake.freshSerial");
globalThis[FRESH_SERIAL] ??= { next: 0 };
const freshSerial = globalThis[FRESH_SERIAL];

export class Sake {
  // `quiet` なら出力を捨てる。`profile` ならブロックの compile・Instance・リンクも別々に測る。
  // 頻繁なリンクへの時計の追加は、計測を頼まれたときだけにする。
  // ブロックの module には、いつも末尾に通し番号の custom section を足して、バイト列を毎回違える (fresh)。
  // V8 は同じプロセスの中で同じバイト列の module の機械語を使い回す (二度目からは Module の Liftoff の
  // コンパイルも初回呼び出しの遅延コンパイルも起きず、背景で最適化した機械語がすぐ走る)。同じゲストを
  // 繰り返し動かしても、新しいゲームで初めて訳したブロックと同じ費用で測る (性能のゲート・計測・試験で選べない。
  // docs/measurements.md「V8 の初回呼び出しと同じバイト列の使い回し」)。
  constructor(root, { quiet = false, profile = false } = {}) {
    this.root = Buffer.from(root);
    this.quiet = quiet;
    this.profile = profile;
    this.start = process.hrtime.bigint();
    this.files = new Map();
    this.nextToken = 1n;
    this.blocks = [];
    // 返されて空いた blocks の番号。
    this.freeBlocks = [];
    // blocks の各関数を読み込んだまとめた module ({ bytes: Wasm のバイト数, live: 返されていない関数の数 }) と、
    // 返されていない関数のあるまとめた module のバイト数の合計と、実行の中の最大。
    this.blockBatches = [];
    this.liveBytes = 0;
    this.peakBytes = 0;
    this.sleeper = new Int32Array(new SharedArrayBuffer(4));
    // ブロックの run を番号の欄に置く表 (つなぎの module の呼び口が引く。jit_instantiate が伸ばす)。
    this.blockTable = new WebAssembly.Table({ element: "anyfunc", initial: 0 });
    // sake_node.wasm の import jit_call は中継ぎの module (TRAMPOLINE) の export。中継ぎは表 callers の欄 0 を
    // 呼ぶ。sake_node.wasm を作るより後にしか作れないつなぎの module の呼び口を、useSide がそこに置く。
    this.callers = new WebAssembly.Table({ element: "anyfunc", initial: 1, maximum: 1 });
    this.trampoline = new WebAssembly.Instance(new WebAssembly.Module(TRAMPOLINE), { env: { callers: this.callers } });
    // 番号の組 (0 は 32 ビットの組)。捨てた 64 ビットの組の番号は undefined。
    this.sides = [];
    this.resetRunMetrics();
  }

  // 同じ Sake で繰り返す場合も、一回の実行に使った時間と数だけを返す。
  resetRunMetrics() {
    this.instantiateNanos = 0n;
    this.blockCompileNanos = 0n;
    this.blockInstanceNanos = 0n;
    this.linkNanos = 0n;
    this.moduleCount = 0;
    this.linkWrites = 0;
    // instantiateNanos のうち、初回呼び出し (V8 の遅延コンパイル) の時間と回数。
    this.firstCallNanos = 0n;
    this.firstCalls = 0;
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

  bytes(ptr, len) {
    return new Uint8Array(this.memory.buffer, ptr, len);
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

  text(ptr, len) {
    return new TextDecoder().decode(this.bytes(ptr, len));
  }

  output() {
    return this.text(this.exports.sake_output(), this.exports.sake_output_len());
  }

  async load(wasmPath) {
    const started = process.hrtime.bigint();
    const bytes = fs.readFileSync(wasmPath);
    const read = process.hrtime.bigint();
    const module = await WebAssembly.compile(bytes);
    const compiled = process.hrtime.bigint();
    const instance = await WebAssembly.instantiate(module, { sake: this.imports() });
    const instantiated = process.hrtime.bigint();
    this.exports = instance.exports;
    this.memory = instance.exports.memory;
    // 名前 (WTF-8 の Buffer) の大文字と小文字の違いを除いた形 (crates/sake/src/host/mod.rs の fold_name と同じ):
    // UTF-16 の各単位を Windows 実機の大文字の表 (sake_fold_unit) で写した文字列 (JavaScript の文字列は対になって
    // いないサロゲートも持てる)。
    const foldUnit = instance.exports.sake_fold_unit;
    this.fold = (name) => {
      let folded = "";
      for (const unit of wtf8Units(name)) folded += String.fromCharCode(foldUnit(unit));
      return folded;
    };
    this.narrow = this.makeNarrowSide();
    this.sides = [this.narrow];
    this.useSide(this.narrow);
    const ready = process.hrtime.bigint();
    this.loadNanos = ready - started;
    this.loadReadNanos = read - started;
    this.loadCompileNanos = compiled - read;
    this.loadInstanceNanos = instantiated - compiled;
    this.loadAdaptersNanos = ready - instantiated;
  }

  // ブロックの import は受け口の module (crates/sake-wasm/src/adapter.rs) の export。受け口は
  // sake_node.wasm の export を直に呼ぶので、演算と 1・2・4 バイトのメモリのアクセスは
  // JavaScript を通らない。それ以外の長さの読み書きだけが load_block・store_block に来る。
  makeNarrowSide() {
    const exports = this.exports;
    const state = new WebAssembly.Memory({ initial: 1 });
    const block = (load) => (addr, len) => {
      const scratch = new Uint8Array(state.buffer, SCRATCH, SCRATCH_LEN);
      if (len > SCRATCH_LEN) return -1;
      if (!load) this.bytes(exports.sake_jit_scratch(), len).set(scratch.subarray(0, len));
      const running = new Int32Array(state.buffer, RUNNING, 1)[0];
      const status = exports.sake_jit_memory(load ? 1 : 0, addr, len, running);
      if (load && status === 0) scratch.set(this.bytes(exports.sake_jit_scratch(), len));
      return status;
    };
    const len = exports.sake_jit_adapter();
    const adapter = new WebAssembly.Module(this.bytes(exports.sake_output(), len));
    const chainLen = exports.sake_jit_chain();
    const chain = new WebAssembly.Module(this.bytes(exports.sake_output(), chainLen));
    return this.makeSide(state, adapter, chain, { load_block: block(true), store_block: block(false) }, 1);
  }

  // 番地の幅ごとの一組。`adapter` は受け口の module、`chain` はつなぎの module、`blocks` は受け口が env から import する関数、
  // `tagWords` は欄の印の 4 バイトの語の数 (32 ビットなら 1、64 ビットなら 2)。
  makeSide(state, adapterModule, chainModule, blocks, tagWords) {
    const guest = this.memory;
    const links = new WebAssembly.Table({ element: "anyfunc", initial: LINK_SLOTS, maximum: LINK_SLOTS });
    const adapter = new WebAssembly.Instance(adapterModule, {
      // 受け口の sake.jit_* は sake_node.wasm の export の sake_jit_* (演算ごとの口、jit_load・jit_store・jit_high)。
      sake: Object.fromEntries(Object.entries(this.exports).filter(([name]) => name.startsWith("sake_jit_")).map(([name, f]) => [name.slice("sake_".length), f])),
      env: { state, guest, ...blocks },
    });
    // つなぎの表を import するのはつなぎの module (crates/sake-wasm/src/chain.rs) だけ。ブロックはその
    // chain を import する (表を import する Instance が多いと、V8 の Instance と Table.set が重くなる)。
    const chain = new WebAssembly.Instance(chainModule, { env: { state, guest, links, blocks: this.blockTable } });
    // 速い経路 (crates/sake-wasm/src/fast.rs): ブロックは sake_node.wasm の記憶を env.guest として import し、
    // その中の表と領域を直に読み書きする。
    const imports = { env: { state, guest, chain: chain.exports.chain, flags: chain.exports.flags, ...adapter.exports } };
    return { imports, links, linked: new Set(), call: chain.exports.call, warm: chain.exports.warm, tagWords, tags: new Int32Array(state.buffer, LINK_TAGS, LINK_SLOTS * tagWords) };
  }

  // 次からのブロックの読み込み・呼び出し・つなぎに `side` を使う。
  useSide(side) {
    this.side = side;
    this.callers.set(0, side.call);
  }

  // ブロックの番号 `index` を返す: 表から外し、まとめた module の最後の関数なら全体のバイト数を引き、番号を使い直す。
  release(index) {
    if (this.blocks[index] === undefined) return;
    this.blocks[index] = undefined;
    const batch = this.blockBatches[index];
    this.blockBatches[index] = undefined;
    this.blockTable.set(index, null);
    batch.live--;
    if (batch.live === 0) this.liveBytes -= batch.bytes;
    this.freeBlocks.push(index);
  }

  imports() {
    return {
      host_open: (ptr, len, how, out) => this.open(this.names(ptr, len), how, out),
      host_change: (ptr, len, change) => this.change(this.names(ptr, len), change),
      host_relocate: (fromPtr, fromLen, toPtr, toLen, how) => this.relocate(this.names(fromPtr, fromLen), this.names(toPtr, toLen), how),
      host_hard_link: (ptr, len, namePtr, nameLen) => this.hardLink(this.names(ptr, len), this.names(namePtr, nameLen)),
      host_identify: (ptr, len, out) => this.identify(this.names(ptr, len), out),
      host_list: (ptr, len, out, cap) => this.list(len === 0 ? [] : this.names(ptr, len), out, cap),
      host_close: (token) => {
        const fd = this.files.get(token);
        if (fd !== undefined) fs.closeSync(fd);
        this.files.delete(token);
      },
      host_read: (token, offset, len, out) => {
        const fd = this.files.get(token);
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
        const fd = this.files.get(token);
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
        const fd = this.files.get(token);
        if (fd === undefined) return NOT_FOUND;
        try {
          fs.ftruncateSync(fd, Number(len));
          return 0;
        } catch (error) {
          return storageError(error);
        }
      },
      host_now: () => process.hrtime.bigint() - this.start,
      // 壁時計: 1601 年 1 月 1 日 0 時 (UTC) からの 100 ナノ秒と、UTC から地方時を引いた分。
      host_random: (ptr, len) => {
        try {
          crypto.randomFillSync(this.bytes(ptr, len));
          return 0;
        } catch {
          return 1;
        }
      },
      host_wall_utc: () => BigInt(Date.now()) * 10000n + 116444736000000000n,
      host_wall_bias: () => new Date().getTimezoneOffset(),
      host_sleep_until: (nanos) => {
        const wait = nanos - (process.hrtime.bigint() - this.start);
        if (wait > 0n) Atomics.wait(this.sleeper, 0, 0, Number(wait / 1_000_000n) + 1);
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
      jit_instantiate: (ptr, len, out, count) => {
        const started = process.hrtime.bigint();
        try {
          // まとめた module (crates/sake-wasm/src/batch.rs) を一度だけ読み込み、関数 (ブロック) ごとに番号を返す。
          // Module は同期でバイト列を取り込む。戻るまで Rust は進まないので、手前での複製は不要
          // (custom section を足した写しを渡す)。
          const bytes = this.bytes(ptr, len);
          const module = new WebAssembly.Module(this.fresh(bytes));
          const compiled = this.profile ? process.hrtime.bigint() : started;
          if (this.profile) this.blockCompileNanos += compiled - started;
          const instance = new WebAssembly.Instance(module, this.side.imports);
          const instanced = process.hrtime.bigint();
          if (this.profile) this.blockInstanceNanos += instanced - compiled;
          this.moduleCount++;
          // export の順はまとめた関数の順 (batch.rs の export_name)。
          const runs = Object.values(instance.exports);
          if (runs.length !== count) return -1;
          // まとめた module は、関数が一つでも残っていれば V8 が全体を持つ。最後の関数が返されるまで全体を数える。
          const batch = { bytes: len, live: runs.length };
          this.liveBytes += len;
          this.peakBytes = Math.max(this.peakBytes, this.liveBytes);
          const indices = new Int32Array(this.memory.buffer, out, count);
          runs.forEach((run, at) => {
            // 返された番号を使い直す (返された関数への参照は jit_release が消してある)。
            const index = this.freeBlocks.length > 0 ? this.freeBlocks.pop() : this.blocks.length;
            this.blocks[index] = run;
            if (index >= this.blockTable.length) this.blockTable.grow(index + 1 - this.blockTable.length);
            this.blockTable.set(index, run);
            this.blockBatches[index] = batch;
            indices[at] = index;
          });
          // 初回呼び出し: V8 は関数を初めて呼ぶときにコンパイルする (Module・Instance の時間には出ない)。つなぎの
          // module の warm (crates/sake-wasm/src/chain.rs) が、ブロックが入口で何もせずに返る形 (32 ビットなら TF だけを立てて Interpret、
          // 64 ビットなら実行量 0 で Short) で一度呼ぶ。その遅延コンパイルをここで起こして読み込みの時間に数え、最初の呼び出しやつなぎの
          // 呼び出しの中に紛れさせない。数えるのは warm がそう返ったと答えた関数だけ。答えなかった関数が
          // あれば (ブロックが命令を実行した)、置いた関数を全て返して失敗にする。
          const warming = process.hrtime.bigint();
          let warmed = 0;
          for (const index of indices) if (this.side.warm(index) === 1) warmed++;
          this.firstCallNanos += process.hrtime.bigint() - warming;
          this.firstCalls += warmed;
          if (warmed !== count) {
            for (const index of indices) this.release(index);
            return -1;
          }
          return 0;
        } catch {
          return -1;
        } finally {
          this.instantiateNanos += process.hrtime.bigint() - started;
        }
      },
      jit_release: (index) => this.release(index),
      jit_link: (index, slot, low, high) => {
        const block = this.blocks[index];
        if (block === undefined || slot >= LINK_SLOTS) return -1;
        const started = this.profile ? process.hrtime.bigint() : 0n;
        const { links, tags, tagWords } = this.side;
        links.set(slot, block);
        tags[slot * tagWords] = low;
        if (tagWords === 2) tags[slot * 2 + 1] = high;
        this.side.linked.add(slot);
        this.linkWrites++;
        if (this.profile) this.linkNanos += process.hrtime.bigint() - started;
        return 0;
      },
      jit_unlink: () => {
        const started = this.profile ? process.hrtime.bigint() : 0n;
        const { links, linked } = this.side;
        for (const slot of linked) links.set(slot, null);
        this.linkWrites += linked.size;
        linked.clear();
        if (this.profile) this.linkNanos += process.hrtime.bigint() - started;
      },
      jit_unlink_slot: (slot) => {
        const started = this.profile ? process.hrtime.bigint() : 0n;
        const { links, linked } = this.side;
        links.set(slot, null);
        linked.delete(slot);
        this.linkWrites++;
        if (this.profile) this.linkNanos += process.hrtime.bigint() - started;
      },
      jit_narrow: () => this.useSide(this.narrow),
      jit_use: (id) => this.useSide(this.sides[id]),
      jit_drop: (id) => {
        this.sides[id] = undefined;
      },
      jit_wide: (adapterPtr, adapterLen, chainPtr, chainLen) => {
        try {
          const [adapter, chain] = [[adapterPtr, adapterLen], [chainPtr, chainLen]].map(([ptr, len]) => new WebAssembly.Module(this.bytes(ptr, len)));
          const side = this.makeSide(new WebAssembly.Memory({ initial: 1 }), adapter, chain, {}, 2);
          this.useSide(side);
          return this.sides.push(side) - 1;
        } catch {
          return -1;
        }
      },
      // 中継ぎの module の export (Wasm から Wasm へ呼ぶ。JavaScript を通らない)。
      jit_call: this.trampoline.exports.jit_call,
    };
  }

  // 開き方の番号: 1 読む、2 書く、4 切り詰める、8 無ければ作る、16 新しく作る (host.rs の how_bits)。
  open(parts, how, out) {
    try {
      const last = parts.pop();
      if (last === undefined || last.length === 0) return IS_DIRECTORY;
      let dir = this.root;
      for (const part of parts) {
        const found = find(dir, part, this.fold);
        if (found === null || !fs.statSync(found).isDirectory()) return PATH_NOT_FOUND;
        dir = found;
      }
      const found = find(dir, last, this.fold);
      const existed = found !== null;
      const target = found ?? join(dir, last);
      if (existed && fs.statSync(target).isDirectory()) return IS_DIRECTORY;
      const create = how & 8 ? "missing" : how & 16 ? "new" : "never";
      if (!existed && create === "never") return NOT_FOUND;
      if (existed && create === "new") return ALREADY_EXISTS;
      const read = (how & 1) !== 0 || (how & 2) === 0;
      const write = (how & 2) !== 0 || (how & 4) !== 0 || !existed;
      let flags = read && write ? fs.constants.O_RDWR : write ? fs.constants.O_WRONLY : fs.constants.O_RDONLY;
      if (!existed) flags |= fs.constants.O_CREAT;
      if (how & 4) flags |= fs.constants.O_TRUNC;
      const fd = fs.openSync(target, flags);
      const token = this.nextToken++;
      this.files.set(token, fd);
      const view = new DataView(this.memory.buffer, out, 18);
      view.setBigUint64(0, token, true);
      view.setUint8(8, existed ? 1 : 0);
      const stat = fs.fstatSync(fd);
      view.setBigUint64(9, BigInt(stat.size), true);
      view.setUint8(17, stat.nlink > 1 ? 1 : 0);
      return 0;
    } catch (error) {
      return storageError(error);
    }
  }

  // 変更の番号: 0 ディレクトリを作る、1 ディレクトリを消す、2 ファイルを消す (host.rs の change_number)。
  change(parts, change) {
    try {
      const last = parts.pop();
      if (last === undefined || last.length === 0) return ACCESS_DENIED;
      let dir = this.root;
      for (const part of parts) {
        const found = find(dir, part, this.fold);
        if (found === null && change === 3) {
          dir = join(dir, part);
          fs.mkdirSync(dir);
          continue;
        }
        if (found === null || !fs.statSync(found).isDirectory()) return PATH_NOT_FOUND;
        dir = found;
      }
      const found = find(dir, last, this.fold);
      if (change === 0 || change === 3) {
        if (found !== null) return ALREADY_EXISTS;
        fs.mkdirSync(join(dir, last));
        return 0;
      }
      if (found === null) return NOT_FOUND;
      const directory = fs.statSync(found).isDirectory();
      if (change === 1) {
        if (!directory) return NOT_DIRECTORY;
        fs.rmdirSync(found);
        return 0;
      }
      if (directory) return IS_DIRECTORY;
      fs.unlinkSync(found);
      return 0;
    } catch (error) {
      return storageError(error);
    }
  }

  // 道筋の部分 `parts` の置かれる所: 途中のディレクトリをたどった { dir, last, found } (found は無ければ null)、
  // 名前が無ければ ACCESS_DENIED、途中が無ければ PATH_NOT_FOUND の番号。
  place(parts) {
    const last = parts[parts.length - 1];
    if (last === undefined || last.length === 0) return ACCESS_DENIED;
    let dir = this.root;
    for (const part of parts.slice(0, -1)) {
      const found = find(dir, part, this.fold);
      if (found === null || !fs.statSync(found).isDirectory()) return PATH_NOT_FOUND;
      dir = found;
    }
    return { dir, last, found: find(dir, last, this.fold) };
  }

  // Namespace::link の契約と同じ順で確かめる。
  hardLink(existingParts, nameParts) {
    try {
      if (existingParts[existingParts.length - 1]?.length === 0 || nameParts[nameParts.length - 1]?.length === 0) return ACCESS_DENIED;
      const existing = this.place(existingParts);
      if (typeof existing === "number") return existing;
      if (existing.found === null) return NOT_FOUND;
      if (fs.statSync(existing.found).isDirectory()) return IS_DIRECTORY;
      const name = this.place(nameParts);
      if (typeof name === "number") return name;
      if (name.found !== null) return ALREADY_EXISTS;
      fs.linkSync(existing.found, join(name.dir, name.last));
      return 0;
    } catch (error) {
      return storageError(error);
    }
  }

  // `out` に番号 (8 バイト) と名前の数 (4 バイト) を書く。ディレクトリは名前の数 0。0 か失敗の番号を返す。
  identify(parts, out) {
    try {
      const at = this.place(parts);
      if (typeof at === "number") return at;
      if (at.found === null) return NOT_FOUND;
      const stat = fs.statSync(at.found, { bigint: true });
      const view = new DataView(this.memory.buffer, out, 12);
      view.setBigUint64(0, BigInt.asUintN(64, stat.ino), true);
      view.setUint32(8, stat.isDirectory() ? 0 : Number(stat.nlink), true);
      return 0;
    } catch (error) {
      return storageError(error);
    }
  }

  // 二つの名前が同じ中身を指すか。
  sameFile(left, right) {
    const [a, b] = [left, right].map((path) => fs.statSync(path, { bigint: true }));
    return a.dev === b.dev && a.ino === b.ino;
  }

  // 移し方の番号: 1 写す (無ければ移す)、2 先に在るファイルを置き換える、4 中身を 0 にして写す (host.rs の relocation_bits)。確かめる順と
  // 失敗は Namespace::relocate の契約と同じ。`to` のファイルの長さ (ディレクトリは 0) か、負の失敗の番号を返す。
  relocate(fromParts, toParts, how) {
    try {
      const copy = (how & 1) !== 0;
      const replace = (how & 2) !== 0;
      const reserve = (how & 4) !== 0;
      if (fromParts[fromParts.length - 1]?.length === 0 || toParts[toParts.length - 1]?.length === 0) return -BigInt(ACCESS_DENIED);
      const from = this.place(fromParts);
      if (typeof from === "number") return -BigInt(from);
      if (from.found === null) return -BigInt(NOT_FOUND);
      const directory = fs.statSync(from.found).isDirectory();
      if (directory && copy) return -BigInt(IS_DIRECTORY);
      const to = this.place(toParts);
      if (typeof to === "number") return -BigInt(to);
      const length = (target) => {
        const stat = fs.statSync(target);
        return stat.isDirectory() ? 0n : BigInt(stat.size);
      };
      const folded = (parts) => parts.map((part) => this.fold(part));
      const [foldedFrom, foldedTo] = [folded(fromParts), folded(toParts)];
      const same = foldedFrom.length === foldedTo.length && foldedFrom.every((part, at) => part === foldedTo[at]);
      if (same) {
        if (!copy) {
          const respelled = join(from.dir, to.last);
          fs.renameSync(from.found, respelled);
          return length(respelled);
        }
        return replace ? length(from.found) : -BigInt(ALREADY_EXISTS);
      }
      const targetDirectory = to.found !== null && fs.statSync(to.found).isDirectory();
      // 同じ中身の違う名前 (ハードリンク): 移すと元の名前だけが消え、写すのは同じ名前へ写すのと同じ (guest/hardlink.golden)。
      // rename は何もせず、copyFile は中身を切り詰めるので、ここで扱う。
      if (to.found !== null && !directory && !targetDirectory && this.sameFile(from.found, to.found)) {
        if (!copy) {
          fs.unlinkSync(from.found);
          return length(to.found);
        }
        return replace ? length(from.found) : -BigInt(ALREADY_EXISTS);
      }
      if (directory && foldedTo.length > foldedFrom.length && foldedFrom.every((part, at) => part === foldedTo[at])) return -BigInt(ACCESS_DENIED);
      if (targetDirectory) return -BigInt(replace || copy ? IS_DIRECTORY : ALREADY_EXISTS);
      if (to.found !== null && !replace) return -BigInt(ALREADY_EXISTS);
      const target = to.found ?? join(to.dir, to.last);
      if (reserve) {
        // 在る写し先は同じファイルのまま (開いている識別を保つ) 長さだけを作り直す。
        const size = fs.statSync(from.found).size;
        const file = fs.openSync(target, "w");
        fs.ftruncateSync(file, size);
        fs.closeSync(file);
      } else if (copy) {
        fs.copyFileSync(from.found, target);
      } else {
        // ディレクトリでファイルを置き換える (MoveFileExA の REPLACE_EXISTING)。OS の rename はしないので先に消す。
        if (directory && to.found !== null) fs.unlinkSync(to.found);
        fs.renameSync(from.found, target);
      }
      return length(target);
    } catch (error) {
      return -BigInt(storageError(error));
    }
  }

  // ディレクトリの中を並べ、各々を (名前の UTF-8 の長さ u32、名前、種類 u8 (0 ファイル、1 ディレクトリ)、長さ u64) で
  // 書く (host.rs の parse_listing)。書く長さを返し、`cap` を超えれば書かない。失敗は負の失敗の番号。
  list(parts, out, cap) {
    try {
      let dir = this.root;
      for (const [at, part] of parts.entries()) {
        const found = find(dir, part, this.fold);
        if (found === null) return -BigInt(at === parts.length - 1 ? NOT_FOUND : PATH_NOT_FOUND);
        if (!fs.statSync(found).isDirectory()) return -BigInt(at === parts.length - 1 ? NOT_DIRECTORY : PATH_NOT_FOUND);
        dir = found;
      }
      const chunks = [];
      for (const name of fs.readdirSync(dir, { encoding: "buffer" })) {
        const stat = fs.statSync(join(dir, name));
        const encoded = name;
        const entry = Buffer.alloc(4 + encoded.length + 9);
        entry.writeUInt32LE(encoded.length, 0);
        encoded.copy(entry, 4);
        entry.writeUInt8(stat.isDirectory() ? 1 : 0, 4 + encoded.length);
        entry.writeBigUInt64LE(stat.isDirectory() ? 0n : BigInt(stat.size), 5 + encoded.length);
        chunks.push(entry);
      }
      const all = Buffer.concat(chunks);
      if (all.length <= cap) this.bytes(out, all.length).set(all);
      return BigInt(all.length);
    } catch (error) {
      return -BigInt(storageError(error));
    }
  }

  // 関数が置かれたままのつなぎの表の欄の数 (実行が終わった後は 0: 終わった実行の翻訳へは届かない)。
  linkedSlots() {
    let count = 0;
    for (let slot = 0; slot < LINK_SLOTS; slot++) if (this.side.links.get(slot) !== null) count++;
    return count;
  }

  // 返されていない (JavaScript が参照を持つ) 翻訳した module の数。
  liveBlocks() {
    return this.blocks.filter((block) => block !== undefined).length;
  }

  // 実行ファイル `exe` を実行する。`translate` なら翻訳したブロックを V8 で動かす (`baseline` なら最適化の段へ
  // 上げず、全てのブロックを baseline で訳す。演算の import と受け口を試すため)。
  // `codepage` は ANSI コードページの番号 (932 か 1252)。
  // `bench` なら、ゲストの標準出力の BENCH-WAIT の行に答えてクリックする (sake::host::bench)。
  // `record` なら、プロファイラーの記録 ("sake-prof 2" の形の文字列) を結果の `record` に返す。`every` は
  // ゲストの呼び出しの連なりの標本の間隔 (命令の数。0n なら取らない)。`args` (`モジュール!名前` を `,` で
  // 区切った型) に合う API は、一つにつき `argsLimit` 回まで引数と戻り値も記録する。
  run(exe, { translate = true, baseline = false, stepLimit = 1_000_000_000n, speakers = "virtual", codepage = 932, bench = false, record = false, every = 10_000n, args = "", argsLimit = 16 } = {}) {
    if (record) {
      const patterns = new TextEncoder().encode(args);
      this.bytes(this.exports.sake_capture(patterns.length, argsLimit), patterns.length).set(patterns);
    }
    const flags = [translate ? (baseline ? 2 : 1) : 0, stepLimit, speakers === "none" ? 1 : 0, bench ? 1 : 0];
    const result = this.measure(exe, () => (record ? this.exports.sake_run_profiled(...flags, every, codepage) : this.exports.sake_run(...flags, codepage)));
    if (record) {
      this.exports.sake_profile();
      result.record = this.output();
    }
    return result;
  }

  // 実行ファイル `exe` を `at` 個の命令まで実行し、そこの実行の全体の保存 (Buffer) を返す。指定は run と同じ。保存する前に終われば投げる。
  save(exe, at, { translate = true, stepLimit = 1_000_000_000n, speakers = "virtual", codepage = 932 } = {}) {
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

  // Mac の実行ファイル `exe` (静的リンクの x86-64) を、`args` (実行ファイルの道から始まる引数の文字列) で実行する。
  // `translate` なら翻訳したブロックを V8 で動かす (`eager` なら、初めて実行するときから全てを訳す)。
  runMac(exe, args, options = {}) {
    return this.command(this.exports.sake_run_mac, exe, args, options);
  }

  // Linux の実行ファイル `exe` (静的リンクの i386 か Arm64) を、runMac と同じ引数と、標準入力 `input` で実行する。
  runLinux(exe, args, { input = new Uint8Array(0), ...options } = {}) {
    this.bytes(this.exports.sake_standard_input(input.length), input.length).set(input);
    return this.command(this.exports.sake_run_linux, exe, args, options);
  }

  // 実行ファイル `exe` (名前 `name`) を、体験版の場面の台本 `program` (crates/sake-trials の書くテキスト) に従って、仮想の
  // 時計で動かし、台本の報告を結果の `report` に返す。`libraries` と `fonts` は、同じディレクトリの DLL と機械のフォントの [名前, 中身] の並び。
  // 台本か指定が使えなければ、その理由を投げる。画面の絵は返さない。
  runScenes(exe, { name, codepage, screen, program, libraries, fonts, stepLimit = (1n << 63n) - 1n }) {
    for (const [font, files] of [[0, libraries], [1, fonts]]) {
      for (const [file, contents] of files) {
        const label = Buffer.from(file);
        const at = this.exports.sake_beside(font, label.length, contents.length);
        this.bytes(at, label.length).set(label);
        this.bytes(at + label.length, contents.length).set(contents);
      }
    }
    const words = Buffer.from([name, String(codepage), screen, program].join("\0"));
    this.bytes(this.exports.sake_arguments(words.length), words.length).set(words);
    this.bytes(this.exports.sake_input(exe.length), exe.length).set(exe);
    this.resetRunMetrics();
    const status = this.exports.sake_run_scenes(stepLimit) >>> 0;
    const report = this.output();
    if (status !== 0) throw new Error(report);
    return { report };
  }

  // 引数を置いて、コマンドの入口 `start` を呼ぶ。
  command(start, exe, args, { translate = true, eager = false, stepLimit = 1_000_000_000n }) {
    const words = Buffer.from(args.join("\0"));
    this.bytes(this.exports.sake_arguments(words.length), words.length).set(words);
    return this.measure(exe, () => start(translate ? (eager ? 2 : 1) : 0, stepLimit));
  }

  // 実行ファイル `exe` を入力の領域に置いて `start` を呼び、報告と測った値を返す。
  measure(exe, start) {
    this.bytes(this.exports.sake_input(exe.length), exe.length).set(exe);
    this.peakBytes = this.liveBytes;
    this.resetRunMetrics();
    const started = process.hrtime.bigint();
    const code = start();
    const runNanos = process.hrtime.bigint() - started;
    const report = Object.fromEntries(this.output().trim().split("\n").map((line) => {
      const space = line.indexOf(" ");
      return [line.slice(0, space), line.slice(space + 1)];
    }));
    return {
      code: code >>> 0, report,
      counts: { memory: Number(report.memory_calls ?? 0), helper: Number(report.helper_calls ?? 0), call: Number(report.block_calls ?? 0) },
      runNanos, engineBytes: this.peakBytes, memoryBytes: this.memory.buffer.byteLength,
      loadNanos: this.loadNanos, loadReadNanos: this.loadReadNanos, loadCompileNanos: this.loadCompileNanos,
      loadInstanceNanos: this.loadInstanceNanos, loadAdaptersNanos: this.loadAdaptersNanos,
      instantiateNanos: this.instantiateNanos, firstCallNanos: this.firstCallNanos, firstCalls: this.firstCalls, blockCompileNanos: this.blockCompileNanos, blockInstanceNanos: this.blockInstanceNanos,
      linkNanos: this.linkNanos, moduleCount: this.moduleCount, linkWrites: this.linkWrites, detailedProfile: this.profile,
    };
  }
}
