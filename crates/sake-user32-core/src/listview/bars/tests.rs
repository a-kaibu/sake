use proptest::prelude::*;
use sake_geom::Size;

use super::{Content, ranges};

#[test]
fn the_ranges_of_the_measured_list() {
    let three = Content { rows: 3, row: 17, head: 17, columns: 225, top: 0 };
    let full = Size { width: 240, height: 96 };
    assert_eq!((ranges(three, full).vertical.max, ranges(three, full).vertical.page), (2, 3));
    let nine = ranges(Content { rows: 9, ..three }, full);
    assert_eq!((nine.vertical.max, nine.vertical.page), (8, 3));
    assert_eq!((nine.horizontal.max, nine.horizontal.page), (224, 223));
}

proptest! {
    #[test]
    fn a_bar_shows_exactly_when_its_content_overflows(rows in 0u32..40, columns in 0u32..600, width in 40u32..500, height in 40u32..500) {
        let bars = ranges(Content { rows, row: 17, head: 17, columns, top: 0 }, Size { width, height });
        let vertical = rows > bars.vertical.page;
        let horizontal = columns > bars.horizontal.page;
        let lost = |shown: bool| if shown { 17 } else { 0 };
        prop_assert_eq!(bars.horizontal.page, width.saturating_sub(lost(vertical)).min(columns.max(1)));
        prop_assert_eq!(bars.vertical.page, (height.saturating_sub(lost(horizontal)).saturating_sub(17) / 17).min(rows.max(1)));
    }
}

proptest! {
    #[test]
    fn the_parent_erases_the_list_window(left in -50i32..50, top in -50i32..50, width in 20i32..400, height in 20i32..400, appeared: bool) {
        let window = sake_geom::Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let placed = super::Placed { window, client: window, parent: window };
        let styles = if appeared { 0x0030_0000 } else { 0 };
        let got = super::parent_erase(placed, styles);
        let short = |value: i32| i16::try_from(value).ok();
        prop_assert_eq!(got.area.map(Some), [Some(0), Some(0), short(width), short(height)]);
        let hole = if appeared { [Some(0), Some(0), short(width.saturating_sub(17)), short(height.saturating_sub(17))] } else { [Some(0); 4] };
        prop_assert_eq!(got.hole.map(Some), hole);
        prop_assert_eq!(super::changed(styles), if appeared { 2 } else { 0 });
    }

    #[test]
    fn bar_changes_split_by_direction(before: u32, after: u32) {
        let got = super::changes(super::Restyled { before, after });
        prop_assert_eq!(got.appeared & before, 0);
        prop_assert_eq!(got.vanished & after, 0);
        prop_assert_eq!(super::changed(got.appeared | got.vanished), ((before ^ after) & 0x0030_0000).count_ones());
    }

    #[test]
    fn the_list_ranges_follow_its_content(top in 0u32..8, width in 40u32..500, height in 40u32..500) {
        let list = crate::listview::state::ListView { top: Some(top), header: 17, line: 17, ..Default::default() };
        let full = Size { width, height };
        let got = super::list_ranges(&list, full);
        prop_assert_eq!(got, Some(ranges(Content { rows: 0, row: 17, head: 17, columns: 0, top }, full)));
    }
}
