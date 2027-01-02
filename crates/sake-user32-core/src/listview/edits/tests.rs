use sake_winapi::encoding::Encoding;
use proptest::prelude::*;

use super::{Cell, Edit, apply, remove, notice_encoding};
use crate::cases::User32Case;
use crate::listview::rows::Row;

proptest! {
    #[test]
    fn an_edit_tells_only_about_the_first_column(subitem in 0u32..3, item in 0u32..4, param in any::<u32>()) {
        let mut rows = Row::blank(2);
        let edit = Edit { item, mask: 0x0001 | 0x0004, subitem, cell: Cell::Set(Some(vec![65])), param, image: 0 };
        let told = apply(&mut rows, edit);
        let present = usize::try_from(item).is_ok_and(|item| item < 2);
        prop_assert_eq!(told.is_some(), present && subitem == 0);
        let kept = usize::try_from(item).ok().and_then(|item| rows.get(item));
        prop_assert_eq!(kept.map(|row| row.param), present.then_some(param));
    }

    #[test]
    fn removing_a_row_moves_the_mark(count in 1usize..5, item in 0u32..8, at in 0u32..8) {
        let mut rows = Row::blank(count);
        let mut mark = Some(at);
        remove(&mut rows, &mut mark, item);
        let removed = usize::try_from(item).is_ok_and(|item| item < count);
        prop_assert_eq!(rows.len(), if removed { count.saturating_sub(1) } else { count });
        prop_assert!(removed || mark == Some(at));
    }

    #[test]
    fn only_the_two_formats_are_taken(answer in 3u32..) {
        prop_assert_eq!(notice_encoding(1), Ok(Encoding::Ansi));
        prop_assert_eq!(notice_encoding(2), Ok(Encoding::Wide));
        prop_assert_eq!(notice_encoding(answer), Err(User32Case::NonDefaultAnswer));
    }
}
