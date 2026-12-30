// Node のファイルシステム上での名前の解決と変更。ファイルの内容の読み書きは sake.mjs。
import fs from "node:fs";
import path from "node:path";
import { opening, opened, identified, NOT_FOUND, PATH_NOT_FOUND, ACCESS_DENIED, IS_DIRECTORY, ALREADY_EXISTS, FAILED, NOT_EMPTY, NOT_DIRECTORY } from "./storage.mjs";

const KNOWN_ERRORS = { ENOENT: NOT_FOUND, EACCES: ACCESS_DENIED, EPERM: ACCESS_DENIED, EEXIST: ALREADY_EXISTS, EISDIR: IS_DIRECTORY, ENOTDIR: PATH_NOT_FOUND, ENOTEMPTY: NOT_EMPTY };

export function storageError(error) {
  return KNOWN_ERRORS[error?.code] ?? FAILED;
}

// 記憶域の名前と道筋は WTF-8 のバイト (Buffer) のまま扱う (crates/sake/src/text.rs の Wtf8)。W 版の関数の名前の対に
// なっていないサロゲートも損なわない: Linux の fs はバッファの名前をそのまま OS へ渡し (実ホストの Unix と同じ
// バイト)、readdir もバイトのまま返す。Windows の Node は名前を UTF-8 として UTF-16 へ変えるので、サロゲートの
// 3 バイトを含む名前は別の名前になる。その名前は開かずに FAILED にする (別のファイルを作らない)。
const SEPARATOR = Buffer.from(path.sep);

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

export class Namespace {
  constructor(host, root) {
    this.host = host;
    this.root = Buffer.from(root);
    this.files = new Map();
    this.nextToken = 1n;
  }

  open(parts, how, out) {
    try {
      const last = parts.pop();
      if (last === undefined || last.length === 0) return IS_DIRECTORY;
      let dir = this.root;
      for (const part of parts) {
        const found = find(dir, part, this.host.fold);
        if (found === null || !fs.statSync(found).isDirectory()) return PATH_NOT_FOUND;
        dir = found;
      }
      const found = find(dir, last, this.host.fold);
      const existed = found !== null;
      const target = found ?? join(dir, last);
      if (existed && fs.statSync(target).isDirectory()) return IS_DIRECTORY;
      const mode = opening(how, existed);
      if (typeof mode === "number") return mode;
      const { read, write, truncate } = mode;
      let flags = read && write ? fs.constants.O_RDWR : write ? fs.constants.O_WRONLY : fs.constants.O_RDONLY;
      if (!existed) flags |= fs.constants.O_CREAT;
      if (truncate) flags |= fs.constants.O_TRUNC;
      const fd = fs.openSync(target, flags);
      try {
        const stat = fs.fstatSync(fd);
        const token = this.nextToken++;
        opened(this.host.memory, out, token, existed, stat.size, stat.nlink > 1);
        this.files.set(token, fd);
        return 0;
      } catch (error) {
        fs.closeSync(fd);
        throw error;
      }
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
        const found = find(dir, part, this.host.fold);
        if (found === null && change === 3) {
          dir = join(dir, part);
          fs.mkdirSync(dir);
          continue;
        }
        if (found === null || !fs.statSync(found).isDirectory()) return PATH_NOT_FOUND;
        dir = found;
      }
      const found = find(dir, last, this.host.fold);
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
      const found = find(dir, part, this.host.fold);
      if (found === null || !fs.statSync(found).isDirectory()) return PATH_NOT_FOUND;
      dir = found;
    }
    return { dir, last, found: find(dir, last, this.host.fold) };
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
      return identified(this.host.memory, out, stat.ino, stat.isDirectory() ? 0 : Number(stat.nlink));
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
      const folded = (parts) => parts.map((part) => this.host.fold(part));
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
        const found = find(dir, part, this.host.fold);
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
      if (all.length <= cap) this.host.bytes(out, all.length).set(all);
      return BigInt(all.length);
    } catch (error) {
      return -BigInt(storageError(error));
    }
  }
}
