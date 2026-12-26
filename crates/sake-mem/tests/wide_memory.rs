//! 64 ビットの CPU から見たメモリ ([`sake_isa::Bus`] の [`Addr64`]): 無作為な対応・保護・読み書き・命令の取り出しの列を、
//! 頁ごとの内容と権限だけの模型と比べる。下の 32 ビットが同じ番地の頁と、空間の端の頁を混ぜる。

#[cfg(test)]
mod wide_memory {
    use kome::{AddrWidth, BackingId, BackingOffset, GuestAddr, GuestRange, InstanceId, Kernel, Limits, MapSource, PageSize, ProcessId, Prot};
    use proptest::prelude::*;
    use sake_mem::mem::{Backings, Memory};
    use sake_guestmem::region::VecRegion;
    use sake_isa::{Access, Addr64, Bus, Cause, MemFault};

    const PAGE: u64 = 1 << sake_guestmem::PAGE_BITS;

    /// 頁の番号。二つ目は一つ目と下の 32 ビットが同じ。最後の二つは、符号を広げた番地の下の半分の端と、空間の終わりの手前。
    const PAGES: [u64; 6] = [0x10, 0x10_0010, 0x10_0011, 0x7_FFFF_FFFE, 0x7_FFFF_FFFF, 0xF_FFFF_FFFF_FFFE];

    const PROTS: [Prot; 4] = [Prot::READ, Prot::READ_WRITE, Prot::READ_EXECUTE, Prot::NONE];

    #[derive(Clone, Debug)]
    enum Op {
        Map(usize, usize),
        Unmap(usize),
        Protect(usize, usize),
        Load(usize, u64, usize),
        Fetch(usize, u64, usize),
        Store(usize, u64, Vec<u8>),
    }

    fn op() -> impl Strategy<Value = Op> {
        let page = 0..PAGES.len();
        let place = prop_oneof![0..20_u64, PAGE - 20..PAGE];
        prop_oneof![
            (page.clone(), 0..4_usize).prop_map(|(page, prot)| Op::Map(page, prot)),
            page.clone().prop_map(Op::Unmap),
            (page.clone(), 0..4_usize).prop_map(|(page, prot)| Op::Protect(page, prot)),
            (page.clone(), place.clone(), 0..40_usize).prop_map(|(page, at, len)| Op::Load(page, at, len)),
            (page.clone(), place.clone(), 0..40_usize).prop_map(|(page, at, len)| Op::Fetch(page, at, len)),
            (page, place, prop::collection::vec(any::<u8>(), 0..40)).prop_map(|(page, at, data)| Op::Store(page, at, data)),
        ]
    }

    /// 頁ごとの権限の選び方 (対応が無ければ `None`) と内容。
    #[derive(Clone)]
    struct Model {
        prots: [Option<usize>; PAGES.len()],
        contents: Vec<Vec<u8>>,
    }

    impl Model {
        /// 番地の頁と、頁の中の位置。
        fn place(at: u64) -> (Option<usize>, usize) {
            (PAGES.iter().position(|page| *page == at / PAGE), usize::try_from(at % PAGE).unwrap())
        }

        /// 範囲の全てへ `access` できるか。できなければ最初に触れられない番地。
        fn check(&self, at: u64, len: usize, access: Access) -> Result<(), MemFault<Addr64>> {
            for step in 0..u64::try_from(len).unwrap() {
                let here = at.wrapping_add(step);
                let cause = match Self::place(here).0.and_then(|page| self.prots[page]) {
                    None => Cause::NotPresent,
                    Some(prot) => match (access, prot) {
                        (Access::Read, 0..=2) | (Access::Write, 1) | (Access::Execute, 2) => continue,
                        _ => Cause::Protection,
                    },
                };
                return Err(MemFault { addr: Addr64::new(here), access, cause });
            }
            Ok(())
        }

        fn byte(&mut self, at: u64) -> &mut u8 {
            let (page, offset) = Self::place(at);
            &mut self.contents[page.unwrap()][offset]
        }
    }

    struct Machine {
        kernel: Kernel,
        process: ProcessId,
        backings: Backings,
        region: VecRegion,
        backing: BackingId,
    }

