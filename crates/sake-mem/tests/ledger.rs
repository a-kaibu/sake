//! 内容の台帳 ([`sake_mem::mem::Backings`]): 置けなかった実体は kome の回収を待って一度だけ消え、置いた実体は
//! 全て 0 から始まる (0 で埋め直すのは前に実体を置いたことのある所だけ)。

#[cfg(test)]
#[path = "common/memory_kernel.rs"]
mod memory_kernel;

#[cfg(test)]
mod ledger {
    use core::ops::Range;
    use super::memory_kernel::{PAGE, kernel};
    use kome::BackingId;
    use proptest::prelude::*;
    use sake_mem::mem::{Backings, OutOfHostMemory, Reclaimed, UnknownBacking};
    use sake_guestmem::region::{Region, RegionFull, VecRegion};

    /// 先頭から `cap` バイトまでしか伸ばせない領域 (ホストのメモリが足りなくなった実行器の模型)。
    #[derive(Default)]
    struct Capped {
        inner: VecRegion,
        cap: u64,
        /// 伸ばした長さ。
        len: u64,
        /// 0 で埋めたバイトの数の合計。
        zeroed: u64,
    }

    impl Capped {
        /// 伸ばした全体を 0xFF で埋める (置いてある実体と前に置いてあった実体が全てを書いた模型)。
        fn scribble(&mut self) {
            assert!(self.inner.write(0, &vec![0xFF; usize::try_from(self.len).unwrap()]));
        }

        /// 伸ばした全体のうち 0 のバイトの数。
        fn zeros(&self) -> u64 {
            let mut bytes = vec![0; usize::try_from(self.len).unwrap()];
            assert!(self.inner.read(0, &mut bytes));
            bytes.iter().filter(|byte| **byte == 0).count().try_into().unwrap()
        }
    }

    impl Region for Capped {
        fn reserve(&mut self, len: u64) -> Result<(), RegionFull> {
            if len > self.cap {
                return Err(RegionFull);
            }
            self.inner.reserve(len)?;
            self.len = self.len.max(len);
            Ok(())
        }
        fn read(&self, at: u64, out: &mut [u8]) -> bool {
            self.inner.read(at, out)
        }
        fn write(&mut self, at: u64, data: &[u8]) -> bool {
            self.inner.write(at, data)
        }
        fn zero(&mut self, span: Range<u64>) -> bool {
            self.zeroed = self.zeroed.saturating_add(span.end.saturating_sub(span.start));
            self.inner.zero(span)
        }
    }

    /// 内容の台帳の模型での一つの実体の状態。
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Model {
        Placed(u64),
        Unplaced,
    }

