//! GDI+ の行列 (GpMatrix) の関数。計算は [`sake_gdiplus_rules::matrix`] にある。
//!
//! 起きていないことを確かめるのは新しく作る四つの形 (GdipCreateMatrix・2・3・3I) だけで、終了は全ての行列を消す (残ったポインタを使うと
//! Windows では落ちる)。どの関数も最後のエラーを変えない (guest/gdipmat.golden)。

pub mod calls;
