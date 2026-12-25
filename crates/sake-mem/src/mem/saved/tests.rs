use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, ProcessId};
use proptest::prelude::*;
use sake_guestmem::PAGE_BITS;
use sake_guestmem::region::VecRegion;
use sake_save::{read, write};

use super::*;

const LEN: u64 = 1 << PAGE_BITS;
const CAPACITY: u64 = 64 * LEN;

fn kernel() -> (Kernel, ProcessId) {
    let mut kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0;
    let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(LEN).unwrap()).unwrap();
    (kernel, process)
}

/// `kernel` を保存して、別の実行インスタンスとして読む。
fn reopened(kernel: &Kernel) -> Kernel {
    Kernel::load(kernel.save().unwrap().as_bytes(), InstanceId::new(2)).unwrap().0
}

/// `backing` の全体。
fn whole(backings: &Backings, region: &VecRegion, backing: BackingId) -> Option<Vec<u8>> {
    let (_, len) = backings.layout.locate(backing)?;
    let mut out = vec![0; usize::clamped(len)];
    backings.read(region, backing, 0, &mut out).then_some(out)
}

proptest! {
    /// 置く、書く、回収するをどう並べても、保存を読んだ表は、新しい領域で同じ内容を見せ、その後の操作にも同じように答える。
    #[test]
    fn saved_contents_come_back_in_a_new_region(
        sizes in prop::collection::vec((1u64..4).prop_map(|pages| pages.saturating_mul(LEN)), 1..6),
        writes in prop::collection::vec((0usize..6, 0u64..4 * LEN, prop::collection::vec(any::<u8>(), 1..40)), 0..12),
        removed in prop::collection::btree_set(0usize..6, 0..4),
        image in 0usize..6,
        bits in any::<u64>(),
    ) {
        let (mut kernel, process) = kernel();
        let mut backings = Backings::new(&mut kernel, CAPACITY).unwrap();
        let mut region = VecRegion::default();
        let mut held = Vec::new();
        for size in &sizes {
            let backing = kernel.create_backing(process, *size).unwrap();
            backings.insert(&mut region, backing, *size).unwrap();
            held.push(backing);
        }
        let waiting = kernel.create_backing(process, 2 * CAPACITY).unwrap();
        prop_assert_eq!(backings.insert(&mut region, waiting, 2 * CAPACITY), Err(OutOfHostMemory));
        for (which, offset, bytes) in &writes {
            if let Some(backing) = held.get(*which) {
                backings.write(&mut region, *backing, *offset, bytes);
            }
        }
        if let Some(backing) = held.get(image) {
            backings.defer_copies(process, *backing, 0x40_0000, vec![bits]);
        }
        backings.copying.insert(process);
        for at in removed.iter().rev().filter(|at| **at < held.len()) {
            let backing = held[*at];
            kernel.release_backing(process, backing).unwrap();
            backings.remove(backing).unwrap();
        }

        let bytes = write(&backings.saved(&region).unwrap());
        let mut later = reopened(&kernel);
        let mut fresh = VecRegion::default();
        let mut back = Backings::restored(&mut later, &mut fresh, CAPACITY, read(&bytes).unwrap()).unwrap();

        for backing in &held {
            prop_assert_eq!(whole(&back, &fresh, *backing), whole(&backings, &region, *backing));
        }
        prop_assert_eq!((back.len(), back.unplaced(), back.total_bytes(), back.peak_bytes()), (backings.len(), 1, backings.total_bytes(), backings.peak_bytes()));
        prop_assert_eq!((&back.copies, &back.copying), (&backings.copies, &backings.copying));
        prop_assert_eq!(write(&back.saved(&fresh).unwrap()), bytes);
        for backing in held.into_iter().chain([waiting]) {
            prop_assert_eq!(back.remove(backing), backings.remove(backing));
        }
    }
}

/// 一つの実体に一頁を書いた表の保存と、その kome の状態。
fn one_page() -> (Kernel, BackingId, SavedBackings) {
    let (mut kernel, process) = kernel();
    let mut backings = Backings::new(&mut kernel, CAPACITY).unwrap();
    let mut region = VecRegion::default();
    let backing = kernel.create_backing(process, LEN).unwrap();
    backings.insert(&mut region, backing, LEN).unwrap();
    backings.write(&mut region, backing, 0, &[7]);
    (kernel, backing, backings.saved(&region).unwrap())
}

fn restore(kernel: &mut Kernel, saved: SavedBackings) -> Option<RestoreError> {
    Backings::restored(kernel, &mut VecRegion::default(), CAPACITY, saved).err()
}

#[test]
fn contents_are_refused_without_their_kernel() {
    let (kernel_of_saved, backing, saved) = one_page();
    let mut missing = saved.clone();
    missing.placed.clear();
    assert_eq!(restore(&mut reopened(&kernel_of_saved), missing), Some(RestoreError::Mismatch));
    let mut longer = saved;
    longer.placed.get_mut(&backing).unwrap().len = 2 * LEN;
    assert_eq!(restore(&mut reopened(&kernel_of_saved), longer), Some(RestoreError::Mismatch));
}

#[test]
fn a_page_outside_its_backing_is_refused() {
    let (kernel, backing, saved) = one_page();
    for (page, len) in [(1, 1), (0, PAGE + 1), (u64::MAX, 1)] {
        let mut outside = saved.clone();
        outside.placed.get_mut(&backing).unwrap().pages = BTreeMap::from([(page, vec![1; usize::clamped(len)])]);
        assert_eq!(restore(&mut reopened(&kernel), outside), Some(RestoreError::Mismatch));
    }
}

/// 前の版が書いた保存を読める。kome の番号は、スロット、世代、発行元の順に書いてある。
#[test]
fn a_save_from_the_first_version_still_opens() {
    let (_, _, mut saved) = one_page();
    for bytes in saved.placed.values_mut() {
        bytes.pages = BTreeMap::from([(0, vec![7, 8])]);
    }
    let first: &[u8] = &[
        115, 97, 107, 101, 1, // 印と、並べ方の版
        1, 28, 27, 1, 9, 1, 1, 0, 2, 1, 1, 3, 1, 1, 2, 14, 1, 2, 128, 32, 2, 8, 7, 1, 1, 0, 2, 2, 7, 8, // 置いてある実体
        2, 0, 3, 2, 1, 0, 4, 0, 5, 2, 128, 32, // 置けなかった実体、写しのページ、複製を見せたプロセス、最大
    ];
    assert_eq!(write(&saved), first);
    assert_eq!(read(first), Ok(saved));
}
