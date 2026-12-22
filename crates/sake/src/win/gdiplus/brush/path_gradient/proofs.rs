//! 道のグラデーションの塗り方の番号と囲む色の、全ての値についての性質。

use super::rules::PathGradient;
use crate::win::gdiplus::brush::blend::Blend;
use crate::win::gdiplus::matrix::Matrix;
use crate::win::gdiplus::objects::Point;
use crate::win::gdiplus::real::Real;

/// 塗り方が `wrap` で、囲む色が `surround` の筆。
fn with_colors(wrap: u32, surround: Vec<u32>) -> PathGradient {
    let zero = Real::ZERO;
    PathGradient { rect: [zero; 4], center: Point { x: zero, y: zero }, color: 0, surround, matrix: Matrix::IDENTITY, gamma: 0, wrap, focus: [zero; 2], blend: Blend::One(Real::ONE) }
}

/// 替えるのは 4 までの番号で、5 からは前の番号のまま。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_path_gradient_wraps() {
    let (before, wrap): (u32, u32) = (kani::any(), kani::any());
    let mut brush = with_colors(before, Vec::new());
    brush.rewrap(wrap);
    assert!(brush.wrap == if wrap <= 4 { wrap } else { before });
}

/// 四つの点の筆に、一つから四つの色を渡す: 足りない点は終わりの色になり、答える数より後の色は、その数の終わりの色と同じで、
/// その一つ前の色とは違う。
#[kani::proof]
#[kani::unwind(6)]
fn gdiplus_path_gradient_colors() {
    let given: [u32; 4] = kani::any();
    let count: usize = kani::any();
    kani::assume(count >= 1 && count <= 4);
    let mut brush = with_colors(0, vec![0; 4]);
    brush.surround_with(&given[..count]);
    let at: usize = kani::any();
    kani::assume(at < 4);
    assert!(brush.surround.len() == 4 && brush.surround[at] == given[if at < count { at } else { count - 1 }]);
    let told = brush.told_colors() as usize;
    assert!(told >= 1 && told <= count);
    assert!(at < told || brush.surround[at] == brush.surround[told - 1]);
    assert!(told == 1 || brush.surround[told - 1] != brush.surround[told - 2]);
}
