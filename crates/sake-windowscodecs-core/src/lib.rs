//! windowscodecs (WIC) の計算と状態。
//!
//! この crate は `sake` を引かない。ゲストのメモリも実行の文脈も名指せないので、試験はゲストを動かさずに済む。ゲストの引数を読み、
//! 拒みを HRESULT にし、答えを書き戻すのは `sake-windowscodecs` である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

mod answering;
#[cfg(test)]
mod testing;
pub mod bitmap;
pub mod buffer;
pub mod cases;
pub mod color;
pub mod converting;
pub mod decoder;
pub mod encoder;
pub mod factory;
pub mod foreign;
pub mod format;
pub mod frame;
pub mod grid;
mod guestly;
pub mod holds;
pub mod incoming;
pub mod info;
pub mod listed;
pub mod lock;
pub mod making;
pub mod mapping;
pub mod metadata;
pub mod object;
pub mod palette;
pub mod proxy;
#[cfg(kani)]
mod proofs;
pub mod pulled;
pub mod rect;
pub mod sampling;
pub mod scaling;
pub mod refusal;
pub mod relay;
pub mod seek;
pub mod shorts;
pub mod shrunk;
pub mod source;
pub mod stream;
pub mod turned;
pub mod turning;
pub mod words;
