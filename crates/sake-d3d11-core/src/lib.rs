//! Direct3D 11 の計算と状態。
//!
//! この crate は `sake` を引かない。ゲストのメモリ・時計・画面は名指せず、受けた値から答えを作るだけなので、試験はゲストを動かさずに
//! 済む。ゲストの引数を読み、答えを書き戻すのは `sake-dxgi` である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod address;
pub mod cases;
pub mod clear;
pub mod compute;
pub mod context_state;
pub mod copy;
pub mod describe;
pub mod device;
pub mod draw;
pub mod dxbc;
pub mod faces;
pub mod features;
pub mod formats;
pub mod gate;
#[cfg(test)]
mod inputs;
pub mod layout;
pub mod linkage;
pub mod lives;
pub mod map;
pub mod mips;
pub mod modes;
pub mod object;
pub mod pipeline;
pub mod private;
#[cfg(kani)]
mod proofs;
pub mod query;
pub mod refusal;
pub mod raster;
pub mod recording;
pub mod resource;
pub mod sharing;
pub mod states;
pub mod ten;
pub mod unit;
pub mod vertices;
pub mod view;
pub mod watches;
