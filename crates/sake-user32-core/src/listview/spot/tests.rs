use proptest::prelude::*;

use super::{ItemRect, Line, NOWHERE, item_rect, touch};
use super::{Probed, clickable, fontable, probeable};
use crate::cases::User32Case;
use crate::listview::label::Part;
use crate::listview::scroll::Width;

proptest! {
    #[test]
    fn the_rects_split_the_first_column(after in 2u32..40, column in 40u32..500, full in any::<bool>()) {
        let line = Line { bounds: [0, 10, 900, 27], column, after, full };
        prop_assert_eq!(item_rect(line, 0), Ok(ItemRect::Words([0, 10, 900, 27])));
        prop_assert_eq!(item_rect(line, 1), Ok(ItemRect::Words([2, 10, after, 27])));
        prop_assert_eq!(item_rect(line, 2), Ok(ItemRect::Words([after, 10, column, 27])));
        let select = if full { ItemRect::Words([0, 10, 900, 27]) } else { ItemRect::UpToText };
        prop_assert_eq!(item_rect(line, 3), Ok(select));
        prop_assert_eq!(item_rect(line, 4), Err(User32Case::ListItemForm));
    }

    #[test]
    fn a_full_row_takes_the_other_columns(x in 0i32..400, full in any::<bool>()) {
        let widths = [Width(100), Width(100)];
        let out = touch(None, full, x, &widths);
        prop_assert_eq!(out.on_item, full && x < 200);
        prop_assert!(out.on_item || out == NOWHERE);
        prop_assert!(touch(Some(Part::Icon), full, x, &widths).on_item);
        prop_assert!(touch(Some(Part::Label), full, x, &widths).on_item);
    }

    #[test]
    fn only_measured_points_are_probed(full: bool, icon: bool, header in 0u32..30, y in -5i32..40) {
        let list = Probed { full, icon, header };
        let on_header = y >= 0 && i64::from(y) < i64::from(header);
        prop_assert_eq!(probeable(list, y).is_ok(), (!full || icon) && !on_header);
        prop_assert_eq!(clickable(list).is_ok(), !icon && !full);
        prop_assert_eq!(fontable(list).is_ok(), header == 0 && !icon);
    }
}
