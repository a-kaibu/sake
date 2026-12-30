//! 速い経路の開き方と、表の写し。

use super::generations::{PROTS, SEEN, one_page};
use super::writes::narrow;
use super::memory_layout::layout;

use proptest::prelude::*;
use sake_mem::mem::Memory;
use sake_guestmem::backing::{Backing, Filled};
use sake_guestmem::region::{Region, RegionSource, VecRegion};

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    /// 速い経路の領域の先頭は、実行器が渡したもの (`with_blocks`) だけ。渡さなければ (参照実行器) 速い経路は
    /// 開かず、表があっても全てのアクセスが遅い経路を通る。領域 (wasmi の Store の中でも) に番地を尋ねない。
    #[test]
    fn the_fast_path_opens_only_with_the_base_the_executor_gives(
        base in prop::option::of(any::<u32>()),
        index in 0usize..4,
        in_wasmi in any::<bool>(),
    ) {
        let region: Box<dyn Region> = if in_wasmi {
            Box::new(sake_wasmi::Wasmi::new().unwrap().region())
        } else {
            Box::new(VecRegion::default())
        };
        let mut layout = layout(region);
        let (page, _) = layout.pages[index];
        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region).with_blocks(base);
        narrow(&mut memory).missed(page << 12, false);
        prop_assert_eq!(narrow(&mut memory).fast().map(|fast| fast.region), base);
        // 同じ表のまま、番地を渡さずに作り直したアクセスは速い経路を開かない。
        let mut plain = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
        prop_assert!(narrow(&mut plain).fast().is_none());
    }
}

/// 表の全ての項目の写し。
fn whole(memory: &Memory<'_>) -> Vec<u8> {
    let mut out = vec![0; sake_guestmem::tlb::TLB_WORDS.checked_mul(4).unwrap()];
    assert!(Backing::<u32, sake_guestmem::Page>::fast(memory).unwrap().table.copy_to(&mut out));
    out
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    /// 外れた頁を載せた答えが一つの項目なら、載せる前の写しのその項目だけを写し直したものは、表の全てを写したものと
    /// 同じ (コードの頁を守る・忘れる・対応を変える操作を間に挟んでも)。合わせた後の二度目の載せは、いつも一つの項目。
    #[test]
    fn a_table_copied_entry_by_entry_equals_the_whole_copy(
        steps in prop::collection::vec((0usize..5, any::<bool>(), 0u8..8, 0usize..5, 0usize..4), 1..30),
    ) {
        let mut layout = layout(Box::new(VecRegion::default()));
        for (page, write, change, other, prot) in steps {
            if change == 0 {
                // 無い頁の権限は変えられない (拒まれて何も変わらない)。
                let changed = layout.backings.protect(&mut layout.kernel, layout.process, one_page(SEEN[other]), PROTS[prot]);
                prop_assert_eq!(changed.is_ok(), other != 4);
            }
            let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region).with_blocks(Some(0));
            if change == 1 {
                memory.protect_code(sake_guestmem::Page::numbered(SEEN[other]).unwrap());
            } else if change == 2 {
                narrow(&mut memory).release_code();
            }
            let addr = SEEN[page] << 12;
            if narrow(&mut memory).fast().is_none() {
                narrow(&mut memory).missed(addr, write);
            }
            for again in [false, true] {
                let mut copy = whole(&memory);
                let filled = narrow(&mut memory).missed(addr, write);
                if let Filled::Only(slot) = filled {
                    let at = usize::try_from(slot).unwrap().checked_mul(12).unwrap();
                    prop_assert!(narrow(&mut memory).fast().unwrap().table.copy_entry(slot, &mut copy[at..at.strict_add(12)]));
                    prop_assert_eq!(copy, whole(&memory));
                }
                prop_assert!(!again || matches!(filled, Filled::Only(_)), "二度目の載せが {:?}", filled);
            }
        }
    }
}
