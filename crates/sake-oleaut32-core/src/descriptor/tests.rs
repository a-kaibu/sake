//! 記述の並びと要素の進み方の性質。広い整数で数える明らかなやり方と比べる。

use proptest::prelude::*;

use super::{BOUND, Data, Elements, Front, HIDDEN, Job, block_len, bound_at, bounds_len, data_field, detached, head, indices_len, vector_data, vector_room, whole_len};
use crate::layout::{self, Bound, Owned};
use sake_winapi::word::Word;

fn word() -> impl Strategy<Value = Word> {
    prop_oneof![Just(Word::Narrow), Just(Word::Wide)]
}

fn size() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..100, 0x7FFF_FF00u32..=0x8000_0100, any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, ..ProptestConfig::default() })]

    #[test]
    fn the_lengths_add_up(dims in any::<u16>(), room in prop_oneof![size(), u32::MAX - 100..=u32::MAX], word in word()) {
        let wide = word == Word::Wide;
        prop_assert_eq!(head(word), if wide { 24 } else { 16 });
        prop_assert_eq!(data_field(word).saturating_add(word.size()), head(word));
        prop_assert_eq!(vector_data(word), head(word).saturating_add(BOUND));
        let bounds = u64::from(dims).saturating_mul(BOUND.into());
        let whole = bounds.saturating_add(HIDDEN.into()).saturating_add(head(word).into());
        prop_assert_eq!(u64::from(bounds_len(dims)), bounds);
        prop_assert_eq!(u64::from(indices_len(dims)), u64::from(dims).saturating_mul(4));
        prop_assert_eq!(u64::from(whole_len(dims, word)), whole);
        prop_assert_eq!(u64::from(block_len(dims, room, word)), whole.saturating_add(room.into()).min(u32::MAX.into()));
    }

    /// 右の次元を先に、記述の後ろから詰めて数える。
    #[test]
    fn the_bounds_are_stored_from_the_right(dims in 0u16..40, dim in prop_oneof![0u32..45, any::<u32>()], word in word()) {
        let expected = (1..=u32::from(dims))
            .rev()
            .zip((u64::from(head(word))..).step_by(8))
            .find(|&(found, _)| found == dim)
            .map(|(_, at)| at);
        prop_assert_eq!(bound_at(dims, dim, word).map(u64::from), expected);
    }

    #[test]
    fn a_vector_fits_with_its_descriptor(element in prop::sample::select(vec![1u32, 2, 4, 8, 16]), count in prop_oneof![0u32..5, 0x07FF_FFF0u32..0x0800_0010, 0x7FFF_FF00u32..0x8000_0010, any::<u32>()], word in word()) {
        let bytes = u64::from(element).saturating_mul(count.into());
        let expected = Some(bytes).filter(|bytes| bytes.saturating_add(u64::from(head(word).saturating_add(BOUND))) <= 0x7FFF_FFFF);
        prop_assert_eq!(vector_room(element, Bound { count, low: 0 }, word).map(u64::from), expected);
    }

    /// 書いた欄を、読む側の決まりで読み戻す。
    #[test]
    fn the_front_reads_back(dims in any::<u16>(), vartype in proptest::option::of(prop_oneof![Just(layout::VT_DISPATCH), Just(layout::VT_UNKNOWN), Just(layout::VT_RECORD), any::<u16>()]), element in any::<u32>(), features in prop_oneof![Just(0u16), Just(layout::CREATE_VECTOR)]) {
        // IDispatch の配列は要素の旗も立つ。
        let flags = features | if vartype == Some(layout::VT_DISPATCH) { layout::DISPATCH } else { 0 };
        let bytes = Front { dims, vartype, element, features: flags }.bytes();
        let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        let [first, second, third, stored, kind, size] = words.as_slice() else { return Err(TestCaseError::fail("six words")) };
        let [low, high, rest_low, rest_high] = kind.to_le_bytes();
        let written = u16::from_le_bytes([rest_low, rest_high]);
        prop_assert_eq!(u16::from_le_bytes([low, high]), dims);
        prop_assert_eq!(*size, element);
        prop_assert_eq!(written & layout::CREATE_VECTOR, features);
        let read = layout::vartype(written, *stored);
        match vartype {
            None => prop_assert_eq!((read, [*first, *second, *third, *stored]), (None, [0; 4])),
            Some(layout::VT_DISPATCH) => prop_assert_eq!((read, [*first, *second, *third, *stored]), (vartype, [0x0002_0400, 0, 0xC0, 0x4600_0000])),
            Some(layout::VT_UNKNOWN) => prop_assert_eq!((read, [*first, *second, *third, *stored]), (vartype, [0, 0, 0xC0, 0x4600_0000])),
            Some(layout::VT_RECORD) => prop_assert_eq!((read, [*first, *second, *third, *stored]), (vartype, [0; 4])),
            Some(_) => prop_assert_eq!((read, [*first, *second, *third]), (vartype, [0; 3])),
        }
    }

    #[test]
    fn only_the_vector_flag_goes(features in any::<u16>()) {
        let left = detached(features);
        prop_assert_eq!(left & layout::CREATE_VECTOR, 0);
        prop_assert_eq!(left | (features & layout::CREATE_VECTOR), features);
    }

    /// 範囲を要素の大きさで一つずつ区切る数え方と同じ番地を、同じ順に返す。
    #[test]
    fn the_elements_stay_inside(at in any::<u32>(), element in prop_oneof![Just(0u32), Just(4u32), Just(16u32)], from in 0u32..100, to in 0u32..300, source in proptest::option::of(any::<u32>())) {
        let job = source.map_or(Job::Drop, |from| Job::Replace { from });
        let mut left = Elements::new(Owned::Text, Data { at, element }, from..to, job);
        let mut expected = Vec::new();
        let mut offset = from;
        while element != 0 && offset.saturating_add(element) <= to {
            expected.push(offset);
            offset = offset.saturating_add(element);
        }
        for (index, offset) in (0u32..).zip(&expected) {
            let Some((found, rest)) = left.step() else { return Err(TestCaseError::fail("ran out")) };
            prop_assert_eq!(found.at, at.wrapping_add(*offset));
            let moved = source.map_or(Job::Drop, |source| Job::Replace { from: source.wrapping_add(index.wrapping_mul(element)) });
            prop_assert_eq!(found.job, moved);
            left = rest;
        }
        prop_assert!(left.step().is_none());
    }
}
