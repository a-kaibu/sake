use super::{Horizontal, Placed, Positioning, placed};
use proptest::prelude::*;

proptest! {
    #[test]
    fn kerning_and_offsets_keep_the_length(glyphs in proptest::collection::vec(0_u16..200, 0..8)) {
        let tables = Positioning { gpos: None, gdef: None, kern: None };
        let found = placed(tables, Horizontal { hhea: None, hmtx: None }, *b"Latn", &glyphs);
        let none = Placed { kern: 0, right: 0, up: 0 };
        prop_assert_eq!(found, Some(vec![none; glyphs.len()]));
    }
}
