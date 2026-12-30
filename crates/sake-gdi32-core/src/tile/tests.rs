//! 模様の位置と読み方の性質。

use super::{Table, after_table, Axis, Reading, Run, Step, color_entries, lead, pixel, table_len, wrap};
use crate::surface::Depth;
use proptest::prelude::*;

/// 端の値が多く混ざる装置の座標。
fn coordinate() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..100, any::<u32>(), Just(0), Just(u32::MAX)]
}

/// 端の値が多く混ざる原点。
fn origin() -> impl Strategy<Value = i32> {
    prop_oneof![-100i32..100, -3i32..4, any::<i32>()]
}

/// 読み方。
fn reading() -> impl Strategy<Value = Reading> {
    prop_oneof![Just(Reading::Plain), Just(Reading::Mixed)]
}

/// リトルエンディアンの 4 バイトまでの値。
fn word(bytes: &[u8]) -> u32 {
    bytes.iter().rev().fold(0, |all, &byte| all.wrapping_shl(8) | u32::from(byte))
}

/// 形式。
fn depth() -> impl Strategy<Value = Depth> {
    prop_oneof![Just(Depth::Indexed1), Just(Depth::Indexed4), Just(Depth::Indexed8), Just(Depth::Rgb555), Just(Depth::Rgb565), Just(Depth::Rgb24), Just(Depth::Rgb32)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 模様の中の位置は、広い整数で数えた原点からの差の、0 以上の余り。
    #[test]
    fn a_place_is_the_offset_from_the_origin(at in coordinate(), origin in origin(), size in 1u32..5000) {
        let offset = i128::from(at).checked_sub(i128::from(origin));
        let expected = offset.and_then(|offset| offset.checked_rem_euclid(i128::from(size)));
        prop_assert_eq!(Some(i128::from(wrap(at, Axis { origin, size }))), expected);
    }

    /// 行の始まりは行の中で、原点か右から始まる行と、幅 4 以上の `Plain` は、原点からの差のとおりの画素の先頭。
    /// 他の左から始まる行は、差のバイト数を符号なしの 32 ビットと読んだ余り。
    #[test]
    fn a_row_starts_inside_the_pattern(left in coordinate(), origin in prop_oneof![-100i32..100, -3i32..4], size in prop_oneof![1u32..8, 1u32..70], step in 1u32..5, reading in reading()) {
        let start = lead(left, Axis { origin, size }, Step(step), reading);
        let row = u64::from(size).saturating_mul(u64::from(step));
        prop_assert!(u64::from(start) < row);
        let offset = i64::from(left).saturating_sub(i64::from(origin));
        let expected = if reading == Reading::Plain && size > 3 {
            offset.checked_rem_euclid(i64::from(size)).and_then(|at| u64::try_from(at).ok()).map(|at| at.saturating_mul(u64::from(step)))
        } else {
            let low = offset.saturating_mul(i64::from(step)).checked_rem_euclid(1 << 32);
            low.and_then(|bytes| u64::try_from(bytes).ok()).and_then(|bytes| bytes.checked_rem(row))
        };
        prop_assert_eq!(Some(u64::from(start)), expected);
    }

    /// 模様の行の画素は、行の値を一画素のバイト数ずつ並べたバイト列を、折り返しながら続けて読んだ値。
    #[test]
    fn a_pixel_reads_the_row_as_bytes(row in prop::collection::vec(any::<u32>(), 1..9), at in coordinate(), step in 1u32..5) {
        let width = sake_num::host_len(step);
        let bytes: Vec<u8> = row.iter().flat_map(|value| value.to_le_bytes().into_iter().take(width)).collect();
        // 画素の境では生の値をそのまま返すので、行の値は一画素のバイト数に収まるものを使う。
        let cells: Vec<u32> = bytes.chunks(width).map(word).collect();
        let size = u32::try_from(cells.len()).unwrap_or(0);
        let read: Vec<u8> = bytes.iter().copied().cycle().skip(sake_num::host_len(at).checked_rem(bytes.len()).unwrap_or(0)).take(width).collect();
        prop_assert_eq!(pixel(&cells, at, Run { size, step: Step(step) }), word(&read));
    }

    /// 三項の ROP と ROP2 の読み方は、模様だけを写す・反転して写す・XOR する混ぜ方だけが `Plain`。
    #[test]
    fn only_three_mixes_read_plainly(code in any::<u8>(), mode in prop_oneof![0u32..20, any::<u32>()]) {
        prop_assert_eq!(Reading::of_rop3(code) == Reading::Plain, [0xF0, 0x0F, 0x5A].contains(&code));
        prop_assert_eq!(Reading::of_rop2(mode) == Reading::Plain, [4, 7, 13].contains(&mode));
    }

    /// 色の表は、ビット数の全ての番号より多くは持てず、0 は全ての番号。
    #[test]
    fn the_table_holds_at_most_every_index(depth in depth(), used in prop_oneof![0u32..300, Just(2), Just(16), Just(256), any::<u32>()]) {
        let bits = depth.bits();
        let expected = if bits > 8 {
            Some(0)
        } else {
            let full = 2u64.pow(u32::from(bits));
            (u64::from(used) <= full).then(|| if used == 0 { u32::try_from(full).unwrap_or(0) } else { used })
        };
        prop_assert_eq!(color_entries(depth, used), expected);
    }

    /// 色の表は一つ 4 バイト。
    #[test]
    fn the_table_is_four_bytes_an_entry(entries in prop_oneof![0u32..300, any::<u32>()]) {
        prop_assert_eq!(u64::from(table_len(entries)), u64::from(entries).saturating_mul(4).min(u64::from(u32::MAX)));
    }
}

proptest! {
    #[test]
    fn the_pixels_follow_the_table(at in any::<u32>(), count in 0u32..300) {
        let past = u64::from(at).saturating_add(u64::from(table_len(count)));
        prop_assert_eq!(after_table(Table { at, count }).map(u64::from), u32::try_from(past).is_ok().then_some(past));
    }
}
