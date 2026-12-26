//! シートの置き場の性質。

use super::{Area, Edges, Extent, Shown, area_of, sheet};
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn buttons_end_at_the_right_edge(width in 0i32..2000, height in 0i32..2000, apply in any::<bool>(), help in any::<bool>()) {
        let found = sheet(Extent { width, height }, Shown { apply, help });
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
        let found = sheet(template, Shown { apply, help });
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
