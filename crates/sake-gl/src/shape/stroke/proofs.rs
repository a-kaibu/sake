//! 線の歩みの Kani の証明。

use super::{Stroke, Width};
use crate::shape::grid::Sub;

/// 歩みは、見える範囲の中で、描き始めから描き終わりの手前までの画素の全て。
#[kani::proof]
#[kani::unwind(1)]
fn gl_shape_steps() {
    let (from, to, start, end, at): (i32, i32, u32, u32, i32) = kani::any();
    let step = if kani::any() { 1i64 } else { -1 };
    let stroke = Stroke { upright: kani::any(), ends: [Sub(0); 2], step, from: i64::from(from), to: i64::from(to), length: 256, drift: 0, across: 0, width: Width::Pair };
    let (at, visible) = (i64::from(at), i64::from(start)..i64::from(end));
    let on_line = if step > 0 { stroke.from <= at && at < stroke.to } else { stroke.to < at && at <= stroke.from };
    assert!(stroke.steps(visible.clone()).contains(&((at - stroke.from) * step)) == (on_line && visible.contains(&at)));
}
