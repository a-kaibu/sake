// Worker 一つの寿命だけ持つ Windows の作業ディレクトリ。渡されたファイルと新規ファイルを
// メモリ内で扱う。ホストへのパス変換や外への問い合わせはしない。
import { opening, opened, identified, NOT_FOUND, PATH_NOT_FOUND, IS_DIRECTORY, ACCESS_DENIED, FAILED, NOT_DIRECTORY, ALREADY_EXISTS, NOT_EMPTY } from "../runtime/storage.mjs";

import { entry, hardLink, relocate } from "./paths.mjs";

const LIMIT = 64 * 1024 * 1024;

export class Files {
  constructor(host, limit = LIMIT) {
    this.host = host;
    this.limit = limit;
    this.reset();
  }

  reset() {
    this.remaining = this.limit;
    this.entries = new Map();
    this.tokens = new Map();
    this.nextToken = 1n;
    this.nextId = 1n;
  }

  // sake_fold_unit で名前を畳むので、Wasm を読み込んだ後に置く。
  mount(files) {
    const encoder = new TextEncoder();
    for (const [name, data] of files) {
      if (typeof name !== "string" || !name || /[\\/\0]/.test(name) || !(data instanceof Uint8Array)) throw new TypeError("根に置くファイルの名前か中身が不正");
      const bytes = encoder.encode(name);
      const key = this.host.fold(bytes);
      if (this.entries.has(key)) throw new Error(`同じ名前のファイル ${name}`);
      if (data.length > this.remaining) throw new RangeError("ファイルの容量を超えた");
      // Worker に届いた時点で呼び出し元のメモリとは別の写し。入力どうしが同じ領域を指すことはある。
      this.add(key, bytes, data.slice());
    }
  }

  add(key, path, data, directory = false) {
    const file = { directory, data, size: data.length, id: this.nextId++, links: 1, handles: 0, changed: false };
    this.entries.set(key, entry(key, path, file));
    this.remaining -= data.length;
    return file;
  }

  unlink(key, file) {
    this.entries.delete(key);
    file.links--;
    if (!file.links && !file.handles) this.remaining += file.data.length;
  }

  close(token) {
    const handle = this.tokens.get(token);
    if (!handle) return;
    this.tokens.delete(token);
    const { file } = handle;
    file.handles--;
    if (!file.links && !file.handles) this.remaining += file.data.length;
  }

  // 他のファイルの伸長に備えた空きは、必要になった時点で返す。開いた番号は file を参照し続ける。
  reclaim(needed) {
    for (const { file: other } of this.entries.values()) {
      const spare = other.data.length - other.size;
      if (!spare) continue;
      other.data = other.data.slice(0, other.size);
      this.remaining += spare;
      if (this.remaining >= needed) break;
    }
  }

  // 開いている全ての番号から同じ長さと内容が見える。長さを戻しても捨てた部分は読めない。
  resize(file, size) {
    if (size > file.data.length) {
      if (size > this.limit) return FAILED;
      if (size > file.data.length + this.remaining) this.reclaim(size - file.size);
      const available = file.data.length + this.remaining;
      if (size > available) return FAILED;
      const next = new Uint8Array(Math.min(available, Math.max(size, 2 * file.data.length)));
      next.set(file.data.subarray(0, file.size));
      this.remaining -= next.length - file.data.length;
      file.data = next;
    } else if (size < file.size) {
      file.data.fill(0, size, file.size);
    }
    file.size = size;
    file.changed = true;
    return 0;
  }

  // host.rs の joined は階層を 0 で区切る。親を含めて作る指定 (3) は起動時の Windows\Temp などで使う。
  change(path, change) {
    if (path.length === 0) return ACCESS_DENIED;
    for (let at = path.indexOf(0); at >= 0; at = path.indexOf(0, at + 1)) {
      const part = path.subarray(0, at);
      const key = this.host.fold(part);
      const found = this.entries.get(key);
      if (!found && change === 3) this.add(key, part.slice(), new Uint8Array(), true);
      else if (!found?.file.directory) return PATH_NOT_FOUND;
    }
    const key = this.host.fold(path);
    const entry = this.entries.get(key)?.file;
    if (change === 0 || change === 3) {
      if (entry) return ALREADY_EXISTS;
      this.add(key, path.slice(), new Uint8Array(), true);
      return 0;
    }
    if (!entry) return NOT_FOUND;
    if (change === 1 && !entry.directory) return NOT_DIRECTORY;
    if (change === 2 && entry.directory) return IS_DIRECTORY;
    if (entry.directory) {
      for (const child of this.entries.values()) if (child.parent === key + "\0") return NOT_EMPTY;
    }
    this.unlink(key, entry);
    return 0;
  }

