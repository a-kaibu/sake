//! 言語の名前の部分の数え方の試験。

use super::{Part, lower};
use proptest::prelude::*;

proptest! {
    #[test]
    fn the_part_counts_every_unit(units in proptest::collection::vec(prop_oneof![Just(0x41_u16), Just(0x61), Just(0x35), Just(0x2D), any::<u16>()], 0..12)) {
        let part = units.iter().fold(Part::default(), |part, unit| part.with(*unit));
        let letters = units.iter().filter(|unit| (0x61..=0x7A).contains(&lower(**unit))).count();
        let digits = units.iter().filter(|unit| (0x30..=0x39).contains(*unit)).count();
        let other = units.len() != letters.strict_add(digits);
        prop_assert_eq!((part.letters, part.digits, part.other), (letters, digits, other));
        prop_assert_eq!(part.plain(), !other && (1..=8).contains(&units.len()));
        prop_assert_eq!(part.only_letters(units.len()), !other && digits == 0);
        prop_assert_eq!(part.region(), !other && matches!((letters, digits), (2, 0) | (0, 3)));
    }
}
