// sake_node.wasm の呼び口。ホストごとに記憶域・乱数・コンソールを imports() に足す。
import { Jit } from "./jit.mjs";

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

// UTC から地方時を引いた分を返す関数。getTimezoneOffset は遅く、システムコールのたびに呼ばれるので、同じ 15 分の間は
// 前の値を返す (時刻帯のずれと夏時間の切り替えは、UTC の 15 分の区切りでだけ変わる)。
function timezoneBias() {
  let quarter;
  let bias;
  return () => {
    const now = Math.floor(Date.now() / 900000);
    if (now !== quarter) [quarter, bias] = [now, new Date().getTimezoneOffset()];
    return bias;
  };
}

export class Execution extends Jit {
  constructor(now, profile = false) {
    super(now, profile);
    this.start = now();
    // Linux のコマンドに貸しているファイルの中身 (番号はこの並びの位置)。
    this.lent = [];
  }

  imports() {
    return {
      ...super.imports(),
      host_now: () => this.now() - this.start,
      // 壁時計: 1601 年 1 月 1 日 0 時 (UTC) からの 100 ナノ秒と、UTC から地方時を引いた分。
      host_wall_utc: () => BigInt(Date.now()) * 10000n + 116444736000000000n,
      host_wall_bias: timezoneBias(),
      // 貸したファイル `key` を `offset` から読む。読んだバイト数、読めなければ -1。
      host_lent_read: (key, offset, out, len) => {
        try {
          const source = this.lent[Number(key)];
          const view = this.bytes(out, len);
          let done = 0;
          while (done < len) {
            const got = source.read(Number(offset) + done, view.subarray(done));
            if (got === 0) break;
            done += got;
          }
          return done;
        } catch {
          return -1;
        }
      },
      host_sleep_until: (nanos) => {
        const wait = nanos - (this.now() - this.start);
        if (wait <= 0n) return;
        if (typeof SharedArrayBuffer === "undefined") throw new Error("待機には COOP と COEP によるオリジン間分離が要る");
        this.sleeper ??= new Int32Array(new SharedArrayBuffer(4));
        Atomics.wait(this.sleeper, 0, 0, Number(wait / 1_000_000n) + 1);
      },
    };
  }

  text(ptr, len) {
    return new TextDecoder().decode(this.bytes(ptr, len));
  }

  output() {
    return this.text(this.exports.sake_output(), this.exports.sake_output_len());
  }

  // 読み込んだ module に、この実行専用の記憶とブロックの表をつなぐ。
  async attach(module, started = this.now(), read = started) {
    const compiled = this.now();
    const instance = await WebAssembly.instantiate(module, { sake: this.imports() });
    const instantiated = this.now();
    this.exports = instance.exports;
    this.memory = instance.exports.memory;
    // 名前 (WTF-8 のバイト列) の大文字と小文字の違いを除いた形 (crates/sake-host/src/lib.rs の fold_name と同じ):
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
    const ready = this.now();
    this.loadNanos = ready - started;
    this.loadReadNanos = read - started;
    this.loadCompileNanos = compiled - read;
    this.loadInstanceNanos = instantiated - compiled;
    this.loadAdaptersNanos = ready - instantiated;
  }

  // 実行ファイル `exe` を実行する。`translate` なら翻訳したブロックを V8 で動かす (`baseline` なら最適化の段へ
  // 上げず、全てのブロックを baseline で訳す。演算の import と受け口を試すため)。
  // `codepage` は ANSI コードページの番号 (932 か 1252)。
  // `bench` なら、ゲストの標準出力の BENCH-WAIT の行に答えてクリックする (sake::host::bench)。`script` は時刻を決めた入力の台本
  // (sake の記録の input の行) で、`virtualClock` なら時刻は 0 から、した仕事と眠りでだけ進む。
  // `record` なら、プロファイラーの記録 ("sake-prof 2" の形の文字列) を結果の `record` に返す。`every` は
  // ゲストの呼び出しの連なりの標本の間隔 (命令の数。0n なら取らない)。`args` (`モジュール!名前` を `,` で
  // 区切った型) に合う API は、一つにつき `argsLimit` 回まで引数と戻り値も記録する。
  run(exe, { translate = true, baseline = false, stepLimit = 1_000_000_000n, speakers = "virtual", codepage = 932, bench = false, record = false, every = 10_000n, args = "", argsLimit = 16, given, script, virtualClock = false, translations } = {}) {
    if (given !== undefined) this.give(given);
    this.drive(script, virtualClock);
    if (record) {
      const patterns = new TextEncoder().encode(args);
      this.bytes(this.exports.sake_capture(patterns.length, argsLimit), patterns.length).set(patterns);
    }
    const flags = [translate ? (baseline ? 2 : 1) : 0, stepLimit, speakers === "none" ? 1 : 0, bench ? 1 : 0];
    const result = this.keeping(translations, () => this.measure(exe, () => (record ? this.exports.sake_run_profiled(...flags, every, codepage) : this.exports.sake_run(...flags, codepage))));
    if (record) {
      this.exports.sake_profile();
      result.record = this.output();
    }
    return result;
  }

