// ホストのディレクトリを、Linux のコマンドの木に写す (`sake linux --mount` と同じ指定 `<ゲストの名前>=<ホストの名前>`)。
// ファイルの中身は写さず、ゲストが読むときに取りに行く。ホストのファイルは変えない (書き換えはメモリの中だけ)。
import fs from "node:fs";

// 指定 `text` を {guest, host} にする。
export function parseMount(text) {
  const at = text.indexOf("=");
  if (!text.startsWith("/") || at < 0 || at + 1 === text.length) throw new Error(`--mount の値 ${text}: </ で始まるゲストの名前>=<ホストの名前>`);
  return { guest: text.slice(0, at), host: text.slice(at + 1) };
}

// ホストのファイル `path` を、読むときに開くもの。
function reader(path) {
  let fd;
  return {
    read(offset, view) {
      fd ??= fs.openSync(path, "r");
      return fs.readSync(fd, view, 0, view.length, offset);
    },
    close() {
      if (fd !== undefined) fs.closeSync(fd);
      fd = undefined;
    },
  };
}

// `mounts` の物の並び: 上のディレクトリから順に、{path, kind, seconds, nanos} とファイルの size と読み口、リンクの to。
// ディレクトリの時刻は中に物を置くと変わるので、全部の後にもう一度並べる。
export function entries(mounts) {
  const found = [];
  const folders = [];
  for (const { guest, host } of mounts) {
    // (指定した名前がリンクなら指す先を写す。中のリンクはリンクのまま)
    const waiting = [[guest, host, true]];
    while (waiting.length > 0) {
      const [path, from, top] = waiting.pop();
      const status = (top ? fs.statSync : fs.lstatSync)(from, { bigint: true });
      let seconds = status.mtimeNs / 1_000_000_000n;
      let nanos = status.mtimeNs % 1_000_000_000n;
      if (nanos < 0n) [seconds, nanos] = [seconds - 1n, nanos + 1_000_000_000n];
      const entry = { path, seconds, nanos: Number(nanos) };
      if (status.isDirectory()) {
        // (根は始めから在る)
        if (path !== "/") {
          found.push({ ...entry, kind: "folder" });
          folders.push({ ...entry, kind: "folder" });
        }
        const below = path.replace(/\/+$/, "");
        for (const name of fs.readdirSync(from)) waiting.push([`${below}/${name}`, `${from}/${name}`, false]);
      } else if (status.isSymbolicLink()) {
        found.push({ ...entry, kind: "link", to: fs.readlinkSync(from) });
      } else if (status.isFile()) {
        found.push({ ...entry, kind: "file", size: status.size, source: reader(from) });
      } else {
        throw new Error(`${from}: ファイルでもディレクトリでもリンクでもない`);
      }
    }
  }
  return [...found, ...folders];
}
