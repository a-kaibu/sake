// 実際の Wasm の関数を表に置き、初回呼び出しだけを試験の関数に差し替える。
import assert from "node:assert/strict";
import test from "node:test";
import { Jit } from "./jit.mjs";

// 空の二つの関数 a と b を export する module。
const pair = Uint8Array.of(
  0, 97, 115, 109, 1, 0, 0, 0,
  1, 4, 1, 96, 0, 0,
  3, 3, 2, 0, 0,
  7, 9, 2, 1, 97, 0, 0, 1, 98, 0, 1,
  10, 7, 2, 2, 0, 11, 2, 0, 11,
);

function setup() {
  const jit = new Jit(process.hrtime.bigint, true);
  jit.memory = new WebAssembly.Memory({ initial: 1 });
  jit.bytes(0, pair.length).set(pair);
  jit.side = { imports: {}, warm: () => 1 };
  const indices = new Int32Array(jit.memory.buffer, 128, 2);
  const { jit_instantiate, jit_release } = jit.imports();
  return { jit, indices, load: () => jit_instantiate(0, pair.length, 128, 2), release: jit_release };
}

test("表は空き番号を先に使い、まとめた関数のうち足りない分を一度で足す", () => {
  const { jit, indices, load, release } = setup();
  const growth = [];
  const grow = jit.blockTable.grow.bind(jit.blockTable);
  jit.blockTable.grow = (count) => {
    growth.push(count);
    return grow(count);
  };
  assert.equal(load(), 0);
  assert.deepEqual([...indices], [0, 1]);
  assert.equal(jit.firstCalls, 2);
  release(0);
  assert.equal(jit.liveBytes, pair.length);
  assert.equal(load(), 0);
  assert.deepEqual([...indices], [0, 2]);
  assert.equal(jit.peakBytes, 2 * pair.length);
  for (const index of [1, 0, 2]) release(index);
  assert.equal(jit.liveBytes, 0);
  assert.equal(load(), 0);
  assert.deepEqual([...indices], [2, 0]);
  assert.deepEqual(growth, [2, 1]);
});

test("読み込みの途中で失敗しても、他の module だけが表に残り、空いた欄を使い直せる", () => {
  for (const failure of ["warm", "trap", "set", "grow"]) {
    const { jit, load, release } = setup();
    assert.equal(load(), 0);
    release(0);
    const kept = jit.blockTable.get(1);
    const table = jit.blockTable;
    const grow = table.grow.bind(table);
    const set = table.set.bind(table);
    if (failure === "grow") table.grow = () => { throw new RangeError(); };
    if (failure === "set") table.set = (at, value) => {
      if (at === 2 && value !== null) throw new TypeError();
      set(at, value);
    };
    jit.side.warm = (index) => {
      if (index === 2 && failure === "trap") throw new WebAssembly.RuntimeError();
      return index === 2 ? 0 : 1;
    };
    assert.equal(load(), -1);
    assert.equal(jit.liveBytes, pair.length);
    assert.equal(jit.liveBlocks(), 1);
    for (let at = 0; at < table.length; at++) assert.equal(table.get(at), at === 1 ? kept : null);
    table.grow = grow;
    table.set = set;
    jit.side.warm = () => 1;
    assert.equal(load(), 0);
    assert.equal(table.length, 3);
    assert.equal(jit.liveBlocks(), 3);
    assert.equal(table.get(1), kept);
  }
});

test("64 ビットの組を繰り返し作っても、使用中の番号を動かさず、捨てた組の番号が残らない", () => {
  const { jit } = setup();
  // つなぎの代わりに、組ごとに別の Wasm の関数を呼び口にする。
  jit.makeSide = (_state, _adapter, chain) => ({ call: new WebAssembly.Instance(chain).exports.a });
  jit.narrow = { call: new WebAssembly.Instance(new WebAssembly.Module(pair)).exports.b };
  jit.sides = [jit.narrow];
  const { jit_wide, jit_use, jit_drop } = jit.imports();
  const wide = () => jit_wide(0, pair.length, 0, pair.length);
  for (let round = 0; round < 4; round++) {
    const first = wide();
    const second = wide();
    const kept = jit.side;
    assert.deepEqual([first, second], [1, 2]);
    jit_drop(first);
    const next = wide();
    assert.equal(next, first);
    jit_use(second);
    assert.equal(jit.callers.get(0), kept.call);
    jit_drop(next);
    jit_use(0);
    jit_drop(second);
    assert.equal(jit.callers.get(0), jit.narrow.call);
    assert.deepEqual(jit.sides, [jit.narrow]);
  }
});
