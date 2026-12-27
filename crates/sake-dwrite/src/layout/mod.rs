//! 文字のレイアウト (IDWriteTextLayout) の計算: 両端揃え・位置合わせ・範囲ごとの書式。文字の分割と行分けは `sake-dwrite-core`。ゲストのメモリと書体のファイルに触れない。

pub(super) use sake_dwrite_core::layout::measured;
pub(super) use sake_dwrite_core::shelf;
pub(super) use sake_dwrite_core::snap;
pub(super) use sake_dwrite_core::spans;
pub(super) use sake_dwrite_core::layout::state;

#[cfg(kani)]
mod proofs;
