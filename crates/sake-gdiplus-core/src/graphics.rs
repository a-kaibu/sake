//! 描く先 (GpGraphics) の処理。
//!
//! 状態と規則は [`sake_gdiplus_rules::graphics`] にある。[`calls`] はゲストの引数を確かめて、描く先の表とゲストのメモリを読み書きする。
//! どの関数も最後のエラーを変えない (guest/gdipgfx.golden)。

pub mod calls;
pub mod create;
