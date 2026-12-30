//! LOGFONT の高さと太さの、全ての値についての性質。

use super::logfont::{em_of, is_bold};
use crate::font::machine::Selected;

/// 太字の境は 550 で、400 より 2^31 以上小さい太さは、符号が替わって太字になる。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_logfont_weights() {
    let weight: i32 = kani::any();
    let difference = i64::from(weight) - 400;
    assert!(is_bold(weight.cast_unsigned()) == (difference > 150 || difference < -0x8000_0000));
}

/// 測った高さの em は高さの大きさで、測っていない高さは、全ての高さを測った族には無い。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_logfont_heights() {
    let height: i32 = kani::any();
    let default_em: Option<u32> = kani::any();
    let whole = default_em.is_some();
    let size = i64::from(height).abs();
    match em_of(height.cast_unsigned(), default_em) {
        Selected::Of(em) if whole => assert!(i64::from(em) == if size == 0 { i64::from(default_em.unwrap()) } else { size.max(2) } && size < 0x1_0000 && size != 0x8000),
        Selected::Of(em) => assert!(i64::from(em) == size && height <= -3 && height >= -0x7fff),
        Selected::Refused => assert!(whole && (size == 0x8000 || size >= 0x1_0000)),
        Selected::Unmeasured => assert!(!whole && (height > -3 || height < -0x7fff)),
    }
}
