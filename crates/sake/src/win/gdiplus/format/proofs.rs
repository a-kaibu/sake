//! 文字の並べ方の番号とタブの位置の、全ての値についての性質。

use super::rules::{Format, numbered};
use crate::win::gdiplus::real::Real;
use crate::win::gdiplus::status::Status;

/// 受け取るのは最大までの番号だけで、番号は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_format_numbers() {
    let (value, last): (u32, u32) = (kani::any(), kani::any());
    match numbered(value, last) {
        Ok(kept) => assert!(kept == value && value <= last),
        Err(status) => assert!(status == Status::InvalidParameter && value > last),
    }
}

/// 三つの値のどれかが 0 より小さければ拒んで何も変えない。他は全てのビットが残る。
#[kani::proof]
#[kani::unwind(4)]
fn gdiplus_format_stops() {
    let [first, one, two] = [kani::any(), kani::any(), kani::any()].map(Real::from_bits);
    let mut format = Format::new(0);
    let low = first.below(Real::ZERO) || one.below(Real::ZERO) || two.below(Real::ZERO);
    match format.set_stops(first, vec![one, two]) {
        Ok(()) => assert!(!low && format.first_stop.bits() == first.bits() && format.stops[0].bits() == one.bits() && format.stops[1].bits() == two.bits()),
        Err(status) => assert!(low && status == Status::NotImplemented && format.stops.is_empty() && format.first_stop.bits() == 0),
    }
    let kept = format.stops.len();
    assert!(format.set_stops(first, Vec::new()) == Ok(()) && format.stops.len() == kept);
}
