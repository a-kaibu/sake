use proptest::prelude::*;

use super::{ENGLISH, JAPANESE, NEUTRAL, NEUTRAL_JAPANESE, english, japanese, narrow, wide};
use crate::codepage::Encoded;

#[test]
fn the_table_is_in_order_and_every_row_is_found() {
    assert!(ENGLISH.windows(2).all(|pair| matches!(pair, [(left, _), (right, _)] if left < right)));
    assert!(ENGLISH.iter().all(|&(id, name)| english(id) == name));
    // 二つの画面の表は同じ ID を持つ。
    assert!(ENGLISH.iter().map(|&(id, _)| id).eq(JAPANESE.iter().map(|&(id, _)| id)));
    assert!(JAPANESE.iter().all(|&(id, name)| japanese(id) == name));
}

fn one_char() -> impl Strategy<Value = Encoded> {
    prop_oneof![any::<u8>().prop_map(Encoded::One), any::<(u8, u8)>().prop_map(|(lead, trail)| Encoded::Two(lead, trail))]
}

proptest! {
    #[test]
    fn an_id_has_its_row_or_the_neutral_name(id in any::<u16>()) {
        let listed = ENGLISH.iter().find(|(key, _)| *key == id);
        prop_assert_eq!(english(id), listed.map_or(NEUTRAL, |(_, name)| name));
        let listed = JAPANESE.iter().find(|(key, _)| *key == id);
        prop_assert_eq!(japanese(id), listed.map_or(NEUTRAL_JAPANESE, |(_, name)| name));
    }

    #[test]
    fn a_narrow_name_keeps_whole_characters_and_fits(chars in prop::collection::vec(one_char(), 0..16), size in 1..40_u32) {
        let filled = narrow(&chars, size).unwrap();
        prop_assert!(filled.bytes.len() <= usize::try_from(size).unwrap());
        prop_assert_eq!(filled.bytes.len(), usize::try_from(filled.count).unwrap().saturating_add(1));
        // 収まる最長の、文字の切れ目で終わる先頭。
        let mut ends = vec![0_u32];
        for one in &chars {
            ends.push(ends.last().unwrap().saturating_add(if matches!(one, Encoded::Two(..)) { 2 } else { 1 }));
        }
        prop_assert_eq!(filled.count, ends.into_iter().filter(|&end| end < size).max().unwrap());
        prop_assert_eq!(narrow(&chars, 0), None);
    }

    #[test]
    fn a_wide_name_is_the_front_that_fits(units in prop::collection::vec(1..=u16::MAX, 0..16), size in 2..40_u32) {
        let filled = wide(&units, size).unwrap();
        let kept = units.len().min(usize::try_from(size).unwrap().saturating_sub(1));
        prop_assert_eq!(usize::try_from(filled.count).unwrap(), kept);
        let expected: Vec<u8> = units.iter().take(kept).chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect();
        prop_assert_eq!(filled.bytes, expected);
        prop_assert_eq!(wide(&units, 1), None);
    }
}
