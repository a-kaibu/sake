use proptest::prelude::*;

use super::{ENTRY_SLOT, Field, entry_index, entry_offset, field};

#[test]
fn the_indexes_name_their_fields() {
    let named = [(-4_i16, Field::Procedure), (-6, Field::Instance), (-8, Field::Parent), (-12, Field::Id), (-16, Field::Plain), (-20, Field::Plain), (0, Field::Plain)];
    for (index, expected) in named {
        assert_eq!(field(index.cast_unsigned()), expected, "{index}");
    }
}

proptest! {
    #[test]
    fn an_entry_is_found_again_from_its_place(index in 0_usize..0x2_0000) {
        if let Some(offset) = entry_offset(index) {
            prop_assert_eq!(entry_index(offset), Some(index));
        } else {
            let beyond = index > usize::from(u16::MAX / ENTRY_SLOT);
            prop_assert!(beyond);
        }
    }

    #[test]
    fn only_the_heads_of_entries_are_entries(offset in any::<u16>()) {
        let head = entry_index(offset).map(entry_offset);
        let expected = offset.is_multiple_of(ENTRY_SLOT).then_some(Some(offset));
        prop_assert_eq!(head, expected);
    }
}
