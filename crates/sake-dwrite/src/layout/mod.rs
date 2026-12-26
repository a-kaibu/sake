//! 文字のレイアウト (IDWriteTextLayout) の計算: 両端揃え・位置合わせ・範囲ごとの書式。文字の分割と行分けは `sake-dwrite-core`。ゲストのメモリと書体のファイルに触れない。

pub(super) mod measured;
pub(super) mod shelf;
pub(super) use sake_dwrite_core::snap;
pub(super) mod spans;
pub(super) mod state;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
