import assert from "node:assert/strict";
import test from "node:test";
import { ACCESS_DENIED, ALREADY_EXISTS, FAILED, NOT_FOUND, PATH_NOT_FOUND } from "../runtime/storage.mjs";
import { Files } from "./files.mjs";

const encode = (text) => new TextEncoder().encode(text);
const decode = (bytes) => new TextDecoder().decode(bytes);

function setup(limit = 1024) {
  const memory = new WebAssembly.Memory({ initial: 1 });
  const bytes = (ptr, len) => new Uint8Array(memory.buffer, ptr, len);
  const disk = new Files({ memory, bytes, fold: (name) => decode(name).toUpperCase() }, limit);
  const io = disk.imports();
  const open = (name, how, expected = 0) => {
    const data = encode(name);
    bytes(0, data.length).set(data);
    assert.equal(io.host_open(0, data.length, how, 64), expected);
    const view = new DataView(memory.buffer, 64, 18);
    return [view.getBigUint64(0, true), view.getUint8(8), view.getBigUint64(9, true)];
  };
  return { memory, bytes, disk, io, open };
}

test("名前の大小を同一視し、切り詰めた内容は他の番号からも読めない", () => {
  const { memory, bytes, disk, io, open } = setup();
  const original = encode("abcdef");
  disk.mount([["Text", original]]);
  assert.throws(() => disk.mount([["TEXT", original]]), /同じ名前/);
  open("missing", 1, NOT_FOUND);
  open("dir\0file", 1, PATH_NOT_FOUND);
  open("text", 18, ALREADY_EXISTS);
  const [read, existed, size] = open("tExt", 1);
  assert.deepEqual([existed, size], [1, 6n]);
  assert.equal(io.host_write(read, 0n, 0, 1), -BigInt(ACCESS_DENIED));
  const [write] = open("text", 2);
  assert.equal(io.host_read(write, 0n, 1, 0), -BigInt(ACCESS_DENIED));
  assert.equal(io.host_resize(write, 2n), 0);
  memory.grow(1);
  bytes(80, 1)[0] = 33;
  assert.equal(io.host_write(write, 4n, 80, 1), 1n);
  assert.equal(io.host_read(read, 0n, 50, 90), 5n);
  assert.deepEqual(bytes(90, 5), Uint8Array.of(97, 98, 0, 0, 33));
  assert.deepEqual(disk.changes(), [[encode("Text"), bytes(90, 5)]]);
  assert.equal(decode(original), "abcdef");
  io.host_close(read);
  assert.equal(io.host_read(read, 0n, 1, 0), -BigInt(NOT_FOUND));
});

test("容量を超えた書き込みや巨大なオフセットでファイルを変えない", () => {
  const { disk, bytes, io, open } = setup(6);
  disk.mount([["one", encode("1234")]]);
  const [token, existed, size] = open("two", 8 | 2);
  assert.deepEqual([existed, size], [0, 0n]);
  bytes(80, 3).set(encode("xyz"));
  assert.equal(io.host_write(token, 0n, 80, 2), 2n);
  assert.equal(io.host_write(token, 0n, 80, 3), -BigInt(FAILED));
  assert.equal(io.host_write(token, 2n ** 60n, 80, 3), -BigInt(FAILED));
  assert.equal(io.host_resize(token, -1n), FAILED);
  assert.deepEqual(disk.changes(), [[encode("two"), encode("xy")]]);
});

test("一覧の入れ物が小さいときは必要な長さだけを返し、同じ名前の番号は変わらない", () => {
  const { disk, memory, bytes, io, open } = setup();
  disk.mount([["data.txt", encode("abc")]]);
  bytes(80, 21).fill(255);
  assert.equal(io.host_list(0, 0, 80, 20), 21n);
  assert.ok(bytes(80, 21).every((b) => b === 255));
  assert.equal(io.host_list(0, 0, 80, 21), 21n);
  const view = new DataView(memory.buffer);
  assert.equal(view.getUint32(80, true), 8);
  assert.equal(decode(bytes(84, 8)), "data.txt");
  assert.equal(view.getUint8(92), 0);
  assert.equal(view.getBigUint64(93, true), 3n);
  open("DATA.TXT", 1);
  assert.equal(io.host_identify(0, 8, 128), 0);
  const id = view.getBigUint64(128, true);
  open("data.txt", 2 | 4);
  assert.equal(io.host_identify(0, 8, 128), 0);
  assert.equal(view.getBigUint64(128, true), id);
  assert.equal(view.getUint32(136, true), 1);
  assert.deepEqual(disk.changes(), [[encode("data.txt"), new Uint8Array()]]);
});

