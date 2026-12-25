//! d3dx9 の計算の関数: 行列・ベクトル・平面・四元数・色。
//!
//! 計算は値から値への純粋な関数として `sake-d3dx9-core` に在り、ここはゲストの引数を読んで答えを書き戻すだけをする。

pub(super) mod api;
#[cfg(kani)]
mod proofs;
mod target;
