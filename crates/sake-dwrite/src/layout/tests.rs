//! レイアウトの計算の試験。期待する値は Windows 実機 (guest/dwlines.golden・dwrange.golden) の出力から写した。

use super::shelf::{Shelf, Word};
use super::spans::{Extent, Span, Spans};
use sake::guest::Va;

/// 任意の順の範囲の変更は、位置ごとの配列への変更と同じ。
#[test]
fn spans_match_a_plain_array() {
    let (mut spans, mut plain) = (Spans::new(0u32), [0u32; 12]);
    let mut seed = 1u32;
    for _ in 0..2000 {
        seed = seed.wrapping_mul(0x41C6_4E6D).wrapping_add(0x3039);
        let [_, a, b, c] = seed.to_le_bytes();
        let (first, length, value) = (a % 12, b % 6, u32::from(c % 3));
        let extent = Extent::new(u32::from(first), u32::from(length));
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
    assert_eq!(Extent::new(5, u32::MAX), None);
}

/// 区画の中の位置は、置いた番地を足した番地になる。奇数個の単位の後ろは 0 で埋まる。
#[test]
fn places_follow_the_base() -> Result<(), &'static str> {
    let mut shelf = Shelf::default();
    let units = shelf.put_units(&[0x61, 0x62, 0x63]).ok_or("単位の並び")?;
    let words = shelf.put(&[Word::Value(7), Word::Place(units)]).ok_or("語の並び")?;
    let base = Va::new(0x1000);
    assert_eq!((units.based(base), units.unit(2).map(|unit| unit.based(base)), words.based(base), shelf.size()), (0x1000, Some(0x1004), 0x1008, Some(16)));
    assert_eq!(shelf.based(base), [0x61, 0, 0x62, 0, 0x63, 0, 0, 0, 7, 0, 0, 0, 0, 0x10, 0, 0]);
    Ok(())
}
