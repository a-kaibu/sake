//! gdiplus (GDI+) の処理。
//!
//! この crate は `sake` を引かない。ゲストのメモリも実行の文脈も名指せないので、試験はゲストを動かさずに済む。表の行と、実行の文脈から状態を
//! 借りる関数は `sake-gdiplus` にある。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod attributes;
pub mod block;
pub mod brush;
pub mod cap;
pub mod cases;
pub mod clip;
pub mod effect;
pub mod codecs;
pub mod font;
pub mod format;
pub mod graphics;
pub mod image;
pub mod matrix;
pub mod objects;
pub mod paint;
pub mod reading;
pub mod path;
pub mod pen;
mod points;
pub mod region;
pub mod text;
#[cfg(test)]
mod testing;