  // 次の実行か記録の入力の台本 (`script`。無ければ渡さない) と、時計を仮想の時刻にするか。
  drive(script, virtualClock) {
    if (script !== undefined) this.bytes(this.exports.sake_script(script.length), script.length).set(script);
    if (virtualClock) this.exports.sake_virtual_clock();
  }

  // Windows の実行ファイルに添えるもの `given` ({ name, libraries, fonts, stdin, words }) を Wasm の領域に置く (次の run・保存・記録・
  // 再生・縮小が使う)。libraries と fonts は同じディレクトリの DLL と機械のフォントの [名前, 中身] の並び、stdin は標準入力の中身
  // (渡さなければ undefined)、words は指定の語 (crates/sake-node-core/src/given.rs の Given の、名前より後の順)。
  give({ name, libraries, fonts, stdin = new Uint8Array(0), words }) {
    this.beside(libraries, fonts);
    const text = new TextEncoder().encode([name, ...words].join("\0"));
    this.bytes(this.exports.sake_arguments(text.length), text.length).set(text);
    this.bytes(this.exports.sake_standard_input(stdin.length), stdin.length).set(stdin);
  }

  // 次の実行に添える DLL と機械のフォント (どちらも [名前, 中身] の並び) を置く。
  beside(libraries, fonts) {
    const encoder = new TextEncoder();
    for (const [font, files] of [[0, libraries], [1, fonts]]) {
      for (const [file, contents] of files) {
        const label = encoder.encode(file);
        const at = this.exports.sake_beside(font, label.length, contents.length);
        this.bytes(at, label.length).set(label);
        this.bytes(at + label.length, contents.length).set(contents);
      }
    }
  }

  // `translations` ({ build, saved }) を渡すと、前の実行の保存 saved (無ければ空) の翻訳を使って `call` を呼び、今の保存を
  // 結果の translations に返す (翻訳器を使わなければ空)。build は sake_node.wasm の SHA-256。run と runLinux が受ける。
  keeping(translations, call) {
    if (!translations) return call();
    const { build, saved = new Uint8Array(0) } = translations;
    const given = this.bytes(this.exports.sake_translations(build.length + saved.length), build.length + saved.length);
    given.set(build);
    given.set(saved, build.length);
    const result = call();
    result.translations = this.bytes(this.exports.sake_kept(), this.exports.sake_kept_len()).slice();
    return result;
  }

  // Mac の実行ファイル `exe` (静的リンクの x86-64) を、`args` (実行ファイルの道から始まる引数の文字列) で実行する。
  // `translate` なら翻訳したブロックを V8 で動かす (`eager` なら、初めて実行するときから全てを訳す)。
  runMac(exe, args, options = {}) {
    return this.command(this.exports.sake_run_mac, exe, args, options);
  }

  // Linux の実行ファイル `exe` (i386・x86-64・Arm64) を、runMac と同じ引数と、標準入力 `input`、環境変数
  // (`名前=値` の並び) `environment` で実行する。`mounts` はゲストの木に置く物の並び (node/mount.mjs の entries の形)。
  runLinux(exe, args, { input = new Uint8Array(0), environment = [], mounts = [], translations, ...options } = {}) {
    this.bytes(this.exports.sake_standard_input(input.length), input.length).set(input);
    const words = new TextEncoder().encode(environment.join("\0"));
    this.bytes(this.exports.sake_environment(words.length), words.length).set(words);
    this.mount(mounts);
    try {
      return this.keeping(translations, () => this.command(this.exports.sake_run_linux, exe, args, options));
    } finally {
      for (const source of this.lent) source.close?.();
      this.lent = [];
    }
  }

  // 次の Linux のコマンドの木に `mounts` の物を置く。
  mount(mounts) {
    const encoder = new TextEncoder();
    this.lent = [];
    for (const { path, kind, seconds, nanos, size = 0n, source, to = "" } of mounts) {
      const name = encoder.encode(path);
      const bytes = new Uint8Array([...name, ...encoder.encode(to)]);
      this.bytes(this.exports.sake_mount_name(bytes.length), bytes.length).set(bytes);
      const key = kind === "file" ? this.lent.push(source) - 1 : 0;
      const code = { folder: 0, file: 1, link: 2 }[kind];
      if (this.exports.sake_mount(code, name.length, BigInt(key), size, seconds, nanos) !== 0) throw new Error(`mount: ${path}`);
    }
  }

  // 引数を置いて、コマンドの入口 `start` を呼ぶ。
  command(start, exe, args, { translate = true, eager = false, stepLimit = 1_000_000_000n }) {
    const words = new TextEncoder().encode(args.join("\0"));
    this.bytes(this.exports.sake_arguments(words.length), words.length).set(words);
    return this.measure(exe, () => start(translate ? (eager ? 2 : 1) : 0, stepLimit));
  }

  // 実行ファイル `exe` を入力の領域に置いて `start` を呼び、報告と測った値を返す。
  measure(exe, start) {
    this.bytes(this.exports.sake_input(exe.length), exe.length).set(exe);
    this.peakBytes = this.liveBytes;
    this.resetRunMetrics();
    const started = this.now();
    const code = start();
    const runNanos = this.now() - started;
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
