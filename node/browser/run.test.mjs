import assert from "node:assert/strict";
import test from "node:test";
import { GuestApp, runGuest } from "./run.mjs";

test("開始前の中断では Worker を作らない", async () => {
  const reason = new Error("中断");
  await assert.rejects(runGuest(null, null, { signal: AbortSignal.abort(reason) }), (error) => error === reason);
});

test("中断と応答のどちらでも専用の Worker を一度だけ止める", async () => {
  const previous = globalThis.Worker;
  const stopped = [];
  globalThis.Worker = class {
    postMessage({ image }) {
      this.image = image;
      if (image === "ok") this.onmessage({ data: { result: 42 } });
      if (image === "error") this.onmessage({ data: { error: "読めない" } });
    }
    terminate() { stopped.push(this.image); }
  };
  try {
    const control = new AbortController();
    const running = runGuest(null, "wait", { signal: control.signal });
    control.abort();
    await assert.rejects(running, { name: "AbortError" });
    await assert.rejects(runGuest(null, "error"), /読めない/);
    assert.equal(await runGuest(null, "ok"), 42);
    assert.deepEqual(stopped, ["wait", "error", "ok"]);
  } finally {
    if (previous === undefined) delete globalThis.Worker;
    else globalThis.Worker = previous;
  }
});

test("同時実行を拒み、二度目は実行ファイルを送らず、閉じると待機中の実行も止まる", async () => {
  const previous = globalThis.Worker;
  const messages = [];
  globalThis.Worker = class {
    postMessage(message) {
      messages.push(message);
      if (messages.length === 1) this.onmessage({ data: { result: 42 } });
    }
    terminate() {}
  };
  const app = new GuestApp("wasm", "exe");
  try {
    assert.equal(await app.run(), 42);
    const next = app.run({ codepage: 932 });
    await assert.rejects(app.run(), /実行中/);
    app.close();
    await assert.rejects(next, { name: "AbortError" });
    await assert.rejects(app.run(), /閉じたアプリ/);
    assert.deepEqual(messages, [{ module: "wasm", image: "exe", options: {} }, { options: { codepage: 932 } }]);
  } finally {
    app.close();
    if (previous === undefined) delete globalThis.Worker;
    else globalThis.Worker = previous;
  }
});

test("Worker が要求を読み取れなければ、待っている実行を拒んでアプリを閉じる", async () => {
  const previousWorker = globalThis.Worker;
  const previousSelf = globalThis.self;
  let stopped = 0;
  globalThis.self = {};
  globalThis.Worker = class {
    postMessage() {
      // 送信には成功し、受け取る Worker 側だけで messageerror が起きる。
      self.postMessage = (data) => this.onmessage({ data });
      self.onmessageerror(new MessageEvent("messageerror"));
    }
    terminate() { stopped++; }
  };
  try {
    await import("./worker.mjs");
    const app = new GuestApp(null, null);
    await assert.rejects(app.run(), /要求を読み取れない/);
    await assert.rejects(app.run(), /閉じたアプリ/);
    assert.equal(stopped, 1);
  } finally {
    if (previousSelf === undefined) delete globalThis.self;
    else globalThis.self = previousSelf;
    if (previousWorker === undefined) delete globalThis.Worker;
    else globalThis.Worker = previousWorker;
  }
});
