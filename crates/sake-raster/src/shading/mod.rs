//! シェーダーで塗る三角形: 命令の解読、頂点と画素の計算、テクスチャの標本、深さと混ぜ。
//!
//! 装置にも状態にも依らない規則だけを持つ。Direct3D の結び付けは d3d11 が [`paint::Draw`] に写す。

pub mod bias;
pub mod compute;
pub mod contents;
pub mod element;
pub mod indices;
pub mod math;
pub mod mesh;
pub mod output;
pub mod paint;
pub mod program;
mod run;
mod sizes;
pub mod texture;
mod wave;
mod wire;
pub mod wgsl;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
