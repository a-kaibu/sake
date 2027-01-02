//! 道 (GpPath) の処理。
//!
//! 点と種類の規則は [`sake_gdiplus_rules::path`] にある。[`calls`] はゲストの引数を確かめて、道の表とゲストのメモリを読み書きする。
//! どの関数も最後のエラーを変えない (guest/gdippath.golden)。

pub mod bounds;
pub mod calls;
pub mod edit;