test("他のファイルを切り詰めた分と、伸長時に余分に確保した分を使い直せる", () => {
  const { disk, bytes, io, open } = setup(10);
  disk.mount([["first", encode("abcd")], ["second", encode("ef")]]);
  const [read] = open("first", 1);
  const [one] = open("first", 2);
  const [two] = open("second", 2);
  assert.equal(io.host_resize(one, 5n), 0);
  assert.equal(io.host_resize(two, 5n), 0);
  assert.equal(io.host_resize(two, 6n), FAILED);
  assert.equal(io.host_resize(one, 2n), 0);
  assert.equal(io.host_resize(two, 8n), 0);
  assert.equal(io.host_read(read, 0n, 10, 80), 2n);
  assert.equal(decode(bytes(80, 2)), "ab");
  assert.deepEqual(disk.changes()[1][1], Uint8Array.of(101, 102, 0, 0, 0, 0, 0, 0));
});

test("起動ディレクトリを作り、階層ごとの一覧と再実行の隔離を保つ", () => {
  const { disk, io, open, bytes } = setup();
  const path = encode("Windows\0Temp");
  assert.equal(disk.change(path, 0), PATH_NOT_FOUND);
  assert.equal(disk.change(path, 3), 0);
  assert.equal(disk.change(encode("WINDOWS\0TEMP"), 3), ALREADY_EXISTS);
  assert.equal(io.host_list(0, 0, 140, 40), 20n);
  assert.equal(decode(bytes(144, 7)), "Windows");
  assert.equal(bytes(151, 1)[0], 1);
  const [token] = open("windows\0temp\0data", 8 | 2);
  assert.equal(io.host_resize(token, 3n), 0);
  bytes(0, path.length).set(path);
  assert.equal(io.host_list(0, path.length, 140, 40), 17n);
  assert.equal(decode(bytes(144, 4)), "data");
  assert.deepEqual(disk.changes(), [[encode("windows\0temp\0data"), new Uint8Array(3)]]);
  disk.reset();
  assert.equal(io.host_read(token, 0n, 1, 0), -BigInt(NOT_FOUND));
  assert.equal(io.host_list(0, 0, 140, 40), 0n);
  assert.deepEqual(disk.changes(), []);
});

test("ハードリンクは領域を共有し、別名を消しても開いた番号は有効", () => {
  const { disk, io, bytes, open, memory } = setup(4);
  disk.mount([["a", encode("1234")]]);
  bytes(0, 2).set(encode("ab"));
  assert.equal(io.host_hard_link(0, 1, 1, 1), 0);
  assert.equal(io.host_hard_link(0, 1, 1, 1), ALREADY_EXISTS);
  assert.equal(io.host_identify(1, 1, 128), 0);
  assert.equal(new DataView(memory.buffer).getUint32(136, true), 2);
  const [token] = open("B", 3);
  assert.equal(bytes(81, 1)[0], 1);
  bytes(0, 1)[0] = 33;
  assert.equal(io.host_write(token, 2n, 0, 1), 1n);
  const [a, b] = disk.changes();
  assert.equal(a[1], b[1]);
  assert.equal(decode(a[1]), "12!4");
  assert.equal(disk.change(encode("a"), 2), 0);
  assert.equal(disk.change(encode("b"), 2), 0);
  assert.equal(io.host_read(token, 0n, 4, 128), 4n);
  assert.equal(decode(bytes(128, 4)), "12!4");
  assert.equal(disk.remaining, 0);
  io.host_close(token);
  assert.equal(disk.remaining, 4);
});

test("コピーと移動は容量と階層を守り、予約した領域は 0 で埋まる", () => {
  const { disk, io, bytes, open } = setup(8);
  disk.mount([["in", encode("1234")]]);
  const transfer = (from, to, how) => {
    const a = encode(from);
    const b = encode(to);
    bytes(0, a.length).set(a);
    bytes(80, b.length).set(b);
    return io.host_relocate(0, a.length, 80, b.length, how);
  };
  assert.equal(disk.change(encode("box"), 0), 0);
  assert.equal(transfer("in", "box\0out", 1), 4n);
  assert.equal(transfer("in", "extra", 1), -BigInt(FAILED));
  open("extra", 1, NOT_FOUND);
  assert.equal(transfer("box", "box\0sub", 0), -BigInt(ACCESS_DENIED));
  assert.equal(transfer("box", "new", 0), 0n);
  assert.equal(transfer("in", "new\0out", 1), -BigInt(ALREADY_EXISTS));
  assert.equal(transfer("in", "new\0out", 7), 4n);
  assert.deepEqual(disk.changes(), [[encode("new\0out"), new Uint8Array(4)]]);
});
