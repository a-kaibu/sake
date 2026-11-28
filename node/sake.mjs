// sake の Node (V8) のホスト。sake_node.wasm (crates/sake-node) を読み込み、その import
// (記憶域・時計・コンソール・ブロックの読み込みと呼び出し) を Node の機能で与える。
//
// 記憶域はディレクトリ `root` の中だけ。名前は大文字と小文字を区別せずに探す
// (crates/sake/src/host/native.rs と同じ振る舞い)。要求は受けた時点で終わる。
//
// 翻訳したブロックは V8 が `WebAssembly.Instance` にする。ブロックのメモリと演算の import は
// sake_node.wasm の関数を呼び返す。状態の記憶 (abi.rs の STATE_LEN バイト) はブロックごとの
// 記憶へ、呼ぶ前に写し、返った後に写し戻す。

import fs from "node:fs";
import path from "node:path";

const STATE_LEN = 96;
const SCRATCH = 64;
const SCRATCH_LEN = 32;
const ARGS_LEN = 8;

// StorageError::code と同じ番号。
const NOT_FOUND = 1;
const PATH_NOT_FOUND = 2;
const ACCESS_DENIED = 3;
const IS_DIRECTORY = 4;
const ALREADY_EXISTS = 5;
const FAILED = 6;

const KNOWN_ERRORS = { ENOENT: NOT_FOUND, EACCES: ACCESS_DENIED, EPERM: ACCESS_DENIED, EEXIST: ALREADY_EXISTS, EISDIR: IS_DIRECTORY, ENOTDIR: PATH_NOT_FOUND };

function storageError(error) {
  return KNOWN_ERRORS[error?.code] ?? FAILED;
}

// `dir` の中で、大文字と小文字の違いを除いて `name` に一致する名前。
function find(dir, name) {
  const exact = path.join(dir, name);
  try {
    fs.lstatSync(exact);
    return exact;
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
  }
  const lower = name.toLowerCase();
  for (const entry of fs.readdirSync(dir)) {
    if (entry.toLowerCase() === lower) return path.join(dir, entry);
  }
  return null;
}

export class Sake {
  // `quiet` なら、ゲストのコンソールへの出力を捨てる (性能のゲートで測るとき)。
  constructor(root, { quiet = false } = {}) {
    this.root = root;
    this.quiet = quiet;
    this.start = process.hrtime.bigint();
    this.files = new Map();
    this.nextToken = 1n;
    this.blocks = [];
    this.sleeper = new Int32Array(new SharedArrayBuffer(4));
    this.stateMemory = new WebAssembly.Memory({ initial: 1 });
    this.instantiateNanos = 0n;
    // ブロックから sake_node.wasm への呼び返しと、ブロックの呼び出しの数。
    this.counts = { memory: 0, helper: 0, call: 0 };
  }

  bytes(ptr, len) {
    return new Uint8Array(this.memory.buffer, ptr, len);
  }

  text(ptr, len) {
    return new TextDecoder().decode(this.bytes(ptr, len));
  }

  output() {
    return this.text(this.exports.sake_output(), this.exports.sake_output_len());
  }

  async load(wasmPath) {
    const started = process.hrtime.bigint();
    const module = await WebAssembly.compile(fs.readFileSync(wasmPath));
    const instance = await WebAssembly.instantiate(module, { sake: this.imports() });
    this.exports = instance.exports;
    this.memory = instance.exports.memory;
    this.blockImports = this.makeBlockImports();
    this.loadNanos = process.hrtime.bigint() - started;
  }

