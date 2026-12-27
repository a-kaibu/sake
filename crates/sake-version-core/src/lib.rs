//! version の版の情報の計算。
//!
//! この crate は `sake` を引かない。ゲストのメモリもファイルも名指せず、版の情報の資源のバイトと番号から答えを作るだけである。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod answers;
pub mod places;
pub mod tree;
