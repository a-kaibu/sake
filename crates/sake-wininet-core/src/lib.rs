//! wininet の計算。
//!
//! この crate は `sake` を引かない。ゲストのメモリは `sake-winapi` の口だけで読み書きするので、試験はゲストを動かさずに済む。
//! 表の行と、状態を借りるビューは `sake-services` の wininet にある。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod crack;
