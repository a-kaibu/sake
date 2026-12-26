//! 書き込み時の複製 (FILE_MAP_COPY の見え方) の性質試験。互換層と同じ手順 (書く、書き込み時の複製で止まれば
//! [`Memory::roll_back`] で戻し、そのページを [`Backings::privatize`] で写して、はじめからやり直す) を、
//! 一度のアクセスの中の無作為な書き込みの列に行い、模型と比べる: 写した側は全ての書き込みが一度ずつ
//! 当たったバイト列に、元の実体は元のままになり、戻した直後は列の前と同じになる。

#[cfg(test)]
#[path = "common/memory_kernel.rs"]
mod memory_kernel;

#[cfg(test)]
mod copy_on_write {
    use super::memory_kernel::{PAGE, kernel};

    use kome::{BackingOffset, GuestAddr, GuestRange, Kernel, MapSource, MemFaultKind, ProcessId, Prot};
    use proptest::prelude::*;
    use sake_guestmem::region::{Region, VecRegion};
    use sake_mem::guest::Va;
    use sake_mem::mem::{Backings, Memory};

    /// 書き込み時の複製で見せる 2 頁の先頭。
    const VIEW: u32 = 0x10000;
    /// 同じ実体を読み取りで見せる別名の先頭。
    const ORIGINAL: u32 = 0x40000;
    const LEN: usize = 0x2000;

    /// 一度のアクセスの中の一つの書き込み (頁の境を跨ぐ所を多く選ぶ)。
    fn write() -> impl Strategy<Value = (usize, Vec<u8>)> {
        (prop_oneof![0usize..0x40, 0xFF0usize..0x1010, 0x1FC0usize..0x1FF0], prop::collection::vec(any::<u8>(), 1..16))
    }

    struct Space {
        kernel: Kernel,
        process: ProcessId,
        backings: Backings,
        region: VecRegion,
    }

    impl Space {
        fn new(initial: &[u8]) -> Space {
            let (mut kernel, process) = kernel();
            let mut backings = Backings::new(&mut kernel, 1 << 32).unwrap();
            let mut region = VecRegion::default();
            let shared = kernel.create_backing(process, PAGE.wrapping_mul(2)).unwrap();
            backings.insert(&mut region, shared, PAGE.wrapping_mul(2)).unwrap();
            assert!(backings.fill(&mut region, shared, initial));
            for (at, prot) in [(VIEW, Prot::READ_WRITE.copy_on_write()), (ORIGINAL, Prot::READ)] {
                let range = GuestRange::new(GuestAddr::new(u64::from(at)), PAGE.wrapping_mul(2)).unwrap();
                let source = MapSource::Backing { backing: shared, offset: BackingOffset::new(0) };
                backings.map(&mut kernel, process, range, source, prot).unwrap();
            }
            Space { kernel, process, backings, region }
        }

        fn read(&mut self, at: u32) -> Vec<u8> {
            let mut out = vec![0; LEN];
            let region: &mut dyn Region = &mut self.region;
            Memory::new(&self.kernel, self.process, &mut self.backings, region).read(Va::new(at), &mut out).unwrap();
            out
        }

        /// `addr` のページを新しい実体へ写す。
        fn privatize(&mut self, addr: GuestAddr) {
            let page = GuestRange::new(GuestAddr::new(addr.get() & !PAGE.wrapping_sub(1)), PAGE).unwrap();
            let copy = self.kernel.create_backing(self.process, PAGE).unwrap();
            self.backings.insert(&mut self.region, copy, PAGE).unwrap();
            self.backings.privatize(&mut self.kernel, &mut self.region, self.process, page, copy).unwrap();
            self.kernel.release_backing(self.process, copy).unwrap();
        }

        /// 書き込みの列を一度のアクセスとして行う。直した頁の数。
        fn access(&mut self, writes: &[(usize, Vec<u8>)]) -> Result<usize, TestCaseError> {
            let before = self.read(VIEW);
            // 写せる頁は 2 つなので、3 回目までに通る。
            for repaired in 0..=2 {
                let mut memory = Memory::new(&self.kernel, self.process, &mut self.backings, &mut self.region);
                let done = writes.iter().all(|(offset, data)| memory.write(Va::new(VIEW.wrapping_add(u32::try_from(*offset).unwrap())), data).is_ok());
                if done {
                    return Ok(repaired);
                }
                let fault = memory.fault().unwrap();
                prop_assert_eq!(fault.kind(), MemFaultKind::CopyOnWrite);
                prop_assert!(memory.roll_back());
                prop_assert_eq!(&self.read(VIEW), &before, "戻した直後は列の前と同じ");
                self.privatize(fault.addr());
            }
            Err(TestCaseError::fail("2 頁を写しても書けない"))
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

        /// 写して直すやり直しを経ても、書き込みは一度ずつ当たり、元の実体は変わらず、写すのは書いた頁だけ。
        #[test]
        fn a_copy_on_write_view_takes_every_write_once_and_keeps_the_original(
            seed in any::<u8>(),
            accesses in prop::collection::vec(prop::collection::vec(write(), 1..5), 1..5),
        ) {
            let initial: Vec<u8> = (0..LEN).map(|at| seed.wrapping_add(at.to_le_bytes()[0])).collect();
            let mut space = Space::new(&initial);
            let mut model = initial.clone();
            let mut written = [false; 2];
            let mut repaired = 0;
            for writes in &accesses {
                repaired = usize::saturating_add(repaired, space.access(writes)?);
                for (offset, data) in writes {
                    let end = offset.saturating_add(data.len());
                    model[*offset..end].copy_from_slice(data);
                    for at in *offset..end {
                        written[at >> 12] = true;
                    }
                }
                prop_assert_eq!(&space.read(VIEW), &model);
                prop_assert_eq!(&space.read(ORIGINAL), &initial);
            }
            prop_assert_eq!(repaired, written.iter().filter(|page| **page).count());
        }
    }
}
