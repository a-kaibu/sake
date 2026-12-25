//! 文字のレイアウト (IDWriteTextLayout) の計算: 折り返しの機会・行分け・範囲ごとの書式。ゲストのメモリと書体のファイルに触れない。

pub(super) mod breaks;
pub(super) mod compositions;
pub(super) mod grains;
pub(super) mod justify;
pub(super) mod levels;
pub(super) mod marks;
pub(super) mod measured;
pub(super) mod place;
pub(super) mod scripts;
pub(super) mod shelf;
pub(super) mod snap;
pub(super) mod spans;
pub(super) mod state;
pub(super) mod wrap;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
