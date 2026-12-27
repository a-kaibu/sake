//! 装置のビットマップを作る計算の性質。

use super::{Extents, Fields, Lines, Row, Shape, extent, format_of, pixel_count, row_bytes, upright, whiten_table, whitest, whole_rows};
use crate::mono::Cells;
use proptest::prelude::*;
use sake_geom::Size;

/// 端の値が多く混ざる数。
fn number() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..40, Just(4096), Just(4097), Just(0x7FFF_FFFF), Just(0x8000_0000), Just(u32::MAX), any::<u32>()]
}

/// 同じ明るさが重なりやすい色表。
fn table() -> impl Strategy<Value = Vec<[u8; 4]>> {
    let value = || prop_oneof![Just(0u8), Just(254), Just(255), any::<u8>()];
    prop::collection::vec((value(), value(), value(), any::<u8>()).prop_map(|(b, g, r, x)| [b, g, r, x]), 0..10)
}

/// 白からの距離。
fn far(entry: [u8; 4]) -> u64 {
    entry.iter().take(3).map(|&value| u64::from(255u8.saturating_sub(value)).saturating_pow(2)).fold(0, u64::saturating_add)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_size_is_stock_negative_or_made(width in number(), height in number()) {
        let size = Size { width, height };
        let expected = if width == 0 || height == 0 {
            Extents::Stock
        } else if width >= 0x8000_0000 || height >= 0x8000_0000 {
            Extents::Negative
        } else {
            Extents::Made(size)
        };
        prop_assert_eq!(extent(size), expected);
    }

    #[test]
    fn only_measured_shapes_are_made(planes in prop_oneof![0u32..4, any::<u32>()], bits in prop_oneof![0u32..3, Just(32), any::<u32>()]) {
        let got = format_of(Shape { planes, bits });
        let small = planes <= 1 && bits <= 1;
        prop_assert_eq!(got == Ok(Some(Cells::Mono)), small);
        prop_assert_eq!(got == Ok(Some(Cells::Screen)), planes == 1 && bits == 32);
        prop_assert_eq!(got == Ok(None), planes == 0 && bits == 32);
        prop_assert_eq!(got.is_err(), !(small || (planes <= 1 && bits == 32)));
    }

    #[test]
    fn a_row_is_as_long_as_its_cells(width in 0u32..100_000) {
        prop_assert_eq!(u64::from(row_bytes(Cells::Mono, width)), u64::from(width).saturating_add(15).checked_div(16).map_or(0, |words| words.saturating_mul(2)));
        prop_assert_eq!(u64::from(row_bytes(Cells::Screen, width)), u64::from(width).saturating_mul(4));
    }

    #[test]
    fn the_pixel_count_is_bounded(width in number(), height in prop_oneof![number(), 4095u32..4098]) {
        let count = u64::from(width).saturating_mul(u64::from(height));
        prop_assert_eq!(pixel_count(Size { width, height }).map(u64::from), (count <= 16_777_216).then_some(count));
    }

    #[test]
    fn the_rows_are_gathered_without_padding(rows in prop::collection::vec(prop::collection::vec(any::<u8>(), 6), 0..5), used in 0u32..9) {
        let lines = Lines { stride: 6, used, height: u32::try_from(rows.len()).unwrap_or(0) };
        let bytes = rows.concat();
        prop_assert_eq!(Ok(lines.whole()), u32::try_from(bytes.len()));
        let expected: Option<Vec<u8>> = rows.iter().map(|row| row.get(..sake_num::host_len(used))).collect::<Option<Vec<_>>>().map(|parts| parts.concat());
        prop_assert_eq!(lines.gather(&bytes), expected);
    }

    #[test]
    fn the_fields_are_read_from_their_words(words in any::<[u32; 6]>()) {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let [_, width, height, stride, planes, data] = words;
        let expected = Fields { size: Size { width, height }, stride, planes: planes.checked_rem(65_536).unwrap_or(0), data };
        prop_assert_eq!(Fields::read(&bytes), expected);
    }

    #[test]
    fn a_stride_must_be_even_and_wide_enough(width in prop_oneof![number(), (0u32..8).prop_map(|n| n.saturating_mul(16))], bits in prop_oneof![Just(0u32), Just(1), Just(32)], off in -3i32..4, any_stride in prop::option::of(number())) {
        // 画素がちょうど入る幅の前後と、無関係な幅。
        let need = u64::from(width).saturating_mul(u64::from(bits)).div_ceil(8);
        let stride = any_stride.unwrap_or_else(|| u32::try_from(need).unwrap_or(u32::MAX).saturating_add_signed(off));
        let even = stride.checked_rem(2) == Some(0);
        prop_assert_eq!(whole_rows(Row { stride, width, bits }), stride != 0 && even && u64::from(stride) >= need);
    }

    #[test]
    fn the_whitest_is_the_first_of_the_closest_to_white(table in table()) {
        let expected = table.iter().enumerate().map(|(index, entry)| (far(*entry), index)).min().map_or(0, |(_, index)| index);
        prop_assert_eq!(whitest(&table), expected);
    }

    #[test]
    fn only_the_whitest_entry_stays_white(head in prop::collection::vec(any::<u8>(), 0..9), table in table()) {
        let mut bytes = head.clone();
        bytes.extend(table.concat());
        whiten_table(&mut bytes, table.concat().len());
        let white = whitest(&table);
        let mut expected = head;
        for index in 0..table.len() {
            expected.extend(if index == white { [0xFF; 4] } else { [0; 4] });
        }
        prop_assert_eq!(bytes, expected);
    }

    #[test]
    fn a_top_down_header_is_turned_upright(start in any::<[u8; 8]>(), height in prop_oneof![-5i32..5, Just(i32::MIN), any::<i32>()], rest in prop::collection::vec(any::<u8>(), 0..5), short in 0usize..12) {
        let mut head = start.to_vec();
        head.extend(height.to_le_bytes());
        head.extend(&rest);
        prop_assert_eq!(upright(head.iter().copied().take(short).collect()), None);
        let got = upright(head.clone());
        let Some(positive) = height.checked_abs() else {
            prop_assert_eq!(got, None);
            return Ok(());
        };
        let mut expected = start.to_vec();
        expected.extend(positive.to_le_bytes());
        expected.extend(&rest);
        prop_assert_eq!(got, Some((expected, height < 0)));
    }
}
