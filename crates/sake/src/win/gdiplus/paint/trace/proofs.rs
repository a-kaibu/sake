//! 一画素の太さの線の、整数の計算の性質。

use super::{Walk, center, in_diamond};

/// 近い画素の中心は 16 の倍数で、位置から半画素より離れない。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_trace_centers() {
    let at: i32 = kani::any();
    let gap = at.wrapping_sub(center(at));
    assert!(center(at) & 15 == 0 && -8 < gap && gap <= 8);
}

/// 菱形は半画素より狭い差を全て含み、境の四つの角のうち二つだけを含む。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_trace_diamond() {
    let (along, aside): (i32, i32) = (kani::any(), kani::any());
    let away = i64::from(along).abs() + i64::from(aside).abs();
    assert!(in_diamond(along, aside) == (away < 8 || (along, aside) == (8, 0) || (along, aside) == (0, 8)));
}

/// 一歩で短い向きへ動くのは一画素までで、終わりの画素を越えない。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_trace_steps() {
    let (aside, end): (i16, i16) = (kani::any(), kani::any());
    let turn = if kani::any() { 1 } else { -1 };
    let (aside, end) = (i32::from(aside), i32::from(end));
    let mut walk = Walk { aside, end, error: kani::any(), gain: kani::any(), whole: kani::any(), turn };
    let moves = walk.error.wrapping_add(walk.gain) > 0;
    let stopped = walk.step();
    let left = (end - aside) * turn;
    assert!(stopped == (moves && left <= 0));
    assert!(walk.aside == if !moves { aside } else if left <= 0 { end } else { aside + turn });
}
