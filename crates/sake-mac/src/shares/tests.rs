//! 番号の選び方と、ファイルの位置の範囲の計算。

use proptest::prelude::*;
use kome::Prot;
use sake_ordered::BTreeSet;
use sake_process::areas::{Area, Kind, Marks};

use super::{CHUNK, chunk_of, part, shown_end, unused};

const PAGE: u64 = 4096;

/// 番地の端の近くも含む始まり。
fn base() -> impl Strategy<Value = u64> {
    prop_oneof![Just(0_u64), Just(1 << 32), Just(u64::MAX - 1000 * PAGE + 1), any::<u64>().prop_map(|at| (at % (1 << 50)).saturating_mul(PAGE))]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 選ぶ番号は使われておらず、それより小さい番号は全て使われている。
    #[test]
    fn numbers_are_the_first_free(taken in prop::collection::btree_set(0..16_u32, 0..16)) {
        let taken: BTreeSet<u32> = taken.into_iter().collect();
        let number = unused(taken.iter().copied()).unwrap();
        let below: BTreeSet<u32> = (0..number).collect();
        prop_assert!(!taken.contains(&number) && below.is_subset(&taken));
    }

    /// 範囲に見えているファイルの位置は、そのページの番地が範囲の中にあり、求める範囲にも入る所。
    #[test]
    fn a_part_is_what_both_hold(origin in any::<u64>(), first in base(), pages in 1_u64..40, from in 0_u64..60, length in 0_u64..60, shift in 0_u64..60) {
        // (範囲は、ファイルの `shift` ページ目から後の `pages` ページ)
        let start = first.min(u64::MAX - 100 * PAGE + 1);
        let held = start.saturating_add(pages.saturating_mul(PAGE));
        let origin = if origin % 2 == 0 { start.wrapping_sub(shift.saturating_mul(PAGE)) } else { start };
        let area = Area { start, end: held, prot: Prot::NONE, kind: Kind::Shown(0), locked: false, marks: Marks::default() };
        let range = from.saturating_mul(PAGE)..from.saturating_add(length).saturating_mul(PAGE);
        let seen = part(&area, origin, &range);
        for page in 0..130_u64 {
            let at = page.saturating_mul(PAGE);
            let address = origin.wrapping_add(at);
            let both = range.contains(&at) && (start..held).contains(&address);
            prop_assert_eq!(seen.contains(&at), both, "page {}", page);
        }
    }

    /// 区切りの始まりは、`at` 以下の最も大きい区切りの倍数。
    #[test]
    fn a_chunk_starts_at_or_below(at in any::<u64>()) {
        let base = chunk_of(at);
        prop_assert!(base.is_multiple_of(CHUNK) && base <= at && at.saturating_sub(base) < CHUNK);
    }

    /// 見せる終わりは、大きさ以上の最も小さいページの境。回るなら断る。
    #[test]
    fn a_file_shows_to_the_end_of_its_last_page(size in prop_oneof![0_u64..100_000, any::<u64>(), (0_u64..10_000).prop_map(|below| u64::MAX.saturating_sub(below))]) {
        let wide = u128::from(size).div_ceil(u128::from(PAGE)).saturating_mul(u128::from(PAGE));
        prop_assert_eq!(shown_end(size).ok(), u64::try_from(wide).ok());
    }
}
