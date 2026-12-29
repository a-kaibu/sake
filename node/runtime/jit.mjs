// 翻訳したブロックは V8 が `WebAssembly.Instance` にする。ブロックのメモリと演算の import は
// 受け口の module を通して sake_node.wasm の関数を直に呼ぶ。sake_node.wasm はブロックを、つなぎの module の呼び口
// (chain.rs の call) で JavaScript を通らずに呼ぶ: 呼び口が状態の記憶 (abi.rs の STATE_LEN バイト) をブロックの記憶へ
// 写してから表 blocks の run を呼び、返った後に写し戻す。つなぎの表 (abi.rs の LINK_SLOTS 欄の funcref の表) と
// 欄の印 (状態の記憶の LINK_TAGS から) は jit_link が置き、jit_unlink が全て、jit_unlink_slot が一つだけ空にする。
//
// 状態の記憶・つなぎの表・受け口は番地の幅ごとに一組 (makeSide) あり、実行器が作られるときに自分の組を選ぶ
// (jit_narrow は load が作った 32 ビットの組、jit_wide はその CPU のための新しい 64 ビットの組)。一つの実行が
// 32 ビットと 64 ビットの実行器を持つとき、実行器は使う前に jit_use で自分の組に替える。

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

// 時間はホストの単調な時計でナノ秒単位で測る。ブロックの読み込みから解放までは Node と Worker で共通。
export class Jit {
  constructor(now, profile) {
    this.now = now;
    this.profile = profile;
    this.blocks = [];
    // 返されて空いた blocks の番号。
    this.freeBlocks = [];
    // blocks の各関数を読み込んだまとめた module ({ bytes: Wasm のバイト数, live: 返されていない関数の数 }) と、
    // 返されていない関数のあるまとめた module のバイト数の合計と、実行の中の最大。
    this.blockBatches = [];
    this.liveBytes = 0;
    this.peakBytes = 0;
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

  bytes(ptr, len) {
    return new Uint8Array(this.memory.buffer, ptr, len);
  }

  // ブロックの import は受け口の module (crates/sake-wasm/src/adapter.rs) の export。受け口は
  // sake_node.wasm の export を直に呼ぶので、演算と 1・2・4 バイトのメモリのアクセスは
  // JavaScript を通らない。それ以外の長さの読み書きだけが load_block・store_block に来る。
  makeNarrowSide() {
    const exports = this.exports;
    const state = new WebAssembly.Memory({ initial: 1 });
    // state は固定の 1 ページ。伸びる guest の側だけ、呼び出しごとにビューを作る。
    const scratch = new Uint8Array(state.buffer, SCRATCH, SCRATCH_LEN);
    const running = new Int32Array(state.buffer, RUNNING, 1);
    const block = (load) => (addr, len) => {
      if (len > SCRATCH_LEN) return -1;
      if (!load) this.bytes(exports.sake_jit_scratch(), len).set(scratch.subarray(0, len));
      const status = exports.sake_jit_memory(load ? 1 : 0, addr, len, running[0]);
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

  // 同期の Module は呼び出し中にバイト列を取り込む。Node の計測だけが通し番号を付ける。
  blockBytes(bytes) {
    return bytes;
  }

  // 空き番号を使い切った後に要る分だけ、まとめた module ごとに一度だけ表を広げる。
  install(runs, indices, bytes) {
    const extra = this.blocks.length + runs.length - this.freeBlocks.length - this.blockTable.length;
    if (extra > 0) this.blockTable.grow(extra);

    // V8 は最後の関数を返すまで module 全体を持つ。登録か初回呼び出しに失敗したら、置いた分を全て返す。
    const batch = { bytes, live: 0 };
    this.liveBytes += bytes;
    let ready = false;
    try {
      for (const run of runs) {
        const index = this.freeBlocks.length > 0 ? this.freeBlocks.pop() : this.blocks.length;
        indices[batch.live++] = index;
        this.blocks[index] = run;
        this.blockBatches[index] = batch;
        this.blockTable.set(index, run);
      }
      this.peakBytes = Math.max(this.peakBytes, this.liveBytes);
      // warm は命令を実行せずに返る形で run を初めて呼び、V8 の遅延コンパイルを読み込みの時間に含める。
      const warming = this.now();
      for (const index of indices) {
        if (this.side.warm(index) !== 1) return -1;
        this.firstCalls++;
      }
      this.firstCallNanos += this.now() - warming;
      ready = true;
      return 0;
    } finally {
      if (!ready) {
        const placed = batch.live;
        for (let at = 0; at < placed; at++) this.release(indices[at]);
      }
    }
  }

  imports() {
    return {
      jit_instantiate: (ptr, len, out, count) => {
        const started = this.now();
        try {
          // まとめた module (crates/sake-wasm/src/batch.rs) を一度だけ読み込み、関数 (ブロック) ごとに番号を返す。
          const module = new WebAssembly.Module(this.blockBytes(this.bytes(ptr, len)));
          const compiled = this.profile ? this.now() : started;
          if (this.profile) this.blockCompileNanos += compiled - started;
          const instance = new WebAssembly.Instance(module, this.side.imports);
          if (this.profile) this.blockInstanceNanos += this.now() - compiled;
          this.moduleCount++;
          // export の順はまとめた関数の順 (batch.rs の export_name)。
          const runs = Object.values(instance.exports);
          if (count === 0 || runs.length !== count || !runs.every((run) => typeof run === "function")) return -1;
          return this.install(runs, new Int32Array(this.memory.buffer, out, count), len);
        } catch {
          return -1;
        } finally {
          this.instantiateNanos += this.now() - started;
        }
      },
      jit_release: (index) => this.release(index),
      jit_link: (index, slot, low, high) => {
        const block = this.blocks[index];
        if (block === undefined || slot < 0 || slot >= LINK_SLOTS) return -1;
        const started = this.profile ? this.now() : 0n;
        const { links, tags, tagWords } = this.side;
        links.set(slot, block);
        tags[slot * tagWords] = low;
        if (tagWords === 2) tags[slot * 2 + 1] = high;
        this.side.linked.add(slot);
        this.linkWrites++;
        if (this.profile) this.linkNanos += this.now() - started;
        return 0;
      },
      jit_unlink: () => {
        const started = this.profile ? this.now() : 0n;
        const { links, linked } = this.side;
        for (const slot of linked) links.set(slot, null);
        this.linkWrites += linked.size;
        linked.clear();
        if (this.profile) this.linkNanos += this.now() - started;
      },
      jit_unlink_slot: (slot) => {
        const started = this.profile ? this.now() : 0n;
        const { links, linked } = this.side;
        links.set(slot, null);
        linked.delete(slot);
        this.linkWrites++;
        if (this.profile) this.linkNanos += this.now() - started;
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
}
