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

#[test]
fn a_strip_is_the_room_the_bar_takes() {
    let client = sake_geom::Rect { left: 10, top: 20, right: 250, bottom: 116 };
    let down = super::strip(client, 0x0020_0000).map(|area| (area.left, area.top, area.right, area.bottom));
    assert_eq!(down, Some((233, 20, 250, 116)));
    let across = super::strip(client, 0x0010_0000).map(|area| (area.left, area.top, area.right, area.bottom));
    assert_eq!(across, Some((10, 99, 250, 116)));
    assert!(super::strip(client, 0).is_none());
}
