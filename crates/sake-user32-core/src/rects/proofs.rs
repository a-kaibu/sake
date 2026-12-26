//! RECT の平行移動と拡大の、任意の値で成り立つ性質の証明。

use sake_geom::{Point, Rect};

use super::{inflate, offset};

/// a と b の正確な差の下位 32 ビットを非負の値で返す。
fn displacement(a: i32, b: i32) -> i64 {
    (i64::from(a) - i64::from(b)) & 0xffff_ffff
}

/// 32 ビットで回る各軸の変位。右・下は共通、左・上だけが反対方向。
#[kani::proof]
#[kani::unwind(1)]
fn user_rect_displacements() {
    let [l, t, r, b, dx, dy]: [i32; 6] = kani::any();
    let rect = Rect { left: l, top: t, right: r, bottom: b };
    let by = Point { x: dx, y: dy };
    let Rect { left: x0, top: y0, right: x1, bottom: y1 } = offset(rect, by);
    let Rect { left: a0, top: b0, right: a1, bottom: b1 } = inflate(rect, by);
    let (x, y) = (i64::from(dx.cast_unsigned()), i64::from(dy.cast_unsigned()));
    assert_eq!((displacement(x0, l), displacement(y0, t)), (x, y));
    assert_eq!((displacement(x1, r), displacement(y1, b)), (x, y));
    assert_eq!((displacement(l, a0), displacement(t, b0)), (x, y));
    assert_eq!((x1, y1), (a1, b1));
}
