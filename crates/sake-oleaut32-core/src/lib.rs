//! oleaut32 の計算と状態。
//!
//! この crate は `sake` を引かない。ゲストのメモリは名指せず、受けた値から答えを作るだけなので、試験はゲストを動かさずに済む。
//! ゲストの引数を読み、答えを書き戻すのは `sake-oleaut32` である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod address;
pub mod arithmetic;
pub mod bmp;
pub mod bstr;
pub mod cases;
pub mod change;
pub mod compare;
pub mod descriptor;
pub mod errand;
pub mod holding;
pub mod jpeg;
pub mod picture;
pub mod kind;
pub mod layout;
pub mod pixels;
pub mod render;
pub mod safearray;
pub mod strings;
pub mod variant;
#[cfg(test)]
mod fixture;
