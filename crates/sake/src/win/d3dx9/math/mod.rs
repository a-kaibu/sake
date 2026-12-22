//! d3dx9 の計算の関数: 行列・ベクトル・平面・四元数・色。
//!
//! 規則は値から値への純粋な関数で、計算の順と丸めの回数まで Windows の d3dx9_35 と同じにする (guest/dxmath.golden、近似の命令を使うものは
//! guest/dxnear.golden)。答えは CPU の逆数の近似の命令と、スレッドの x87 の制御語で変わるので、数は [`float`] の二つの型で書く。

pub(super) mod api;
pub(super) mod float;
mod matrix;
mod plane;
mod projection;
#[cfg(kani)]
mod proofs;
mod rotation;
mod target;
mod vector;
