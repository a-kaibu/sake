//! sake-node: sake を Wasm (wasm32-unknown-unknown) にして Node (V8) で動かすホストの Rust 側。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | `imports` | JavaScript (node/sake.mjs) が与える関数。記憶域・時計・コンソール・ブロックの読み込みと呼び出し |
//! | `host` | その上の [`sake::host::Host`] |
//! | `engine` | 翻訳したブロックを V8 で動かす実行器 ([`sake_wasm::dispatch::Engine`]) |
//! | `exports` | JavaScript から呼ぶ関数 (実行、ブロックからの呼び返し) |
//!
//! ブロックのメモリと演算の import は、JavaScript を通して `exports` の呼び返しになる。呼び返しの
//! 間だけ、実行器はゲストのメモリを貸す (`engine` の `Lent`)。全て一つのスレッドで、呼び返しは
//! ブロックの呼び出しの中でだけ起きる。
//!
//! JavaScript の関数は Wasm でだけ在るので、中身は wasm32 でだけ作る。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。sake-lint の flux-scope。
#[cfg(flux)]
extern crate flux_core;

#[cfg(all(target_family = "wasm", not(target_feature = "simd128")))]
compile_error!("sake-node は SIMD の命令で作る: RUSTFLAGS を消すか、-C target-feature=+simd128 を足す (.cargo/config.toml)");

#[cfg(target_family = "wasm")]
mod engine;
#[cfg(target_family = "wasm")]
mod exports;
#[cfg(target_family = "wasm")]
mod host;
#[cfg(target_family = "wasm")]
mod imports;