    impl Machine {
        fn new() -> Machine {
            let mut kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0;
            let (process, _) = kernel.create_process(AddrWidth::Bits64, PageSize::new(PAGE).unwrap()).unwrap();
            let mut backings = Backings::new(&mut kernel, 1 << 32).unwrap();
            let mut region = VecRegion::default();
            let len = PAGE.checked_mul(u64::try_from(PAGES.len()).unwrap()).unwrap();
            let backing = kernel.create_backing(process, len).unwrap();
            backings.insert(&mut region, backing, len).unwrap();
            Machine { kernel, process, backings, region, backing }
        }

        fn range(page: usize) -> GuestRange {
            GuestRange::new(GuestAddr::new(PAGES[page].checked_mul(PAGE).unwrap()), PAGE).unwrap()
        }

        fn memory(&mut self) -> Memory<'_> {
            Memory::new(&self.kernel, self.process, &mut self.backings, &mut self.region)
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

        /// 範囲の全てが許されていれば全てを読み書きし、そうでなければ何も変えずに、最初に触れられない番地を答える。
        #[test]
        fn wide_accesses_are_whole_or_change_nothing(ops in prop::collection::vec(op(), 1..60)) {
            let mut machine = Machine::new();
            let mut model = Model { prots: [None; PAGES.len()], contents: vec![vec![0; 1 << sake_guestmem::PAGE_BITS]; PAGES.len()] };
            for op in ops {
                match op {
                    Op::Map(page, prot) if model.prots[page].is_none() => {
                        let source = MapSource::Backing { backing: machine.backing, offset: BackingOffset::new(PAGE.checked_mul(u64::try_from(page).unwrap()).unwrap()) };
                        machine.backings.map(&mut machine.kernel, machine.process, Machine::range(page), source, PROTS[prot]).unwrap();
                        model.prots[page] = Some(prot);
                    }
                    Op::Unmap(page) => {
                        machine.backings.unmap(&mut machine.kernel, machine.process, Machine::range(page)).unwrap();
                        model.prots[page] = None;
                    }
                    Op::Protect(page, prot) if model.prots[page].is_some() => {
                        machine.backings.protect(&mut machine.kernel, machine.process, Machine::range(page), PROTS[prot]).unwrap();
                        model.prots[page] = Some(prot);
                    }
                    Op::Map(..) | Op::Protect(..) => {}
                    Op::Load(page, at, len) | Op::Fetch(page, at, len) => {
                        let access = if matches!(op, Op::Load(..)) { Access::Read } else { Access::Execute };
                        let at = PAGES[page].checked_mul(PAGE).unwrap().checked_add(at).unwrap();
                        let expected = model.check(at, len, access);
                        // 同じ所を続けて二度読む (二度目の取り出しは覚えた頁から読む)。
                        for _ in 0..2 {
                            let mut out = vec![0xEE; len];
                            let mut memory = machine.memory();
                            let read = if access == Access::Read { memory.load(Addr64::new(at), &mut out) } else { memory.fetch(Addr64::new(at), &mut out) };
                            prop_assert_eq!(memory.broken(), None);
                            prop_assert_eq!(read, expected, "{:?} {:#x}", access, at);
                            let seen: Vec<u8> = (at..).take(len).map(|at| if expected.is_ok() { *model.byte(at) } else { 0xEE }).collect();
                            prop_assert_eq!(out, seen);
                        }
                    }
                    Op::Store(page, at, data) => {
                        let at = PAGES[page].checked_mul(PAGE).unwrap().checked_add(at).unwrap();
                        let expected = model.check(at, data.len(), Access::Write);
                        let mut memory = machine.memory();
                        prop_assert_eq!(memory.store(Addr64::new(at), &data), expected, "{:#x}", at);
                        prop_assert_eq!(memory.broken(), None);
                        if expected.is_ok() {
                            for (at, byte) in (at..).zip(data) {
                                *model.byte(at) = byte;
                            }
                        }
                    }
                }
            }
            // 書かなかった所も変わっていない。
            for (page, contents) in model.contents.iter().enumerate() {
                machine.backings.unmap(&mut machine.kernel, machine.process, Machine::range(page)).unwrap();
                let source = MapSource::Backing { backing: machine.backing, offset: BackingOffset::new(PAGE.checked_mul(u64::try_from(page).unwrap()).unwrap()) };
                machine.backings.map(&mut machine.kernel, machine.process, Machine::range(page), source, Prot::READ).unwrap();
                let mut out = vec![0xEE; contents.len()];
                prop_assert_eq!(machine.memory().load(Addr64::new(PAGES[page].checked_mul(PAGE).unwrap()), &mut out), Ok(()));
                prop_assert_eq!(&out, contents);
            }
        }
    }
}
