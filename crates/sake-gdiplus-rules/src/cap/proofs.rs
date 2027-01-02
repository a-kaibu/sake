//! 端の番号 (`LineCap`) と矢じりの値の替え方 (`Arrow::with`)、作ったときの値 (`Cap::plain`) の、全ての値についての性質。

use crate::arithmetic::Arithmetic;
use super::{Arrow, Cap, LineCap, Part, Shape};
use sake_vector::real::Real;

/// 受け取るのは 0 から 3 だけで、番号に戻すと同じ値になる。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_line_caps() {
    let raw: u32 = kani::any();
    match LineCap::of(raw) {
        Some(cap) => assert!(raw <= 3 && cap.number() == raw),
        None => assert!(raw > 3),
    }
}

/// 同じビットの値は、NaN でなければ何も変えない。変えたときは、渡した値だけがビットのまま入る。
#[kani::proof]
#[kani::unwind(5)]
fn gdiplus_arrow_parts() {
    let [height, width, middle, value]: [Real; 4] = kani::any::<[u32; 4]>().map(Real::from_bits);
    let (filled, state): (u32, u32) = (kani::any(), kani::any());
    let arrow = Arrow { height, width, middle, filled };
    match arrow.with(Part::Height(value)) {
        Some(changed) => assert!(changed == Arrow { height: value, ..arrow } && (value != height || !value.equals(value))),
        None => assert!(value.equals(height)),
    }
    match arrow.with(Part::Width(value)) {
        Some(changed) => assert!(changed == Arrow { width: value, ..arrow }),
        None => assert!(value.equals(width)),
    }
    match arrow.with(Part::Middle(value)) {
        Some(changed) => assert!(changed == Arrow { middle: value, ..arrow }),
        None => assert!(value.equals(middle)),
    }
    match arrow.with(Part::Filled(state)) {
        Some(changed) => assert!(changed == Arrow { filled: state, ..arrow } && state != filled),
        None => assert!(state == filled),
    }
}

/// 道から作った端は、範囲の外の底の端を LineCapFlat とし、引っ込みをビットのまま持ち、他は決まった値になる。写しは同じ端。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_cap_defaults() {
    let (base, inset): (u32, u32) = (kani::any(), kani::any());
    let cap = Cap::plain(base, Real::from_bits(inset));
    assert!(cap.base.number() == if base > 3 { 0 } else { base });
    assert!(cap.inset.bits() == inset && cap.scale == Real::ONE && cap.join == 0);
    assert!(cap.start == LineCap::Flat && cap.end == LineCap::Flat && cap.shape == Shape::Paths);
    assert!(cap.shape.kind() == 0 && cap.copied(Arithmetic::Nearest) == Some(cap));
}
