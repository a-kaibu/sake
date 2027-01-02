use std::convert::Infallible;

use proptest::prelude::{prop, prop_assert, prop_assert_eq, proptest};

use super::cut;

proptest! {
    #[test]
    fn the_longest_start_that_fits_is_kept(letters in prop::collection::vec(prop::char::range('a', 'z'), 1..12), pairs: bool, room in -10_i64..120) {
        let text: String = if pairs { letters.iter().map(|_| '😀').collect() } else { letters.iter().collect() };
        let units: Vec<u16> = text.encode_utf16().collect();
        let unit = if pairs { 2 } else { 1 };
        let width = |shown: &[u16]| -> Result<i64, Infallible> { Ok(i64::try_from(shown.len()).unwrap().saturating_mul(7)) };
        let shown = cut(&units, room, width).unwrap();
        let kept = shown.len().saturating_sub(3);
        prop_assert_eq!(&shown[..kept], &units[..kept]);
        prop_assert!(shown[kept..].iter().all(|&dot| dot == 46));
        prop_assert!(kept >= unit && kept.checked_rem(unit) == Some(0));
        prop_assert!(kept == unit || width(&shown).unwrap() <= room);
        let longer = kept.saturating_add(unit);
        if longer <= units.len() {
            let mut next = units[..longer].to_vec();
            next.extend([46, 46, 46]);
            prop_assert!(width(&next).unwrap() > room);
        }
    }
}
