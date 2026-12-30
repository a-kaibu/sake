//! GDI+ の文字の並べ方 (GpStringFormat) の関数。値の規則は [`sake_gdiplus_rules::format`] にある。
//!
//! Windows は NULL の並べ方を確かめない関数で NULL を読み書きして落ちるので、[`crate::cases::GdiplusCase::NullFormat`] で止める。どの関数も最後の
//! エラーを変えない (guest/gdipfmt.golden)。

pub mod calls;
