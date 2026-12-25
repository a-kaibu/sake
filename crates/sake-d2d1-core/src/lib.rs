//! Direct2D の、値を受けて値を返す判定と計算。
//!
//! ゲストのメモリも実行の文脈も知らない。`sake-dxgi` の d2d1 が引数を読み、ここで答えを決め、結果を書く。

#[cfg(kani)]
mod proofs;
pub mod straight;
pub mod surface;

/// E_INVALIDARG。
pub const E_INVALIDARG: u32 = 0x8007_0057;
/// WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。
pub const UNSUPPORTED_FORMAT: u32 = 0x8898_2F80;

/// 測っていないので答えを決めない組の、測っていないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 面の結び付けと作り。
    Surface,
    /// 画素の形式と透けの扱い。
    Format,
    /// 種類・使い方・選択肢。
    Options,
}
