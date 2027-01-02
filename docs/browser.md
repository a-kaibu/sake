# Chrome の Worker で実行する

Windows の PE を読み、sake が命令列を Wasm に翻訳し、Chrome の V8 が実行する。テストの PE・ELF・Mach-O をビルドするときは LLVM を使う。ブラウザには実行ファイルと Wasm と JS を渡す。

## 手元で確かめる

リポジトリの頂で次を実行する。Node 24 以上と Chrome が要る (翻訳したブロックがつなぎの表を import するので、古い Node は読み込みがとても遅い。docs/measurements.md)。Chrome が `google-chrome` 以外の名前なら環境変数 `SAKE_CHROME` に実行ファイルを指定する。CI では `sake-ci bench node` が同じ照合を行う。

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked --release -p sake-node --target wasm32-unknown-unknown
cargo run --locked -p sake-testkit --bin sake-guest -- target/browser --browser
node --test node/runtime/jit.test.mjs node/browser/*.test.mjs
node node/browser/check.mjs target/wasm32-unknown-unknown/release/sake_node.wasm target/browser
```

Windows の compute と headless、Linux i386 の echo と Arm64 の cat、Mac x86-64 の plain を実行する。標準出力・標準エラーはバイト単位で照合し、終了コード、参照実行と翻訳実行の命令数、翻訳した関数の初回呼び出しと解放も確かめる。headless は大文字で置いた DATA.TXT を読み、書いたファイルの内容も調べる。

## Android の Chrome

USB デバッグを許可した端末をつなぎ、上のビルドの後で次を実行する。

```sh
adb reverse tcp:3000 tcp:3000
node node/browser/check.mjs target/wasm32-unknown-unknown/release/sake_node.wasm target/browser --serve 3000
```

端末の Chrome で `http://127.0.0.1:3000/` を開く。サーバーは手元のループバックだけで待ち、決めた検体と実行に必要なファイルだけを配る。結果は端末の表と起動した端末側のログに出る。終了時にサーバーを Ctrl+C で止め、`adb reverse --remove tcp:3000` で転送を解除する。

初回の時間には Worker 作成、本体のインスタンス化、実行ファイルの読み込み、翻訳・実行、結果の受け取りを含む。再実行は同じ Worker と本体のインスタンスを使う。どちらも本体の読み込みとコンパイル（ログの `loadMs`）を除く。V8 の最適化や機器の発熱で時間は変わる。値は同一端末で何度か測り、照合の成否と分けて読む。

## 自分のページから呼ぶ

`node/browser` と `node/runtime` の相対位置を保つ。Wasm は `application/wasm` で配る。待機するプログラムのためにページを HTTPS または localhost で開き、`Cross-Origin-Opener-Policy: same-origin` と `Cross-Origin-Embedder-Policy: require-corp` を付ける。

```js
import { GuestApp, runGuest } from "./browser/run.mjs";

const module = await WebAssembly.compileStreaming(fetch("./sake_node.wasm"));
const exe = await (await fetch("./compute.exe")).blob();
const app = new GuestApp(module, exe);
try {
  for (let n = 0; n < 2; n++) {
    const result = await app.run({ codepage: 1252, signal: AbortSignal.timeout(30_000) });
    console.log(result.code, result.report.end, result.stdout);
  }
} finally {
  app.close();
}
```

- 一度だけなら `await runGuest(module, exe, options)` で終了時に Worker を解放する。実行ファイルは File、Blob、Uint8Array が使える。中断か Worker の例外でそのアプリは閉じる。並行して実行するときは別の GuestApp を作る。
- Windows は既定でコードページ 932。標準出力と標準エラーはバイト列で各 4 MiB まで。画面表示や端末の音声出力、キーボード入力の接続はこのホストにはない。
- `files: [["data.txt", bytes]]` で根にファイルを置く。書き込み先はメモリ内で合計 64 MiB まで。階層・大小文字を扱う。移動、コピー、ハードリンクにも対応する。`changes` に終了時に残る書き込み済みファイルを [名前, 内容] の組で返す。名前は階層を 0 で区切った WTF-8、内容は Uint8Array。次の実行には書き込みを引き継がない。
- 静的リンクした Linux の i386・Arm64 は `os: "linux"`、Mac の x86-64 は `os: "mac"` とし、`args` にパスから始まる引数を渡す。Linux では `input` に標準入力のバイト列を渡せる。
- Worker はページの応答性を保つ。信頼できる本体と実行ファイルを使い、アプリに渡すファイルを選ぶ。
