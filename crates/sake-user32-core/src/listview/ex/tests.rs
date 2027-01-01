use proptest::prelude::*;

use super::*;
use crate::listview::scroll::RowHeight;

proptest! {
    #[test]
    fn a_change_replaces_the_named_bits(old in any::<u32>(), mask in any::<u32>(), value in any::<u32>(), bit in 0u32..32) {
        let new = ExChange { mask, value }.applied(Extended { flags: old });
        let named = mask == 0 || mask >> bit & 1 == 1;
        prop_assert_eq!(new.flags >> bit & 1, if named { value >> bit & 1 } else { old >> bit & 1 });
        prop_assert_eq!(new.full_row(), new.flags >> 5 & 1 == 1);
        prop_assert_eq!(new.gridlines(), new.flags & 1 == 1);
        prop_assert_eq!(new.measured(), (0..32).all(|at| new.flags >> at & 1 == 0 || [0, 4, 5].contains(&at)));
    }
}

proptest! {
    #[test]
    fn a_row_holds_the_icon(icon in 0u32..300, text in 1u32..40) {
        let row = row_for_icon(icon, RowHeight(text)).0;
        prop_assert!(row >= text && row > icon);
        prop_assert!(row == text || row == icon.saturating_add(1));
    }
}
