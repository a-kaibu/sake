// 名前とファイルの中身を分ける。同じ中身を指す名前が複数あっても、最後の番号を閉じるまで容量は一つ分。
import { NOT_FOUND, PATH_NOT_FOUND, IS_DIRECTORY, ALREADY_EXISTS, ACCESS_DENIED } from "../runtime/storage.mjs";

export function entry(key, path, file) {
  const name = path.subarray(path.lastIndexOf(0) + 1);
  const parent = key.slice(0, key.lastIndexOf("\0") + 1);
  return { path, name, parent, file };
}

function place(disk, path) {
  if (path.length === 0) return ACCESS_DENIED;
  const key = disk.host.fold(path);
  const last = key.lastIndexOf("\0");
  if (last >= 0 && !disk.entries.get(key.slice(0, last))?.file.directory) return PATH_NOT_FOUND;
  return { key, file: disk.entries.get(key)?.file };
}

export function hardLink(disk, source, target) {
  const from = place(disk, source);
  if (typeof from === "number") return from;
  if (!from.file) return NOT_FOUND;
  if (from.file.directory) return IS_DIRECTORY;
  const to = place(disk, target);
  if (typeof to === "number") return to;
  if (to.file) return ALREADY_EXISTS;
  disk.entries.set(to.key, entry(to.key, target.slice(), from.file));
  from.file.links++;
  from.file.changed = true;
  return 0;
}

// ディレクトリの移動では子の名前の先頭も一度に置き換える。
function move(disk, from, to, target) {
  const tree = [];
  if (from.file.directory) {
    const prefix = from.key + "\0";
    for (const [key, child] of disk.entries) {
      if (!key.startsWith(prefix)) continue;
      const suffix = child.path.subarray(disk.entries.get(from.key).path.length);
      const path = new Uint8Array(target.length + suffix.length);
      path.set(target);
      path.set(suffix, target.length);
      tree.push([key, to.key + key.slice(from.key.length), path, child.file]);
    }
  } else {
    from.file.changed = true;
  }
  if (to.file && from.key !== to.key) disk.unlink(to.key, to.file);
  disk.entries.delete(from.key);
  disk.entries.set(to.key, entry(to.key, target.slice(), from.file));
  for (const [old, key, path, file] of tree) {
    disk.entries.delete(old);
    disk.entries.set(key, entry(key, path, file));
    if (!file.directory) file.changed = true;
  }
}

// host.rs の relocation_bits。コピー先は既存の識別を保つ。予約なら実際のコピーが始まるまで全て 0。
export function relocate(disk, source, target, how) {
  const copy = (how & 1) !== 0;
  const replace = (how & 2) !== 0;
  const reserve = (how & 4) !== 0;
  const from = place(disk, source);
  if (typeof from === "number") return -BigInt(from);
  if (!from.file) return -BigInt(NOT_FOUND);
  if (from.file.directory && copy) return -BigInt(IS_DIRECTORY);
  const to = place(disk, target);
  if (typeof to === "number") return -BigInt(to);
  const size = BigInt(from.file.size);
  if (from.file === to.file) {
    if (copy) return replace ? size : -BigInt(ALREADY_EXISTS);
    if (from.key === to.key) move(disk, from, to, target);
    else disk.unlink(from.key, from.file);
    return size;
  }
  if (from.file.directory && to.key.startsWith(from.key + "\0")) return -BigInt(ACCESS_DENIED);
  if (to.file?.directory) return -BigInt(replace || copy ? IS_DIRECTORY : ALREADY_EXISTS);
  if (to.file && !replace) return -BigInt(ALREADY_EXISTS);
  if (!copy) {
    move(disk, from, to, target);
    return size;
  }
  const dest = to.file ?? disk.add(to.key, target.slice(), new Uint8Array());
  const status = disk.resize(dest, from.file.size);
  if (status !== 0) {
    if (!to.file) disk.unlink(to.key, dest);
    return -BigInt(status);
  }
  if (reserve) dest.data.fill(0, 0, dest.size);
  else dest.data.set(from.file.data.subarray(0, dest.size));
  return size;
}
