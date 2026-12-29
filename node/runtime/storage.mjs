// StorageError::code と同じ番号。
export const NOT_FOUND = 1;
export const PATH_NOT_FOUND = 2;
export const ACCESS_DENIED = 3;
export const IS_DIRECTORY = 4;
export const ALREADY_EXISTS = 5;
export const FAILED = 6;
export const NOT_EMPTY = 7;
export const NOT_DIRECTORY = 8;

// host.rs の how_bits。1 読む、2 書く、4 切り詰める、8 無ければ作る、16 新しく作る。
export function opening(how, existed) {
  const create = how & 8 ? "missing" : how & 16 ? "new" : "never";
  if (!existed && create === "never") return NOT_FOUND;
  if (existed && create === "new") return ALREADY_EXISTS;
  const read = (how & 1) !== 0 || (how & 2) === 0;
  const write = (how & 2) !== 0 || (how & 4) !== 0 || !existed;
  return { read, write, truncate: (how & 4) !== 0 };
}

// sake-node/src/imports.rs の open と identify が読む、詰めたリトルエンディアンの並び。
export function opened(memory, out, token, existed, size, linked) {
  const view = new DataView(memory.buffer, out, 18);
  view.setBigUint64(0, token, true);
  view.setUint8(8, existed ? 1 : 0);
  view.setBigUint64(9, BigInt(size), true);
  view.setUint8(17, linked ? 1 : 0);
  return 0;
}

export function identified(memory, out, id, links) {
  const view = new DataView(memory.buffer, out, 12);
  view.setBigUint64(0, BigInt.asUintN(64, id), true);
  view.setUint32(8, links, true);
  return 0;
}
