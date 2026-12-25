//! Direct3D 11 の計算と状態。
//!
//! この crate は `sake` を引かない。ゲストのメモリ・時計・画面は名指せず、受けた値から答えを作るだけなので、試験はゲストを動かさずに
//! 済む。ゲストの引数を読み、答えを書き戻すのは `sake-dxgi` である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod clear;
pub mod copy;
pub mod describe;
pub mod draw;
pub mod dxbc;
pub mod formats;
#[cfg(test)]
mod inputs;
pub mod layout;
pub mod map;
pub mod mips;
#[cfg(kani)]
mod proofs;
pub mod resource;
pub mod states;
pub mod unit;
pub mod view;
