//! 塗る画素と標本の数の、全ての値についての性質。

use super::{Samples, sample_from};

/// 標本の数は画素の標本の数を超えず、0 でない画素の全てが並びに入り、並びの画素はどれも 0 でない。標本の位置は、一画素に一つなら画素の境に、他は画素の境の半分だけ前から並ぶ。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_covered_samples() {
    let shift: u32 = kani::any();
    kani::assume(shift == 0 || shift == 2 || shift == 3);
    let per = 1i32 << shift;
    let samples = Samples { start: kani::any(), end: kani::any(), per };
    let (at, length): (u32, u32) = (kani::any(), kani::any());
    kani::assume(length <= i32::MAX as u32);
    let count = samples.count(at);
    let pixels = samples.pixels(length);
    assert!(count <= per as u32);
    assert!((count != 0 && at < length) == (pixels.start <= at && at < pixels.end));
    let edge: i32 = kani::any();
    kani::assume((-0x0800_0000..=0x0800_0000).contains(&edge));
    let (first, offset) = (i64::from(sample_from(edge, per)), if per == 1 { 0 } else { i64::from(per) * 8 });
    assert!(first * 16 - offset >= i64::from(edge) * i64::from(per) && (first - 1) * 16 - offset < i64::from(edge) * i64::from(per));
}
