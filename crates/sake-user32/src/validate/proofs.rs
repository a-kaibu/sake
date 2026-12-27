//! 逆さの矩形の、任意の座標についての性質。

use super::{upright};
use sake_gdi32::surface::Area;
use crate::Rect;

/// 任意の矩形: 辺を入れ替えた範囲はいつも正しい向きで、端は元の座標のまま。向きの正しい矩形は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn user_upright_rect() {
    let given = Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    let area = upright(given);
    assert!(area.left <= area.right && area.top <= area.bottom);
    assert_eq!(area.left + area.right, i64::from(given.left) + i64::from(given.right));
    assert_eq!(area.top + area.bottom, i64::from(given.top) + i64::from(given.bottom));
    assert!(given.left > given.right || area.left == i64::from(given.left));
    assert!(given.top > given.bottom || area.top == i64::from(given.top));
}

/// 任意の範囲と 32 ビットの差: 点がずらした範囲にあるのは、差を引いた点が元の範囲にあるとき。
#[kani::proof]
#[kani::unwind(1)]
fn user_shifted_area() {
    let side = || i64::from(kani::any::<i32>());
    let (area, by, (x, y)) = (Area { left: side(), top: side(), right: side(), bottom: side() }, (side(), side()), (side(), side()));
    let moved = area.shift(sake_geom::Point { x: by.0, y: by.1 });
    let inside = |area: Area, x: i64, y: i64| area.left <= x && x < area.right && area.top <= y && y < area.bottom;
    assert_eq!(inside(moved, x, y), inside(area, x - by.0, y - by.1));
}
