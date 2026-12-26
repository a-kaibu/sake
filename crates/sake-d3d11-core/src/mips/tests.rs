//! 縮小した段を作る順の性質。

use super::{grid, steps};
use crate::view::Range;
use crate::describe::plane;
use crate::resource::Resource;
use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use sake_ordered::BTreeSet;

/// 段と枚のある面。
fn made(mips: u32, array: u32) -> Resource<()> {
    plane([64, 32, mips, array, 28, 1, 0, 0, 0x28, 0, 1]).expect("受ける説明")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 全体を見る見え方では、最初の段から始めて、作った段だけを元にして、全ての枚の全ての段が一度ずつできる。
    #[test]
    fn a_whole_view_fills_every_level(mips in 1u32..7, array in 1u32..6) {
        let resource = made(mips, array);
        let mut ready: BTreeSet<u32> = (0..array).map(|slice| slice.saturating_mul(mips)).collect();
        for to in steps(mips, &Range { mips: (0, mips), slices: (0, array) }).expect("枚の中の段") {
            let from = to.checked_sub(1).expect("元の番");
            prop_assert_eq!((ready.contains(&from), ready.insert(to)), (true, true), "番 {}", to);
            let [from, to] = [from, to].map(|sub| resource.part(sub).expect("ある番").level.size);
            prop_assert_eq!(to, from.map(|edge| (edge >> 1).max(1)));
        }
        prop_assert_eq!(ready, (0..resource.subs()).collect::<BTreeSet<_>>());
    }

    /// 終わりは数で決まり、番は見える段の数で数える。枚の最初の段になる番が一つでもあれば拒む。
    #[test]
    fn a_partial_view_counts_by_its_own_levels(all in 1u32..7, top in 0u32..7, levels in 1u32..7, first in 0u32..6, slices in 1u32..6) {
        let every = (0..slices).flat_map(|slice| (0..levels).map(move |level| (slice, level))).zip(0u32..).filter(|((slice, level), _)| *slice >= first && *level > top);
        let expected: Option<Vec<u32>> = every.map(|(_, to)| (!to.is_multiple_of(all)).then_some(to)).collect();
        prop_assert_eq!(steps(all, &Range { mips: (top, levels), slices: (first, slices) }), expected);
    }
}

/// あふれる番は拒み、画素の並びは段の歩幅と寸法を写す。
#[test]
fn far_numbers_are_refused() {
    assert_eq!(steps(3, &Range { mips: (0, 2), slices: (0xFFFF_FFFE, u32::MAX) }), None);
    let part = made(2, 1).part(1).expect("ある番");
    let found = grid(part.level);
    assert_eq!((found.row, found.slice, found.size), (part.level.row, part.level.slice, [32, 16, 1]));
}
