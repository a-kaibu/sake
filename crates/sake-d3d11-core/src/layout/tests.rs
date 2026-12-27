//! 段と枚の置き方の性質。全ての段・枚・奥行き・行を並べて、重ならず、中に収まることを確かめる。

use crate::layout::Chain;
use super::{layout, shrunk};
use crate::inputs::wide;
use crate::unit::{Block, Unit};
use proptest::prelude::{Just, ProptestConfig, Strategy, prop_assert, prop_assert_eq, prop_oneof, proptest};

fn unit() -> impl Strategy<Value = Unit> {
    (prop_oneof![Just(1u32), Just(2), Just(4), Just(8), Just(12), Just(16)], prop_oneof![Just(Block::Texel), Just(Block::Pair), Just(Block::Square)]).prop_map(|(bytes, block)| Unit { bytes, block })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 行は前から重ならずに並び、要るバイトが収まり、歩幅と段の先頭は実機の倍数になる。
    #[test]
    fn rows_stand_apart(unit in unit(), size in [1u32..40, 1u32..40, 1u32..6], mips in 1u32..7, array in 1u32..8) {
        let (levels, total) = layout(unit, Chain { size, mips, array }).expect("小さな資源");
        prop_assert_eq!(u32::try_from(levels.len()), Ok(mips));
        let mut end = 0;
        for (at, level) in (0u32..).zip(&levels) {
            let [width, height, depth] = level.size;
            prop_assert_eq!(level.size, shrunk(size, at));
            prop_assert_eq!((level.offset % 16, level.row % 4), (0, 0));
            prop_assert!(array == 1 || level.slice.is_multiple_of(16));
            // 段の先頭は、前の段の終わりから 16 バイトより離れない。
            prop_assert!(level.offset >= end && level.offset.abs_diff(end) < 16);
            for plane in 0..depth.saturating_mul(array) {
                for line in 0..unit.down(height) {
                    let start = level.offset.saturating_add(plane.saturating_mul(level.slice)).saturating_add(line.saturating_mul(level.row));
                    prop_assert!(start >= end, "段 {} の面 {} の行 {}", at, plane, line);
                    end = start.saturating_add(unit.across(width).saturating_mul(unit.bytes));
                }
            }
            end = level.offset.saturating_add(level.slice.saturating_mul(depth).saturating_mul(array));
        }
        prop_assert!(total >= end && total.abs_diff(end) < 16);
    }

    /// 大きさは広い整数で計算した値と同じで、32 ビットを越えるときだけ拒む。
    #[test]
    fn only_an_overflow_is_refused(unit in unit(), size in [wide(), wide(), wide()], mips in 1u32..34, array in wide()) {
        let mut end = 0u128;
        for level in 0..mips {
            let [width, height, depth] = shrunk(size, level);
            let row = u128::from(unit.across(width)).saturating_mul(u128::from(unit.bytes)).next_multiple_of(4);
            let plane = row.saturating_mul(u128::from(unit.down(height)));
            let slice = if array > 1 { plane.next_multiple_of(16) } else { plane };
            end = end.saturating_add(slice.saturating_mul(u128::from(depth)).saturating_mul(u128::from(array))).next_multiple_of(16);
        }
        let found = layout(unit, Chain { size, mips, array }).map(|(_, total)| u128::from(total));
        match found {
            Some(total) => prop_assert_eq!(total, end),
            // 枚の無い資源は、面の大きさだけがあふれても拒む。
            None => prop_assert!(end > u128::from(u32::MAX) || array == 0),
        }
    }
}

/// どの辺も半分ずつになり、1 で止まる。32 段より先も 1 のまま。
#[test]
fn every_edge_halves_down_to_one() {
    assert_eq!(shrunk([1000, 7, 1], 0), [1000, 7, 1]);
    assert_eq!(shrunk([1000, 7, 1], 2), [250, 1, 1]);
    assert_eq!(shrunk([u32::MAX, 0, 9], 31), [1, 1, 1]);
    assert_eq!(shrunk([u32::MAX; 3], 40), [1; 3]);
}

proptest::proptest! {
    #[test]
    fn a_volume_takes_one_slice_per_depth(slice in proptest::prelude::any::<u32>(), deep in 0u32..5000) {
        let level = super::Level { offset: 0, row: 0, slice, size: [1, 1, 1] };
        proptest::prop_assert_eq!(level.bytes(deep), u32::try_from(u64::from(slice).wrapping_mul(u64::from(deep))).ok());
    }
}
