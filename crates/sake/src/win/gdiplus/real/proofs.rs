//! NaN になった四則の答え (`settle`) の、全てのビット列についての性質。

use super::{INDEFINITE, QUIET, Real, settle};

/// 答えが NaN なら、初めの NaN のオペランドを静かにした数か不定値で、必ず静かな NaN。答えが NaN でなければそのまま。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_nan_operands() {
    let (a, b, result) = (Real(kani::any()), Real(kani::any()), f32::from_bits(kani::any()));
    let settled = settle(a, b, result);
    let (first, second) = (f32::from_bits(a.0).is_nan(), f32::from_bits(b.0).is_nan());
    if !result.is_nan() {
        assert!(settled.0 == result.to_bits());
        return;
    }
    assert!(f32::from_bits(settled.0).is_nan() && settled.0 & QUIET != 0);
    if first {
        assert!(settled.0 | QUIET == a.0 | QUIET);
    } else if second {
        assert!(settled.0 | QUIET == b.0 | QUIET);
    } else {
        assert!(settled == INDEFINITE);
    }
}
