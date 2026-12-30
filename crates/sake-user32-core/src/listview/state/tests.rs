use proptest::prelude::*;

use super::ListView;
use crate::listview::rows::Row;

proptest! {
    #[test]
    fn a_view_starts_at_the_top_row(top in 0u32..5, count in 0usize..5, height in 0u32..200) {
        let list = ListView { rows: Row::blank(count), top: Some(top), line: 17, ..ListView::default() };
        prop_assert_eq!(list.view(height).top, top);
        prop_assert_eq!(list.states().len(), count);
        prop_assert_eq!(list.count(), u32::try_from(count).ok());
        prop_assert_eq!(list.row(top).is_some(), usize::try_from(top).is_ok_and(|top| top < count));
    }
}
