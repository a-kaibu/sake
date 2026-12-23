//! シェーダーで塗る三角形: 命令の解読、頂点と画素の計算、テクスチャの標本、深さと混ぜ。
//!
//! 装置にも状態にも依らない規則だけを持つ。Direct3D の結び付けは [`super::d3d11`] が [`paint::Draw`] に写す。

pub(in crate::win) mod contents;
pub(in crate::win) mod math;
pub(in crate::win) mod mesh;
pub(in crate::win) mod output;
pub(in crate::win) mod paint;
pub(in crate::win) mod program;
mod run;
pub(in crate::win) mod texture;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
