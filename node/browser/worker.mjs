// Worker の標準出力・標準エラーはコードページを決めつけず、書かれたバイト列を返す。
import { Execution } from "../runtime/execution.mjs";
import { Files } from "./files.mjs";

const OUTPUT_LIMIT = 4 * 1024 * 1024;

class Output {
  buffer = new Uint8Array(0);
  length = 0;

  write(bytes) {
    const end = this.length + bytes.length;
    if (end > OUTPUT_LIMIT) throw new RangeError("出力が 4 MiB を超えた");
    if (end > this.buffer.length) {
      const grown = new Uint8Array(Math.min(OUTPUT_LIMIT, Math.max(end, 4096, this.buffer.length * 2)));
      grown.set(this.buffer);
      this.buffer = grown;
    }
    this.buffer.set(bytes, this.length);
    this.length = end;
  }

  bytes() {
    return this.buffer.slice(0, this.length);
  }
}

class WorkerHost extends Execution {
  constructor() {
    super(() => BigInt(Math.floor(performance.now() * 1e6)));
    this.files = new Files(this);
  }

  // import は常にこの実行のファイルと標準出力を参照する。
  reset(profile) {
    this.start = this.now();
    this.profile = profile;
    this.streams = [new Output(), new Output()];
  }

  imports() {
    return {
      ...super.imports(),
      ...this.files.imports(),
      host_random: (ptr, len) => {
        // Web Crypto は一回につき 65536 バイトまで。
        try {
          const bytes = this.bytes(ptr, len);
          for (let at = 0; at < bytes.length; at += 65536) crypto.getRandomValues(bytes.subarray(at, at + 65536));
          return 0;
        } catch {
          return 1;
        }
      },
      host_console: (stream, ptr, len) => {
        this.streams[stream].write(this.bytes(ptr, len));
        return 0;
      },
    };
  }

  execute(image, { os = "windows", args, files = [], ...options }) {
    switch (os) {
      case "windows":
        this.files.mount(files);
        return this.run(image, options);
      case "linux":
        return this.runLinux(image, args ?? ["/app"], options);
      case "mac":
        return this.runMac(image, args ?? ["/app"], options);
      default:
        throw new TypeError(`知らない OS ${os}`);
    }
  }
}

let host;
let bytes;

// 要求を復元できないと onmessage は呼ばれない。親へ失敗を返して実行を終わらせる。
self.onmessageerror = () => self.postMessage({ error: "Worker が実行の要求を読み取れない" });

self.onmessage = async ({ data: { module, image, options } }) => {
  try {
    if (!host) {
      if (!(module instanceof WebAssembly.Module)) throw new TypeError("コンパイル済みの sake_node.wasm が要る");
      bytes = image instanceof Blob ? new Uint8Array(await image.arrayBuffer()) : image;
      if (!(bytes instanceof Uint8Array)) throw new TypeError("実行ファイルは File か Uint8Array で渡す");
      host = new WorkerHost();
      host.reset(options.profile ?? false);
      await host.attach(module);
    } else {
      host.reset(options.profile ?? false);
    }
    const run = host.execute(bytes, options);
    const [stdout, stderr] = host.streams.map((stream) => stream.bytes());
    const changes = host.files.changes();
    host.files.reset();
    host.streams = [];
    const result = { ...run, stdout, stderr, changes, liveBlocks: host.liveBlocks(), linkedSlots: host.linkedSlots() };
    if (result.liveBlocks || result.linkedSlots) throw new Error("前の実行のブロックが残っている");
    self.postMessage({ result }, [stdout.buffer, stderr.buffer, ...new Set(changes.map(([, data]) => data.buffer))]);
  } catch (error) {
    self.postMessage({ error: String(error) });
  }
};
