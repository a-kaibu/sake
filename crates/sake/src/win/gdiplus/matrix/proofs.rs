//! 行列のポインタの番号 (`next_handle`)・順の番号 (`Order::of`)・要素の並びの、全ての値についての性質。計算のビットは
//! guest/gdipmat.golden の全ての行と `tests` が照らす。

use super::next_handle;
use super::rules::{Matrix, Order};
use crate::win::gdiplus::real::Real;

/// 行列のポインタは NULL でない 8 の倍数で、渡した数が違えば違う。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_matrix_handles_differ() {
    let (one, other): (u32, u32) = (kani::any(), kani::any());
    kani::assume(one != other);
    if let (Some(a), Some(b)) = (next_handle(one), next_handle(other)) {
        assert!(a != 0 && b != 0 && a != b);
        assert!(a % 8 == 0 && b % 8 == 0);
    }
}

/// 順として受け付けるのは 0 と 1 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_matrix_order() {
    let raw: u32 = kani::any();
    match Order::of(raw) {
        Some(Order::Prepend) => assert!(raw == 0),
        Some(Order::Append) => assert!(raw == 1),
        None => assert!(raw > 1),
    }
}

/// 要素の並びから作った行列は、同じ並びをビットのまま返す (NaN でも)。
#[kani::proof]
#[kani::unwind(7)]
fn gdiplus_matrix_elements() {
    let bits: [u32; 6] = kani::any();
    let elements = bits.map(Real::from_bits);
    assert!(Matrix::of(elements).elements() == elements);
}
