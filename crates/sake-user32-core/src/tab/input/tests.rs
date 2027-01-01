use proptest::prelude::*;
use sake_geom::Point;

use super::{END, Headings, FOCUS_NEVER, FOCUS_ON_BUTTON_DOWN, HOME, LEFT, NOWHERE, RIGHT, found, hit, in_client, key_flags, keyed, pressed};
use crate::tab::items;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    // 素朴な形と比べる: 見出しは隙間なく並ぶので、行の中の x は、左の端を超えない最後の見出しに乗る。
    #[test]
    fn the_hit_heading_holds_the_point(widths in prop::collection::vec(0i32..100, 1..6), height in 8i32..20, x in -5i32..700, y in -5i32..40) {
        let headings = items(&widths, crate::tab::owner::Cell { narrowest: 48, height: height.saturating_add(5) }).unwrap();
        let inside = y >= 2 && y < headings[0][3] && x >= 2 && x < headings.last().unwrap()[2];
        let expected = inside.then(|| headings.iter().rposition(|item| item[0] <= x).unwrap());
        prop_assert_eq!(hit(&headings, Point { x, y }), expected.map(|index| u32::try_from(index).unwrap()));
    }

    #[test]
    fn client_points_are_relative_to_the_origin(x in -2000i32..2000, y in -2000i32..2000, at in (any::<i16>(), any::<i16>())) {
        let found = in_client(Point { x, y }, Point { x: at.0, y: at.1 });
        prop_assert_eq!((found.x.saturating_add(x), found.y.saturating_add(y)), (i32::from(at.0), i32::from(at.1)));
    }

    #[test]
    fn a_miss_is_nowhere(index in proptest::option::of(0u32..100)) {
        let (answer, flags) = found(index);
        prop_assert_eq!(answer == u32::MAX, index.is_none());
        prop_assert_eq!(flags == NOWHERE, index.is_none());
    }

    #[test]
    fn pressing_selects_the_other_heading(style in prop::sample::select(vec![0, FOCUS_NEVER, FOCUS_ON_BUTTON_DOWN, FOCUS_NEVER | FOCUS_ON_BUTTON_DOWN]), selected in proptest::option::of(0u32..4), on in proptest::option::of(0u32..4)) {
        let done = pressed(style, selected, on);
        prop_assert_eq!(done.select, on.filter(|&index| selected != Some(index)));
        prop_assert!(!done.focus || (on.is_some() && style & FOCUS_NEVER == 0));
        if on.is_some() && on == selected && style & FOCUS_NEVER == 0 {
            prop_assert!(done.focus);
        }
    }

    #[test]
    fn key_flags_are_the_high_word(low in any::<u16>(), high in any::<u16>()) {
        prop_assert_eq!(key_flags(u32::from(high) << 16 | u32::from(low)), u32::from(high));
    }

    #[test]
    fn keys_stay_inside_the_headings(vk in prop::sample::select(vec![LEFT, RIGHT, HOME, END, 0x26, 0x28, 0x20]), count in 0u32..6, pick in proptest::option::of(any::<prop::sample::Index>())) {
        let selected = pick.filter(|_| count > 0).map(|pick| u32::try_from(pick.index(usize::try_from(count).unwrap())).unwrap());
        match keyed(vk, Headings { selected, count }) {
            Some(target) => {
                prop_assert!(target < count && Some(target) != selected);
                if let Some(from) = selected.filter(|_| vk == LEFT || vk == RIGHT) {
                    prop_assert_eq!(from.abs_diff(target), 1);
                }
            }
            None => prop_assert!(count == 0 || selected.is_some() || ![LEFT, RIGHT, HOME, END].contains(&vk)),
        }
    }
}
