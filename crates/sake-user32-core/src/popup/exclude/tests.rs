//! 避ける長方形のある置き場所の性質。

use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};

use super::{Bounds, overlaps, place};
use crate::popup::{TPM_VERTICAL, request, request_ex, vertical};
use crate::popup::{Across, Anchor, Down};

const BOUNDS: Bounds = Bounds { screen: Size { width: 1024, height: 768 }, work_bottom: 728 };
const MENU: Size<i32> = Size { width: 127, height: 50 };

fn anchor(x: i32, y: i32, across: Across, down: Down) -> Anchor {
    Anchor { at: Point { x, y }, across, down }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 返す場所は画面に入り、避ける長方形と重ならない。
    #[test]
    fn the_menu_stays_on_screen_and_out_of_the_area(x in 0i32..1024, y in 0i32..768, right in any::<bool>(), bottom in any::<bool>(), vertical in any::<bool>(), area in (-100i32..1100, -100i32..800, -5i32..900, -5i32..600)) {
        let (left, top, width, height) = area;
        let area = Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let anchor = anchor(x, y, if right { Across::Right } else { Across::Left }, if bottom { Down::Bottom } else { Down::Top });
        if let Ok(at) = place(anchor, MENU, BOUNDS, (area, vertical)) {
            prop_assert!(BOUNDS.holds(at, MENU, BOUNDS.floor(y)));
            prop_assert!(!overlaps(at, MENU, area));
        }
    }
}

/// 測った置き方 (guest/menuex.golden の below・below_vertical・edge_left)。
#[test]
fn the_measured_places_are_reproduced() {
    let area = |x: i32, y: i32, left, top, right, bottom| Rect { left: x + left, top: y + top, right: x + right, bottom: y + bottom };
    let below = area(300, 300, -10, 10, 40, 30);
    assert_eq!(place(anchor(300, 300, Across::Left, Down::Top), MENU, BOUNDS, (below, false)), Ok(Point { x: 340, y: 300 }));
    assert_eq!(place(anchor(300, 300, Across::Left, Down::Top), MENU, BOUNDS, (below, true)), Ok(Point { x: 300, y: 330 }));
    let left = area(60, 300, -80, -10, 10, 60);
    assert_eq!(place(anchor(60, 300, Across::Right, Down::Top), MENU, BOUNDS, (left, false)), Ok(Point { x: 70, y: 300 }));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// TPM_VERTICAL は動かす向きだけを決め、他の意味は変えない。
    #[test]
    fn the_vertical_flag_only_picks_the_direction(flags in 0u32..0x200, x in any::<i32>(), y in any::<i32>()) {
        let at = Point { x, y };
        prop_assert_eq!(request_ex(flags, at), request(flags & !TPM_VERTICAL, at));
        prop_assert_eq!(request_ex(flags | TPM_VERTICAL, at), request_ex(flags, at));
        prop_assert!(vertical(flags | TPM_VERTICAL));
    }
}
