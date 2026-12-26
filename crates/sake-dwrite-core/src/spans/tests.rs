use super::{Requested, Extent, Span, Spans};
use proptest::prelude::*;

/// 任意の順の範囲の変更は、位置ごとの配列への変更と同じ。
#[test]
fn spans_match_a_plain_array() {
    let (mut spans, mut plain) = (Spans::new(0u32), [0u32; 12]);
    let mut seed = 1u32;
    for _ in 0..2000 {
        seed = seed.wrapping_mul(0x41C6_4E6D).wrapping_add(0x3039);
        let [_, a, b, c] = seed.to_le_bytes();
        let (first, length, value) = (a % 12, b % 6, u32::from(c % 3));
        let extent = Extent::new(Requested { first: u32::from(first), length: u32::from(length) });
        spans.change(extent.unwrap(), |known| *known = value);
        for at in plain.iter_mut().skip(usize::from(first)).take(usize::from(length)) {
            *at = value;
        }
        let all = spans.all();
        assert!(all.windows(2).all(|pair| pair[0].end == pair[1].first && pair[0].value != pair[1].value));
        assert_eq!((all.first().map(|span| span.first), all.last().map(|span| span.end)), (Some(0), Some(u32::MAX)));
        for (position, value) in (0u32..).zip(&plain) {
            let Span { value: found, first, end } = spans.at(position);
            assert!(found == value && first <= position && position < end);
        }
    }
    assert_eq!(Extent::new(Requested { first: 5, length: u32::MAX }), None);
}

/// 任意の変更の並び。
fn any_changes() -> impl Strategy<Value = Vec<(u32, u32, u8)>> {
    proptest::collection::vec((0..30_u32, 0..30_u32, 0..3_u8), 0..12)
}

proptest! {
    /// どの変更の後も、範囲は隙間なく続き、隣は違う値で、どの位置の値もその位置を含む範囲の値。
    #[test]
    fn the_spans_stay_joined(changes in any_changes(), position in 0..80_u32) {
        let mut spans = Spans::new(0_u8);
        for (first, length, value) in changes {
            let extent = Extent::new(Requested { first, length });
            prop_assert_eq!(extent.map(|extent| spans.change(extent, |known| *known = value)), Some(length != 0));
        }
        let all = spans.all();
        prop_assert!(all.windows(2).all(|pair| pair[0].end == pair[1].first && pair[0].value != pair[1].value));
        prop_assert_eq!((all.first().map(|span| span.first), all.last().map(|span| span.end)), (Some(0), Some(u32::MAX)));
        let found = spans.at(position);
        prop_assert!(found.first <= position && position < found.end && all.contains(&found));
    }

    /// 重なる所は、両方の範囲に入る位置だけ。
    #[test]
    fn the_shared_part_is_the_intersection(first in 0..50_u32, length in 0..50_u32, begin in 0..80_u32, end in 0..80_u32, position in 0..80_u32) {
        let extent = Extent::new(Requested { first, length }).unwrap();
        let shared = extent.shared(begin..end);
        let both = (first..first.strict_add(length)).contains(&position) && (begin..end).contains(&position);
        prop_assert_eq!(shared.is_some_and(|(from, to)| (from..to).contains(&position)), both);
    }

    /// ゲストへ書く二語は、初めと、終わりまでの長さ。
    #[test]
    fn the_words_of_a_span_end_where_it_ends(first in 0..100_u32, length in 0..100_u32) {
        let span = Span { value: &(), first, end: first.strict_add(length) };
        prop_assert_eq!(span.words(), [first, length]);
    }
}
