//! 論理パレットの計算の性質。

use super::{Asked, PC_RESERVED, animated, byte_len, nearest_entry, resized, span};
use proptest::prelude::*;
use sake_raster::color::Rgb;

/// 端の値が多く混ざる番号と個数。
fn number() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..12, Just(1024), Just(1025), Just(u32::MAX), any::<u32>()]
}

/// 色の成分が近い項目。
fn entry() -> impl Strategy<Value = u32> {
    prop_oneof![(0u8..4, 0u8..4, 0u8..4, any::<u8>()).prop_map(|(r, g, b, flags)| u32::from_le_bytes([r, g, b, flags])), any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_span_stays_inside_the_entries(start in number(), count in number(), total in number()) {
        let got = span(Asked { start, count }, total);
        let end = u64::from(start).saturating_add(u64::from(count)).min(u64::from(total));
        prop_assert_eq!(got.start, start);
        prop_assert_eq!(u64::from(got.end), end.max(u64::from(start)));
    }

    #[test]
    fn an_entry_is_four_bytes(entries in number()) {
        prop_assert_eq!(u64::from(byte_len(entries)), u64::from(entries).saturating_mul(4).min(u64::from(u32::MAX)));
    }

    /// 選ぶのは、選べる項目のうち (距離, 番号) が最も小さいもの。
    #[test]
    fn the_nearest_entry_is_the_first_of_the_closest(entries in prop::collection::vec(entry(), 0..16), red in 0u8..4, green in any::<u8>(), blue in 0u8..4, standard in any::<bool>()) {
        let wanted = Rgb { red, green, blue };
        let expected = entries
            .iter()
            .zip(0u32..)
            .filter(|(_, index)| !(standard && (8..=11).contains(index)))
            .map(|(word, index)| {
                let [r, g, b, _] = word.to_le_bytes();
                let square = |a: u8, b: u8| i64::from(a).saturating_sub(i64::from(b)).saturating_pow(2);
                (square(r, red).saturating_add(square(g, green)).saturating_add(square(b, blue)), index)
            })
            .min()
            .map(|(_, index)| index);
        prop_assert_eq!(nearest_entry(&entries, wanted, standard), expected);
    }

    #[test]
    fn only_reserved_entries_are_animated(before in prop::collection::vec(prop_oneof![any::<u32>(), Just(PC_RESERVED)], 0..12), words in prop::collection::vec(any::<[u8; 4]>(), 0..12), start in 0usize..14) {
        let mut after = before.clone();
        animated(&mut after, start, &words);
        for (at, (old, new)) in before.iter().zip(&after).enumerate() {
            let word = at.checked_sub(start).and_then(|from| words.get(from));
            let expected = match word {
                Some(word) if old & 0x0100_0000 != 0 => u32::from_le_bytes(*word),
                _ => *old,
            };
            prop_assert_eq!(*new, expected);
        }
        prop_assert_eq!(after.len(), before.len());
    }

    #[test]
    fn a_palette_holds_one_to_1024_entries(before in prop::collection::vec(any::<u32>(), 0..8), count in prop_oneof![0u32..12, Just(1024), Just(1025), any::<u32>()]) {
        let mut after = before.clone();
        let made = resized(&mut after, count);
        prop_assert_eq!(made, (1..=1024).contains(&count));
        let mut expected = before.clone();
        if made {
            expected.resize(sake_num::host_len(count), 0);
        }
        prop_assert_eq!(after, expected);
    }
}
