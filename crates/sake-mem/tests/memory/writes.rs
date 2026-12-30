//! 見張った頁への書き込みの数え方。

use super::memory_kernel::PAGE;
use super::memory_layout::{layout, protect_all};
use sake_ordered::BTreeSet;

use kome::BackingId;
use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_mem::mem::Memory;
use sake_guestmem::backing::Backing;
use sake_guestmem::region::{Region, RegionSource, VecRegion};

/// 32 ビットの番地で引く側の [`Backing`] (番地の幅を決めるだけ)。
pub(super) fn narrow<'a, 'm>(memory: &'a mut Memory<'m>) -> &'a mut (impl Backing + use<'m>) {
    memory
}

/// 一つの書き込み: どのゲストの頁の、どこから、何バイト (頁 0x10 から 0x11 へ跨ぐこともある)。
fn write() -> impl Strategy<Value = (usize, u32, usize)> {
    (0usize..4, prop_oneof![0u32..16, 0xFF0u32..0x1000], 1usize..9)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    /// 領域は sake 自身のメモリの中 (参照実行器と V8) か、wasmi の Store の中。
    #[test]
    fn a_write_counts_exactly_when_it_reaches_a_watched_backing_page(
        watched in prop::collection::vec(0usize..4, 0..4),
        writes in prop::collection::vec(write(), 1..20),
        unwatch_at in 0usize..20,
        reclaim in 0usize..4,
        in_wasmi in any::<bool>(),
    ) {
        let region: Box<dyn Region> = if in_wasmi {
            Box::new(sake_wasmi::Wasmi::new().unwrap().region())
        } else {
            Box::new(VecRegion::default())
        };
        let mut layout = layout(region);
        protect_all(&mut layout);
        let pages = layout.pages;
        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
        let mut model: BTreeSet<(BackingId, u64)> = BTreeSet::new();
        for index in &watched {
            let (page, seen) = pages[*index];
            let before = narrow(&mut memory).watch_epoch();
            memory.watch(sake_guestmem::Page::numbered(page).unwrap());
            let added = model.insert(seen);
            // 見張りの集まりが変われば世代が進み、同じ頁を見張り直しても進まない。
            prop_assert_eq!(narrow(&mut memory).watch_epoch() != before, added, "見張り {:#x}", page);
        }
        for (at, (index, offset, len)) in writes.into_iter().enumerate() {
            if at == unwatch_at {
                let before = narrow(&mut memory).watch_epoch();
                narrow(&mut memory).unwatch();
                prop_assert_eq!(narrow(&mut memory).watch_epoch() != before, !model.is_empty(), "外す");
                model.clear();
            }
            let (page, (backing, first)) = pages[index];
            let addr = (page << 12).wrapping_add(offset);
            // 頁の終わりを越えた分は、0x10 なら 0x11 (同じ実体の次の頁)、ほかは何も無い所。
            let crosses = u64::from(offset).wrapping_add(u64::try_from(len).unwrap()) > PAGE;
            let reached: Vec<(BackingId, u64)> = if crosses { vec![(backing, first), (backing, first.wrapping_add(1))] } else { vec![(backing, first)] };
            let before = narrow(&mut memory).watch_epoch();
            let written = memory.write(Va::new(addr), &vec![0xA5; len]);
            prop_assert_eq!(written.is_ok(), !crosses || page == 0x10, "{:#x} {}", addr, len);
            let counted = narrow(&mut memory).watch_epoch() != before;
            let expected = written.is_ok() && reached.iter().any(|seen| model.contains(seen));
            prop_assert_eq!(counted, expected, "{:#x} {} 見張り {:?}", addr, len, model);
        }
        // 実体を回収すると、その実体の頁を見張っていたときだけ世代が進む。
        let before = narrow(&mut memory).watch_epoch();
        let (_, (reclaimed, _)) = pages[reclaim];
        prop_assert!(layout.backings.remove(reclaimed).is_ok(), "置いた実体を回収できない");
        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
        let held = model.iter().any(|(owner, _)| *owner == reclaimed);
        prop_assert_eq!(narrow(&mut memory).watch_epoch() != before, held, "回収 {:?} 見張り {:?}", reclaimed, model);
    }
}