  makeBlockImports() {
    const env = { state: this.stateMemory };
    const exports = this.exports;
    const count = exports.sake_jit_imports();
    for (let index = 0; index < count; index++) {
      const arity = exports.sake_jit_import(index);
      const name = this.output();
      const params = arity & 0xff;
      const results = arity >> 8;
      if (name === "load" || name === "store") {
        const load = name === "load";
        env[name] = (addr, len) => {
          this.counts.memory++;
          const state = new Uint8Array(this.stateMemory.buffer, SCRATCH, SCRATCH_LEN);
          if (!load) this.bytes(exports.sake_jit_scratch(), len).set(state.subarray(0, len));
          const status = exports.sake_jit_memory(load ? 1 : 0, addr, len);
          if (load && status === 0) state.set(this.bytes(exports.sake_jit_scratch(), len));
          if (status < 0) throw new Error(`${name} の呼び返しが拒まれた`);
          return status;
        };
        continue;
      }
      if (params > ARGS_LEN || results > ARGS_LEN) throw new Error(`${name}: 引数か結果が多すぎる`);
      env[name] = (...args) => {
        this.counts.helper++;
        const slots = new Int32Array(this.memory.buffer, exports.sake_jit_args(), ARGS_LEN);
        for (let at = 0; at < params; at++) slots[at] = args[at];
        if (exports.sake_jit_helper(index) !== 0) throw new Error(`${name} の呼び出しが約束に合わない`);
        const out = new Int32Array(this.memory.buffer, exports.sake_jit_args(), ARGS_LEN);
        return results === 1 ? out[0] : Array.from(out.subarray(0, results));
      };
    }
    return { env };
  }

  imports() {
    return {
      host_open: (ptr, len, how, out) => this.open(this.text(ptr, len).split("\0"), how, out),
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
      host_now: () => process.hrtime.bigint() - this.start,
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
      jit_instantiate: (ptr, len) => {
        const started = process.hrtime.bigint();
        try {
          const module = new WebAssembly.Module(this.bytes(ptr, len).slice());
          this.blocks.push(new WebAssembly.Instance(module, this.blockImports));
          return this.blocks.length - 1;
        } catch {
          return -1;
        } finally {
          this.instantiateNanos += process.hrtime.bigint() - started;
        }
      },
      jit_call: (index, statePtr, budget) => {
        const block = this.blocks[index];
        if (block === undefined) return -1;
        this.counts.call++;
        const state = new Uint8Array(this.stateMemory.buffer, 0, STATE_LEN);
        state.set(this.bytes(statePtr, STATE_LEN));
        const code = block.exports.run(budget);
        this.bytes(statePtr, STATE_LEN).set(new Uint8Array(this.stateMemory.buffer, 0, STATE_LEN));
        return code;
      },
    };
  }

  // 開き方の番号: 1 読む、2 書く、4 切り詰める、8 無ければ作る、16 新しく作る (host.rs の how_bits)。
  open(parts, how, out) {
    try {
      const last = parts.pop();
      if (last === undefined || last === "") return IS_DIRECTORY;
      let dir = this.root;
      for (const part of parts) {
        const found = find(dir, part);
        if (found === null || !fs.statSync(found).isDirectory()) return PATH_NOT_FOUND;
        dir = found;
      }
      const found = find(dir, last);
      const existed = found !== null;
      const target = found ?? path.join(dir, last);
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
      const view = new DataView(this.memory.buffer, out, 9);
      view.setBigUint64(0, token, true);
      view.setUint8(8, existed ? 1 : 0);
      return 0;
    } catch (error) {
      return storageError(error);
    }
  }

  // 実行ファイル `exe` を実行する。`translate` なら翻訳したブロックを V8 で動かす。
  run(exe, { translate = true, stepLimit = 1_000_000_000n } = {}) {
    this.bytes(this.exports.sake_input(exe.length), exe.length).set(exe);
    const started = process.hrtime.bigint();
    const code = this.exports.sake_run(translate ? 1 : 0, stepLimit);
    const runNanos = process.hrtime.bigint() - started;
    const report = Object.fromEntries(this.output().trim().split("\n").map((line) => {
      const space = line.indexOf(" ");
      return [line.slice(0, space), line.slice(space + 1)];
    }));
    return { code: code >>> 0, report, counts: { ...this.counts }, runNanos, loadNanos: this.loadNanos, instantiateNanos: this.instantiateNanos, memoryBytes: this.memory.buffer.byteLength };
  }
}
