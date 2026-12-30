// 一つの実行ファイルごとに専用の Worker を持つ。アプリを閉じるか中断すれば、Wasm や Atomics.wait の中でも止まる。
export class GuestApp {
  #worker;
  #pending;
  #source;

  constructor(module, image) {
    this.#source = { module, image };
    const worker = new Worker(new URL("./worker.mjs", import.meta.url), { type: "module" });
    this.#worker = worker;
    worker.onerror = (event) => this.close(new Error(event.message || "Worker を読み込めない"));
    worker.onmessageerror = () => this.close(new Error("Worker の応答を読み取れない"));
    worker.onmessage = ({ data }) => {
      if (data.error) this.close(new Error(data.error));
      else this.#pending?.resolve(data.result);
    };
  }

  // 同じアプリを何度も起動する場合、実行ファイルと本体のインスタンスは一度だけ用意する。
  // 同時に動かすときは別の GuestApp を使う。
  async run({ signal, ...options } = {}) {
    signal?.throwIfAborted();
    if (!this.#worker) throw new Error("閉じたアプリ");
    if (this.#pending) throw new Error("実行中のアプリ");
    const cancel = () => this.close(signal.reason);
    try {
      return await new Promise((resolve, reject) => {
        this.#pending = { resolve, reject };
        signal?.addEventListener("abort", cancel, { once: true });
        this.#worker.postMessage({ ...this.#source, options });
        this.#source = undefined;
      });
    } finally {
      signal?.removeEventListener("abort", cancel);
      this.#pending = undefined;
    }
  }

  close(reason = new DOMException("アプリを閉じた", "AbortError")) {
    this.#worker?.terminate();
    this.#worker = undefined;
    this.#source = undefined;
    this.#pending?.reject(reason);
  }
}

// 一回だけ実行する呼び口。正常終了でも Worker を解放する。
export async function runGuest(module, image, options) {
  options?.signal?.throwIfAborted();
  const app = new GuestApp(module, image);
  try {
    return await app.run(options);
  } finally {
    app.close();
  }
}
