//! シートの置き場の性質。

use super::{Area, Edges, Extent, Shown, area_of, framed, moves, sheet, Act, Target, Units};
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn covering_takes_each_larger_side(one in any::<u32>(), other in any::<u32>()) {
        let found = Units(one).covering(Units(other)).0;
        prop_assert_eq!(found & 0xffff, (one & 0xffff).max(other & 0xffff));
        prop_assert_eq!(found >> 16, (one >> 16).max(other >> 16));
    }

    #[test]
    fn buttons_end_at_the_right_edge(width in 0i32..2000, height in 0i32..2000, apply in any::<bool>(), help in any::<bool>()) {
        let found = sheet(Extent { width, height }, Shown { apply, help, icons: false });
        let visible: Vec<_> = found.buttons.iter().filter(|button| button.visible).collect();
        prop_assert_eq!(visible.len(), [true, true, apply, help].iter().filter(|&&flag| flag).count());
        let right = visible.last().map(|button| button.area.x.saturating_add(button.area.size.width));
        prop_assert_eq!(right, Some(found.client.width.saturating_sub(6)));
        let spaced = visible.windows(2).all(|pair| matches!(pair, [a, b] if b.area.x.saturating_sub(a.area.x) == 81));
        prop_assert!(spaced);
        let outside = found.buttons.iter().filter(|button| !button.visible).all(|button| button.area.x == found.client.width);
        prop_assert!(outside);
        prop_assert!(found.page.size.width >= width && found.page.size.height >= height);
    }
}

#[test]
fn the_measured_sheets_are_placed() {
    // Windows 実機 guest/sheetsize.golden (窓の座標から枠の (8, 31) を引いた値)。
    let cases = [
        (Extent { width: 120, height: 65 }, (true, false), (338, 254), [95, 176]),
        (Extent { width: 450, height: 163 }, (true, false), (470, 254), [227, 308]),
        (Extent { width: 225, height: 325 }, (false, false), (338, 394), [176, 257]),
        (Extent { width: 300, height: 195 }, (true, true), (338, 264), [14, 95]),
    ];
    for (template, (apply, help), (width, height), [ok, cancel]) in cases {
        let found = sheet(template, Shown { apply, help, icons: false });
        assert_eq!(found.client, Extent { width, height });
        assert_eq!(found.buttons.map(|button| button.area.x)[..2], [ok, cancel]);
    }
}

proptest! {
    #[test]
    fn edges_become_a_size(left in -1000i32..1000, top in -1000i32..1000, width in 0i32..1000, height in 0i32..1000) {
        let edges = Edges { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        prop_assert_eq!(area_of(edges), Area { x: left, y: top, size: Extent { width, height } });
    }
}

proptest! {
    #[test]
    fn the_frame_is_kept(width in 0i32..1000, height in 0i32..1000, side in 0i32..40, top in 0i32..60) {
        let window = Edges { left: 5, top: 7, right: 205i32.saturating_add(side), bottom: 107i32.saturating_add(top) };
        let inner = Edges { left: 0, top: 0, right: 200, bottom: 100 };
        let found = framed(window, inner, Extent { width, height });
        prop_assert_eq!(found, Extent { width: width.saturating_add(side), height: height.saturating_add(top) });
    }

    #[test]
    fn the_page_is_placed_last(width in 0i32..2000, height in 0i32..2000, help in any::<bool>()) {
        let layout = sheet(Extent { width, height }, Shown { apply: true, help, icons: false });
        let found = moves(&layout, layout.client);
        prop_assert_eq!(found.first().map(|one| one.target), Some(Target::Sheet));
        prop_assert_eq!(found.iter().any(|one| one.act == Act::Hide && one.target == Target::Item(9)), !help);
        prop_assert_eq!(found.iter().rev().take(2).map(|one| one.target).collect::<Vec<_>>(), vec![Target::Page, Target::Item(12320)]);
        prop_assert_eq!(found.last().map(|one| one.act), Some(Act::Raise(layout.page)));
    }
}

proptest! {
    /// 像の一覧のあるシートは、ページから下が 1 下がり、クライアントが 1 高い。
    #[test]
    fn a_picture_row_moves_everything_below_the_tabs_down_by_one(width in 0i32..2000, height in 0i32..2000, apply: bool, help: bool) {
        let plain = sheet(Extent { width, height }, Shown { apply, help, icons: false });
        let pictured = sheet(Extent { width, height }, Shown { apply, help, icons: true });
        prop_assert_eq!(Some(pictured.client.height), plain.client.height.checked_add(1));
        prop_assert_eq!(Some(pictured.page.y), plain.page.y.checked_add(1));
        prop_assert_eq!(pictured.page.size, plain.page.size);
        for (below, above) in pictured.buttons.iter().zip(plain.buttons) {
            prop_assert_eq!(Some(below.area.y), above.area.y.checked_add(1));
        }
    }
}