  open(name, how, out) {
    if (name.length === 0) return IS_DIRECTORY;
    const last = name.lastIndexOf(0);
    if (last >= 0 && !this.entries.get(this.host.fold(name.subarray(0, last)))?.file.directory) return PATH_NOT_FOUND;
    const key = this.host.fold(name);
    const existing = this.entries.get(key)?.file;
    if (existing?.directory) return IS_DIRECTORY;
    const mode = opening(how, existing !== undefined);
    if (typeof mode === "number") return mode;
    const file = existing ?? this.add(key, name.slice(), new Uint8Array());
    if (mode.truncate || !existing) this.resize(file, 0);
    const token = this.nextToken++;
    file.handles++;
    this.tokens.set(token, { file, ...mode });
    return opened(this.host.memory, out, token, !!existing, file.size, file.links > 1);
  }

  list(path, out, cap) {
    const key = this.host.fold(path);
    if (path.length > 0) {
      const entry = this.entries.get(key)?.file;
      if (!entry?.directory) return -BigInt(entry ? NOT_DIRECTORY : NOT_FOUND);
    }
    const parent = path.length ? key + "\0" : "";
    const children = [];
    let length = 0;
    for (const file of this.entries.values()) {
      if (file.parent !== parent) continue;
      children.push(file);
      length += file.name.length + 13;
    }
    if (length > cap) return BigInt(length);
    const view = new DataView(this.host.memory.buffer, out, length);
    let at = 0;
    for (const { name, file: { size, directory } } of children) {
      view.setUint32(at, name.length, true);
      this.host.bytes(out + at + 4, name.length).set(name);
      view.setUint8(at + 4 + name.length, directory ? 1 : 0);
      view.setBigUint64(at + 5 + name.length, BigInt(size), true);
      at += name.length + 13;
    }
    return BigInt(length);
  }

  imports() {
    const host = this.host;
    return {
      host_open: (ptr, len, how, out) => this.open(host.bytes(ptr, len), how, out),
      host_close: (token) => this.close(token),
      host_list: (ptr, len, out, cap) => this.list(host.bytes(ptr, len), out, cap),
      host_identify: (ptr, len, out) => {
        const file = this.entries.get(host.fold(host.bytes(ptr, len)))?.file;
        return file ? identified(host.memory, out, file.id, file.directory ? 0 : file.links) : NOT_FOUND;
      },
      host_read: (token, offset, len, out) => {
        const entry = this.tokens.get(token);
        if (!entry) return -BigInt(NOT_FOUND);
        if (!entry.read) return -BigInt(ACCESS_DENIED);
        const { file } = entry;
        if (offset < 0n || offset >= file.size) return 0n;
        const at = Number(offset);
        const count = Math.min(file.size - at, len);
        host.bytes(out, count).set(file.data.subarray(at, at + count));
        return BigInt(count);
      },
      host_write: (token, offset, data, len) => {
        const entry = this.tokens.get(token);
        if (!entry) return -BigInt(NOT_FOUND);
        if (!entry.write) return -BigInt(ACCESS_DENIED);
        if (offset < 0n) return -BigInt(FAILED);
        if (len === 0) return 0n;
        const { file } = entry;
        const end = Number(offset) + len;
        if (end > file.size && this.resize(file, end) !== 0) return -BigInt(FAILED);
        file.data.set(host.bytes(data, len), Number(offset));
        file.changed = true;
        return BigInt(len);
      },
      host_resize: (token, len) => {
        const entry = this.tokens.get(token);
        if (!entry) return NOT_FOUND;
        if (!entry.write) return ACCESS_DENIED;
        return len < 0n ? FAILED : this.resize(entry.file, Number(len));
      },
      host_change: (ptr, len, change) => this.change(host.bytes(ptr, len), change),
      host_relocate: (p, n, q, m, how) => relocate(this, host.bytes(p, n), host.bytes(q, m), how),
      host_hard_link: (p, n, q, m) => hardLink(this, host.bytes(p, n), host.bytes(q, m)),
    };
  }

  // 書き込みのあったファイル。名前は Windows の対になっていないサロゲートも保つ WTF-8。
  changes() {
    const images = new Map();
    const changed = [];
    for (const { path, file } of this.entries.values()) {
      if (!file.changed) continue;
      if (!images.has(file)) images.set(file, file.data.slice(0, file.size));
      changed.push([path, images.get(file)]);
    }
    return changed;
  }
}
