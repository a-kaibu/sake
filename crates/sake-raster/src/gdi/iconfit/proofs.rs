//! アイコンの伸縮の証明。

use super::{Along, blend, centred};

/// 画素の中央を選ぶ位置は、元の中。
#[kani::proof]
fn centred_positions_stay_in_the_source() {
    let (source, to, o): (u8, u8, u8) = (kani::any(), kani::any(), kani::any());
    kani::assume(source >= 1 && o < to);
    assert!(centred(usize::from(o), Along { source: usize::from(source), to: usize::from(to) }) < usize::from(source));
}

/// 混ぜた値は、二つの値の大きい方を超えない。
#[kani::proof]
fn blends_never_overshoot() {
    let (a, b, f, apart): (u8, u8, u16, bool) = (kani::any(), kani::any(), kani::any(), kani::any());
    assert!(blend(a, b, u32::from(f), apart) <= a.max(b));
}
