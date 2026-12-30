//! Direct3D 8 と 9 の計算と状態。
//!
//! この crate は `sake` を引かない。ゲストのメモリ・時計・画面は名指せず、受けた値から答えを作るだけなので、試験はゲストを動かさずに
//! 済む。ゲストの引数を読み、答えを書き戻すのは `sake-d3d9` である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod common;
pub mod d3d8;
pub mod d3d9;
#[cfg(test)]
mod testing;
