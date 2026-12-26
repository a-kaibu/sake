//! cabinet の計算。
//!
//! この crate は `sake` を引かない。ゲストのメモリは名指せず、受けた値から答えを作るだけなので、試験はゲストを動かさずに済む。
//! ゲストの関数を呼び、答えを書き戻すのは `sake_services::cabinet` である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod block;
pub mod copy;
pub mod header;
pub mod lzx;
