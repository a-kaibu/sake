//! GDI+ の線の端 (GpCustomLineCap と GpAdjustableArrowCap) の関数。道から作れるかと矢じりの形の規則は [`sake_gdiplus_rules::cap`] にある。
//!
//! どの関数も最後のエラーを変えない (guest/gdipcap.golden)。

pub mod calls;
