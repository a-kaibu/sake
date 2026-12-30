//! d3dx9 の行列・ベクトル・平面・四元数・色の計算。
//!
//! この crate は `sake` を引かない。ゲストのメモリ・時計・画面は名指せず、受けた値から答えを作るだけなので、試験はゲストを動かさずに
//! 済む。ゲストの引数を読み、答えを書き戻すのは `sake-d3d12` の `d3dx9` である。
//!
//! 規則は値から値への純粋な関数で、計算の順と丸めの回数まで Windows の d3dx9_35 と同じにする (guest/dxmath.golden、近似の命令を使うものは
//! guest/dxnear.golden)。答えは CPU の逆数の近似の命令と、スレッドの x87 の制御語で変わるので、数は [`sake_float`] の型で書く。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod address;
pub mod bitmap;
pub mod calls;
pub mod cases;
pub mod constants;
pub mod dxt;
pub mod effect;
pub mod fill;
pub mod font;
pub mod image;
pub mod layout;
pub mod load;
pub mod matrix;
pub mod plane;
pub mod profile;
pub mod projection;
#[cfg(kani)]
mod proofs;
pub mod rotation;
pub mod save;
pub mod shader;
pub mod sprite;
pub mod stack;
pub mod texture;
mod unknown;
#[cfg(test)]
mod samples;
pub mod vector;
