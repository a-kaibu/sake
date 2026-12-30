//! imagehlp の計算。
//!
//! この crate は `sake` を引かない。ゲストのメモリも実行の文脈も名指せず、像のバイトから答えを作るだけである。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod calls;
pub mod cases;
pub mod cert;
pub mod checksum;
pub mod digest;
mod header;
pub mod tree;
