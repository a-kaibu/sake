//! 絵の色から選ぶパレットの Kani の証明。

use super::{CELLS, cell, mean};

/// 升目の番目は表の中にあり、番目から三つの段が戻る。
#[kani::proof]
#[kani::unwind(1)]
fn cells_are_apart() {
    let (red, green, blue): (u8, u8, u8) = kani::any();
    kani::assume(red < 32 && green < 32 && blue < 32);
    let at = cell(red, green, blue);
    assert!(at < CELLS);
    assert!((at >> 10, at >> 5 & 31, at & 31) == (usize::from(red), usize::from(green), usize::from(blue)));
}

/// 32 段は 0 から 255 へ、最も近い整数に広がる。重みが無ければ 0。
#[kani::proof]
#[kani::unwind(1)]
fn levels_widen_to_bytes() {
    let (level, weight): (u8, u8) = kani::any();
    kani::assume(level < 32 && weight > 0);
    let shown = u32::from(mean(u64::from(level) * u64::from(weight), u64::from(weight)));
    let exact = u32::from(level) * 255;
    assert!((shown * 31).abs_diff(exact) * 2 <= 31);
    assert!(mean(u64::from(level), 0) == 0);
}
