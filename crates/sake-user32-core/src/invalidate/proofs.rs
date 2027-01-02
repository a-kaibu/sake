//! 逆さの矩形の、任意の座標についての性質。

use sake_geom::Rect;
use sake_raster::gdi::region::Area;

use super::{update_sides, upright};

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

/// GetUpdateRect の長方形: 任意の四つの辺で、収まれば同じ値、一つでも 32 ビットを超えれば断り、空の領域は 0 が四つ。
#[kani::proof]
#[kani::unwind(33)]
fn user_update_sides() {
    let [left, top, right, bottom]: [i64; 4] = kani::any();
    let narrow = |value: i64| value >= i64::from(i32::MIN) && value <= i64::from(i32::MAX);
    match update_sides(Some(Area { left, top, right, bottom })) {
        Some(sides) => assert_eq!(sides.map(i64::from), [left, top, right, bottom]),
        None => assert!(!(narrow(left) && narrow(top) && narrow(right) && narrow(bottom))),
    }
    assert_eq!(update_sides(None), Some([0; 4]));
}

/// RedrawWindow は隠れたウィンドウの全体への三つの旗だけを通す。任意の旗。
#[kani::proof]
#[kani::unwind(1)]
fn user_redraw_hidden() {
    let (visible, whole, flags): (bool, bool, u32) = (kani::any(), kani::any(), kani::any());
    let measured = super::redraws_nothing(visible, whole, flags);
    assert_eq!(measured, !visible && whole && (flags == 5 || flags == 0x485 || flags == 0x585));
}
