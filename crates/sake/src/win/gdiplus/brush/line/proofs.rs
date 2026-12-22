//! 線のグラデーションの番号・頂の場所・短い並びの、全ての値についての性質。

use super::rules::{Line, mode_angle, wraps};
use crate::win::gdiplus::brush::blend::{Blend, Focus};
use crate::win::gdiplus::matrix::Matrix;
use crate::win::gdiplus::real::Real;
use crate::win::gdiplus::status::Status;

/// 作る関数も替える関数も 4 (WrapModeClamp) だけを拒む。替えるのは 3 までの番号で、5 からは前の番号のまま。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_line_wraps() {
    let (before, wrap): (u32, u32) = (kani::any(), kani::any());
    assert!(wraps(wrap) == (wrap != 4));
    let mut line = Line { rect: [Real::ZERO; 4], matrix: Matrix::IDENTITY, colors: [0; 2], gamma: 0, wrap: before, blend: Blend::One(Real::ONE) };
    match line.rewrap(wrap) {
        Ok(()) => assert!(wrap != 4 && line.wrap == if wrap < 4 { wrap } else { before }),
        Err(status) => assert!(wrap == 4 && status == Status::InvalidParameter && line.wrap == before),
    }
}

/// 形の番号は 0 から 3 だけで、45 度の倍数になる。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_line_modes() {
    let mode: u32 = kani::any();
    match mode_angle(mode) {
        Some(angle) => assert!(mode <= 3 && angle == [Real::ZERO, Real::from_int(90), Real::from_int(45), Real::from_int(135)][mode as usize]),
        None => assert!(mode > 3),
    }
}

/// 頂の場所と高さは 0 から 1 までか NaN だけを受け取る。NaN と 0 は始め、1 は終わり。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_line_focus() {
    let (focus, scale) = (Real::from_bits(kani::any()), Real::from_bits(kani::any()));
    let outside = |value: Real| value.below(Real::ZERO) || Real::ONE.below(value);
    let within = Real::ZERO.below(focus) && focus.below(Real::ONE);
    match Focus::of(focus, scale) {
        Ok(Focus::Start) => assert!(!outside(scale) && !outside(focus) && !within && !focus.equals(Real::ONE)),
        Ok(Focus::End) => assert!(!outside(scale) && focus.equals(Real::ONE)),
        Ok(Focus::Within) => assert!(!outside(scale) && within),
        Err(status) => assert!(status == Status::InvalidParameter && (outside(focus) || outside(scale))),
    }
}

/// 空の並びはどちらの混ぜ方にもならず、一つの並びは位置を捨てた係数になるが、色の並びにはならない。
#[kani::proof]
#[kani::unwind(3)]
fn gdiplus_line_short_blends() {
    let (value, place): (u32, u32) = (kani::any(), kani::any());
    assert!(Blend::of_factors(Vec::new()) == Err(Status::InvalidParameter));
    assert!(Blend::of_colors(Vec::new()) == Err(Status::InvalidParameter));
    let place = Real::from_bits(place);
    assert!(Blend::of_factors(vec![(Real::from_bits(value), place)]) == Ok(Blend::One(Real::from_bits(value))));
    assert!(Blend::of_colors(vec![(value, place)]) == Err(Status::InvalidParameter));
}