    /// 断片化 (置き場所の合計は足りるが続いた場所が無い) と、領域を伸ばせないことの両方で、置けなかった
    /// 実体は台帳に「置けなかった」で残り、kome の回収で一度だけ消える。二度目の回収と知らない実体の回収は
    /// 検出し、何も変えない。
    #[test]
    fn an_unplaced_backing_waits_for_its_reclaim_after_fragmentation_and_a_full_region() {
        let (mut kernel, process) = kernel();
        // 断片化: 4 頁の置き場所に 1 頁ずつ 4 つ置き、二つ目と四つ目を回収すると 2 頁空くが続いていない。
        let mut backings = Backings::new(&mut kernel, 4 * PAGE).unwrap();
        let mut region = VecRegion::default();
        let ones: Vec<BackingId> = (0..4).map(|_| kernel.create_backing(process, PAGE).unwrap()).collect();
        for backing in &ones {
            assert_eq!(backings.insert(&mut region, *backing, PAGE), Ok(()));
        }
        assert_eq!(backings.remove(ones[1]), Ok(Reclaimed::Freed));
        assert_eq!(backings.remove(ones[3]), Ok(Reclaimed::Freed));
        let two = kernel.create_backing(process, 2 * PAGE).unwrap();
        assert_eq!(backings.insert(&mut region, two, 2 * PAGE), Err(OutOfHostMemory));
        assert_eq!((backings.len(), backings.unplaced(), backings.total_bytes()), (2, 1, 2 * PAGE));
        assert_eq!(backings.insert(&mut region, two, PAGE), Err(OutOfHostMemory), "回収を待つ実体には置かない");
        assert_eq!((backings.len(), backings.unplaced(), backings.total_bytes()), (2, 1, 2 * PAGE));
        // 一頁なら空いた所に置ける (断片化した置き場所は使える)。
        let one = kernel.create_backing(process, PAGE).unwrap();
        assert_eq!(backings.insert(&mut region, one, PAGE), Ok(()));
        assert_eq!(backings.remove(two), Ok(Reclaimed::Unplaced));
        assert_eq!(backings.remove(two), Err(UnknownBacking), "二度目の回収");
        let never = kernel.create_backing(process, PAGE).unwrap();
        assert_eq!(backings.remove(never), Err(UnknownBacking), "置こうとしたことの無い実体");
        assert_eq!((backings.len(), backings.unplaced(), backings.total_bytes()), (3, 0, 3 * PAGE));
        for backing in [ones[0], ones[2], one] {
            assert_eq!(backings.remove(backing), Ok(Reclaimed::Freed));
        }
        assert!(backings.is_empty());

        // 領域を伸ばせない: 置き場所はあるが、領域は 2 頁までしか伸びない。
        let mut backings = Backings::new(&mut kernel, 1 << 32).unwrap();
        let mut region = Capped { cap: 2 * PAGE, ..Capped::default() };
        let first = kernel.create_backing(process, 2 * PAGE).unwrap();
        let refused = kernel.create_backing(process, PAGE).unwrap();
        assert_eq!(backings.insert(&mut region, first, 2 * PAGE), Ok(()));
        assert_eq!(backings.insert(&mut region, refused, PAGE), Err(OutOfHostMemory));
        assert_eq!((backings.len(), backings.unplaced(), backings.total_bytes(), backings.is_empty()), (1, 1, 2 * PAGE, false));
        assert_eq!(backings.remove(first), Ok(Reclaimed::Freed));
        assert!(!backings.is_empty(), "置けなかった実体の回収を待っている");
        assert_eq!(backings.remove(refused), Ok(Reclaimed::Unplaced));
        assert!(backings.is_empty());
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

        /// 無作為な置く・回収の列を、台帳の模型 (置いた・置けなかった・無い) と比べる。置き場所は小さく、
        /// 領域も途中までしか伸びないので、断片化と領域の不足の両方で置けないことが起こる。
        #[test]
        fn an_unplaced_backing_waits_for_its_reclaim(
            ops in prop::collection::vec((any::<bool>(), 1u64..4, 0usize..8), 1..40),
            cap in 2u64..8,
        ) {
            let (mut kernel, process) = kernel();
            let mut backings = Backings::new(&mut kernel, 6 * PAGE).unwrap();
            let mut region = Capped { cap: cap.wrapping_mul(PAGE), ..Capped::default() };
            let mut model: Vec<(BackingId, Model)> = Vec::new();
            let mut gone: Vec<BackingId> = Vec::new();
            for (insert, pages, at) in ops {
                if insert {
                    let backing = kernel.create_backing(process, pages.wrapping_mul(PAGE)).unwrap();
                    let placed = backings.insert(&mut region, backing, pages.wrapping_mul(PAGE));
                    model.push((backing, if placed.is_ok() { Model::Placed(pages.wrapping_mul(PAGE)) } else { Model::Unplaced }));
                    // 台帳にある実体は、どちらの状態でも二度は置かない (何も変えない)。
                    let before = (backings.len(), backings.unplaced(), backings.total_bytes());
                    prop_assert_eq!(backings.insert(&mut region, backing, PAGE), Err(OutOfHostMemory));
                    prop_assert_eq!((backings.len(), backings.unplaced(), backings.total_bytes()), before);
                } else if at < model.len() {
                    let (backing, state) = model.remove(at);
                    let want = match state {
                        Model::Placed(_) => Reclaimed::Freed,
                        Model::Unplaced => Reclaimed::Unplaced,
                    };
                    prop_assert_eq!(backings.remove(backing), Ok(want));
                    gone.push(backing);
                } else if let Some(backing) = at.checked_rem(gone.len()).and_then(|at| gone.get(at)) {
                    let before = (backings.len(), backings.unplaced(), backings.total_bytes());
                    prop_assert_eq!(backings.remove(*backing), Err(UnknownBacking));
                    prop_assert_eq!((backings.len(), backings.unplaced(), backings.total_bytes()), before);
                }
                let placed: Vec<u64> = model.iter().filter_map(|(_, state)| match state {
                    Model::Placed(len) => Some(*len),
                    Model::Unplaced => None,
                }).collect();
                prop_assert_eq!(backings.len(), placed.len());
                prop_assert_eq!(backings.total_bytes(), placed.iter().sum::<u64>());
                prop_assert_eq!(backings.unplaced(), model.len().saturating_sub(placed.len()));
                prop_assert_eq!(backings.is_empty(), model.is_empty());
            }
        }

        /// 置いた実体は全て 0 から始まる (前の実体が書いた所に置いても)。0 で埋め直すのは前に実体を置いたことの
        /// ある所だけで、領域を伸ばした分 (伸ばしたときに 0) はもう一度埋めない。置くたびに、置いてある実体が
        /// 全てを書いた状態 (伸ばした全体を 0xFF) にしてから置く。
        #[test]
        fn placing_zeroes_only_what_a_backing_touched_before(ops in prop::collection::vec((any::<bool>(), 1u64..4, 0usize..8), 1..40)) {
            let (mut kernel, process) = kernel();
            let mut backings = Backings::new(&mut kernel, 8 * PAGE).unwrap();
            let mut region = Capped { cap: 8 * PAGE, ..Capped::default() };
            let mut placed: Vec<BackingId> = Vec::new();
            for (insert, pages, at) in ops {
                if insert {
                    let len = pages.wrapping_mul(PAGE);
                    region.scribble();
                    let (before_len, before_zeroed) = (region.len, region.zeroed);
                    let backing = kernel.create_backing(process, len).unwrap();
                    if backings.insert(&mut region, backing, len).is_ok() {
                        placed.push(backing);
                        prop_assert_eq!(region.zeros(), len, "置いた実体の全てが 0、他は書いたまま");
                        let grown = region.len.saturating_sub(before_len);
                        prop_assert_eq!(region.zeroed.saturating_sub(before_zeroed).saturating_add(grown), len, "伸ばした分は埋め直さない");
                    } else {
                        prop_assert_eq!(backings.remove(backing), Ok(Reclaimed::Unplaced));
                    }
                } else if at < placed.len() {
                    prop_assert_eq!(backings.remove(placed.remove(at)), Ok(Reclaimed::Freed));
                }
            }
        }
    }
}
