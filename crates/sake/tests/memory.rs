//! ゲストのメモリの見張り ([`sake_guestmem::backing::Backing::watch`]): 見張った頁に見えている実体の頁への
//! 書き込みは、どのアドレス (同じ実体の別名の頁) から書いても数え、それ以外の書き込みは数えない。
//! 無作為な見張りと書き込みの列を、実体の頁の模型と比べる (性質試験)。
//!
//! 頁の世代 ([`sake_guestmem::backing::Backing::generation`]): 頁に見えるバイト (どの実体のどの頁か)・頁の
//! 権限・その実体の頁の内容のどれかが変われば必ず変わり、一つの実体の区間に見えている頁では、他の
//! 頁の対応・保護の変更では変わらない。無作為な対応・保護・書き込みの列を模型と比べる。

#[cfg(test)]
mod memory {
    use std::collections::BTreeSet;

    use kome::{AddrWidth, BackingId, BackingOffset, GuestAddr, GuestRange, InstanceId, Kernel, Limits, MapSource, PageSize, ProcessId, Prot};
    use proptest::prelude::*;
    use sake::guest::Va;
    use sake::mem::{Backings, Memory, OutOfHostMemory, Reclaimed, UnknownBacking};
    use sake_guestmem::backing::Backing;
    use sake_guestmem::region::{Region, RegionFull, RegionSource, VecRegion};

    const PAGE: u64 = 1 << sake_guestmem::PAGE_BITS;

    /// ゲストの頁 (アドレスを 12 ビットずらした番号) と、そこに見える (実体、実体の中の頁)。
    /// 0x10・0x11 は実体 b の頁 0・1、0x20 は b の頁 1 の別名、0x30 は別の実体 c の頁 0。
    struct Layout {
        kernel: Kernel,
        process: ProcessId,
        backings: Backings,
        region: Box<dyn Region>,
        pages: [(u32, (BackingId, u64)); 4],
    }

    /// 既定の上限の kome と、32 ビットのプロセス一つ。
    fn kernel() -> (Kernel, ProcessId) {
        let mut kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0;
        let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(PAGE).unwrap()).unwrap();
        (kernel, process)
    }

    fn layout(mut region: Box<dyn Region>) -> Layout {
        let (mut kernel, process) = kernel();
        let mut backings = Backings::new(&mut kernel, 1 << 32).unwrap();
        let b = kernel.create_backing(process, 2 * PAGE).unwrap();
        let c = kernel.create_backing(process, PAGE).unwrap();
        backings.insert(&mut *region, b, 2 * PAGE).unwrap();
        backings.insert(&mut *region, c, PAGE).unwrap();
        for (at, len, backing, offset) in [(0x10000, 2 * PAGE, b, 0), (0x20000, PAGE, b, PAGE), (0x30000, PAGE, c, 0)] {
            let range = GuestRange::new(GuestAddr::new(at), len).unwrap();
            let source = MapSource::Backing { backing, offset: BackingOffset::new(offset) };
            kernel.map(process, range, source, Prot::READ_WRITE).unwrap();
        }
        Layout { kernel, process, backings, region, pages: [(0x10, (b, 0)), (0x11, (b, 1)), (0x20, (b, 1)), (0x30, (c, 0))] }
    }

    /// 実体の全ての頁 (b の 0・1 と c の 0) を、実行できる別名 0x50・0x51・0x52 から翻訳したコードの頁として守る。
    /// 実際の見張りと世代の確かめはブロックの頁 (守ったコードの頁) にしかかからず、守った頁への書き込みは
    /// 速い経路の表を通らずに必ず数える。守っていない頁は、遅い経路で一度書いた後は表から書き、数えない。
    fn protect_all(layout: &mut Layout) {
        let (b, c) = (layout.pages[0].1.0, layout.pages[3].1.0);
        for (at, len, backing) in [(0x50000, 2 * PAGE, b), (0x52000, PAGE, c)] {
            let range = GuestRange::new(GuestAddr::new(at), len).unwrap();
            let source = MapSource::Backing { backing, offset: BackingOffset::new(0) };
            layout.kernel.map(layout.process, range, source, Prot::READ_EXECUTE).unwrap();
        }
        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
        for page in [0x50, 0x51, 0x52] {
            assert!(memory.protect_code(sake_guestmem::Page::numbered(page).unwrap()));
        }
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
                let before = memory.watch_epoch();
                memory.watch(sake_guestmem::Page::numbered(page).unwrap());
                let added = model.insert(seen);
                // 見張りの集まりが変われば世代が進み、同じ頁を見張り直しても進まない。
                prop_assert_eq!(memory.watch_epoch() != before, added, "見張り {:#x}", page);
            }
            for (at, (index, offset, len)) in writes.into_iter().enumerate() {
                if at == unwatch_at {
                    let before = memory.watch_epoch();
                    memory.unwatch();
                    prop_assert_eq!(memory.watch_epoch() != before, !model.is_empty(), "外す");
                    model.clear();
                }
                let (page, (backing, first)) = pages[index];
                let addr = (page << 12).wrapping_add(offset);
                // 頁の終わりを越えた分は、0x10 なら 0x11 (同じ実体の次の頁)、ほかは何も無い所。
                let crosses = u64::from(offset).wrapping_add(u64::try_from(len).unwrap()) > PAGE;
                let reached: Vec<(BackingId, u64)> = if crosses { vec![(backing, first), (backing, first.wrapping_add(1))] } else { vec![(backing, first)] };
                let before = memory.watch_epoch();
                let written = memory.write(Va::new(addr), &vec![0xA5; len]);
                prop_assert_eq!(written.is_ok(), !crosses || page == 0x10, "{:#x} {}", addr, len);
                let counted = memory.watch_epoch() != before;
                let expected = written.is_ok() && reached.iter().any(|seen| model.contains(seen));
                prop_assert_eq!(counted, expected, "{:#x} {} 見張り {:?}", addr, len, model);
            }
            // 実体を回収すると、その実体の頁を見張っていたときだけ世代が進む。
            let before = memory.watch_epoch();
            let (_, (reclaimed, _)) = pages[reclaim];
            prop_assert!(layout.backings.remove(reclaimed).is_ok(), "置いた実体を回収できない");
            let memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
            let held = model.iter().any(|(owner, _)| *owner == reclaimed);
            prop_assert_eq!(memory.watch_epoch() != before, held, "回収 {:?} 見張り {:?}", reclaimed, model);
        }
    }

    /// 世代の試験の頁: ゲストの頁 0x10・0x11・0x20・0x30 と、初めは何も無い 0x40。
    const SEEN: [u32; 5] = [0x10, 0x11, 0x20, 0x30, 0x40];
    /// 権限の選び方。
    const PROTS: [Prot; 4] = [Prot::READ, Prot::READ_WRITE, Prot::READ_EXECUTE, Prot::READ_WRITE_EXECUTE];

    /// 一つの操作: 頁を (実体の選び方、実体の中の頁、権限) で対応づけ直す・外す・権限を変える・書く。
    #[derive(Clone, Copy, Debug)]
    enum Op {
        Map(usize, bool, u64, usize),
        Unmap(usize),
        Protect(usize, usize),
        Write(usize, u32),
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            (0usize..5, any::<bool>(), 0u64..2, 0usize..4).prop_map(|(page, which, at, prot)| Op::Map(page, which, at, prot)),
            (0usize..5).prop_map(Op::Unmap),
            (0usize..5, 0usize..4).prop_map(|(page, prot)| Op::Protect(page, prot)),
            (0usize..5, 0u32..0xFFC).prop_map(|(page, offset)| Op::Write(page, offset)),
        ]
    }

    fn one_page(page: u32) -> GuestRange {
        GuestRange::new(GuestAddr::new(u64::from(page) << 12), PAGE).unwrap()
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

        /// 頁の世代は、頁に見える実体の頁・権限・その実体の頁の書き込みの数 (模型) が変われば変わり、
        /// 頁が一つの実体の区間に見えている間は、模型が同じなら変わらない (他の頁の変更で訳し直さない)。
        #[test]
        fn a_page_generation_changes_exactly_when_its_bytes_or_protection_can_differ(ops in prop::collection::vec(op(), 1..30)) {
            let mut layout = layout(Box::new(VecRegion::default()));
            protect_all(&mut layout);
            let (b, c) = (layout.pages[0].1.0, layout.pages[3].1.0);
            // 模型: ゲストの頁ごとの (実体、実体の中の頁、権限)、実体の頁ごとの書き込みの数。
            let mut seen: Vec<Option<(BackingId, u64, usize)>> = vec![Some((b, 0, 1)), Some((b, 1, 1)), Some((b, 1, 1)), Some((c, 0, 1)), None];
            let mut writes: std::collections::BTreeMap<(BackingId, u64), u32> = std::collections::BTreeMap::new();
            let model = |seen: &[Option<(BackingId, u64, usize)>], writes: &std::collections::BTreeMap<(BackingId, u64), u32>, index: usize| {
                seen[index].map(|(backing, at, prot)| (backing, at, prot, writes.get(&(backing, at)).copied().unwrap_or(0)))
            };
            // 頁の対応と保護 (mapping) は、いつも頁の世代の map と同じ (統括は内容を数えずに対応だけを確かめる)。
            let generations = |layout: &mut Layout| -> Result<(Option<sake_guestmem::backing::Stamp>, Vec<sake_guestmem::backing::Generation>), TestCaseError> {
                let memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
                let pages: Vec<sake_guestmem::Page> = SEEN.iter().map(|page| sake_guestmem::Page::numbered(*page).unwrap()).collect();
                let generations: Vec<sake_guestmem::backing::Generation> = pages.iter().map(|page| memory.generation(*page)).collect();
                let mappings: Vec<sake_guestmem::backing::MapId> = pages.iter().map(|page| memory.mapping(*page)).collect();
                let maps: Vec<sake_guestmem::backing::MapId> = generations.iter().map(|generation| generation.map).collect();
                prop_assert_eq!(mappings, maps, "頁の対応と保護が頁の世代の map と違う");
                Ok((memory.stamp(), generations))
            };
            // 印が前のどれかと同じなら、全ての頁の世代もその時と同じ (統括は印が同じ間は世代を数え直さない)。
            let mut stamps: Vec<(sake_guestmem::backing::Stamp, Vec<sake_guestmem::backing::Generation>)> = Vec::new();
            for op in ops {
                let before: Vec<_> = (0..5).map(|index| model(&seen, &writes, index)).collect();
                let (stamp, old) = generations(&mut layout)?;
                let stamp = stamp.ok_or_else(|| TestCaseError::fail("kome が知っているプロセスのメモリに印が無い"))?;
                if let Some((_, earlier)) = stamps.iter().find(|(seen, _)| *seen == stamp) {
                    prop_assert_eq!(earlier, &old, "印が同じなのに頁の世代が違う");
                }
                stamps.push((stamp, old.clone()));
                match op {
                    Op::Map(index, which, at, prot) => {
                        let backing = if which || at == 1 { b } else { c };
                        let range = one_page(SEEN[index]);
                        let unmapped = layout.backings.unmap(&mut layout.kernel, layout.process, range);
                        prop_assert_eq!(unmapped, Ok(if seen[index].is_some() { PAGE } else { 0 }));
                        let source = MapSource::Backing { backing, offset: BackingOffset::new(at.wrapping_mul(PAGE)) };
                        layout.backings.map(&mut layout.kernel, layout.process, range, source, PROTS[prot]).unwrap();
                        seen[index] = Some((backing, at, prot));
                    }
                    Op::Unmap(index) => {
                        let unmapped = layout.backings.unmap(&mut layout.kernel, layout.process, one_page(SEEN[index]));
                        prop_assert_eq!(unmapped, Ok(if seen[index].is_some() { PAGE } else { 0 }));
                        seen[index] = None;
                    }
                    Op::Protect(index, prot) => {
                        if seen[index].is_some() {
                            layout.backings.protect(&mut layout.kernel, layout.process, one_page(SEEN[index]), PROTS[prot]).unwrap();
                            seen[index] = seen[index].map(|(backing, at, _)| (backing, at, prot));
                        }
                    }
                    Op::Write(index, offset) => {
                        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
                        let written = memory.write(Va::new((SEEN[index] << 12) | offset), &[0x5A; 4]);
                        let writable = seen[index].is_some_and(|(_, _, prot)| prot % 2 == 1);
                        prop_assert_eq!(written.is_ok(), writable, "{:?}", op);
                        if let (Ok(()), Some((backing, at, _))) = (written, seen[index]) {
                            let count = writes.entry((backing, at)).or_insert(0);
                            *count = count.wrapping_add(1);
                        }
                    }
                }
                let (_, new) = generations(&mut layout)?;
                for index in 0..5 {
                    let now = model(&seen, &writes, index);
                    if now != before[index] {
                        prop_assert_ne!(new[index], old[index], "頁 {:#x} の中身か権限が変わったのに世代が同じ ({:?})", SEEN[index], op);
                    } else if now.is_some() {
                        prop_assert_eq!(new[index], old[index], "頁 {:#x} は何も変わらないのに世代が変わった ({:?})", SEEN[index], op);
                    }
                }
            }
        }
    }

    /// 読み書きの操作: 頁の対応 (世代の試験と同じ) か、ゲストのアドレス `(頁, 頁の中の位置)` からの読み書き。
    #[derive(Clone, Debug)]
    enum Access {
        Space(Op),
        Write(usize, u32, Vec<u8>),
        Read(usize, u32, usize),
        WriteWord(usize, u32, u32),
        ReadWord(usize, u32),
        Text(usize, u32, usize),
        Probe(usize, u32, usize, usize),
    }

    fn access() -> impl Strategy<Value = Access> {
        let at = (0usize..5, prop_oneof![0u32..8, 0xFF8u32..0x1000]);
        prop_oneof![
            2 => op().prop_filter("書き込みは下で", |op| !matches!(op, Op::Write(..))).prop_map(Access::Space),
            3 => (at.clone(), prop::collection::vec(prop_oneof![Just(0u8), any::<u8>()], 1..10)).prop_map(|((page, offset), data)| Access::Write(page, offset, data)),
            3 => (at.clone(), 0usize..10).prop_map(|((page, offset), len)| Access::Read(page, offset, len)),
            1 => (at.clone(), any::<u32>()).prop_map(|((page, offset), value)| Access::WriteWord(page, offset, value)),
            1 => at.clone().prop_map(|(page, offset)| Access::ReadWord(page, offset)),
            2 => (at.clone(), 0usize..12).prop_map(|((page, offset), limit)| Access::Text(page, offset, limit)),
            1 => (at, 0usize..10, 0usize..3).prop_map(|((page, offset), len, kind)| Access::Probe(page, offset, len, kind)),
        ]
    }

    /// 模型: ゲストの頁ごとの (実体、実体の中の頁、権限の選び方) と、実体ごとの内容。
    struct Bytes {
        seen: Vec<Option<(BackingId, u64, usize)>>,
        contents: std::collections::BTreeMap<BackingId, Vec<u8>>,
    }

    impl Bytes {
        /// ゲストのアドレスに見える (実体、実体の中の位置、権限の選び方)。
        fn at(&self, addr: u64) -> Option<(BackingId, usize, usize)> {
            let index = SEEN.iter().position(|page| u64::from(*page) == addr >> 12)?;
            let (backing, page, prot) = self.seen[index]?;
            Some((backing, usize::try_from(page.wrapping_mul(PAGE) | (addr & 0xFFF)).unwrap(), prot))
        }

        /// `addr` から `len` バイトが全て見えていて、`allowed` な権限か。
        fn reaches(&self, addr: u64, len: usize, allowed: impl Fn(usize) -> bool) -> bool {
            (0..len).all(|step| self.at(addr.wrapping_add(u64::try_from(step).unwrap())).is_some_and(|(_, _, prot)| allowed(prot)))
        }

        fn byte(&self, addr: u64) -> u8 {
            self.at(addr).map_or(0, |(backing, offset, _)| self.contents[&backing][offset])
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

        /// 読み書きは、範囲の全てが見えていて許されていれば全てを読み書きし (同じ実体の別名の頁からも
        /// 同じ内容が見える)、そうでなければ何も変えずに失敗して理由を残す。32 ビットの値は小さい端から、
        /// 0 で終わるバイト列は終わりの 0 を含めず、`limit` バイトで終わらなければ `None`。
        #[test]
        fn accesses_are_whole_or_change_nothing(accesses in prop::collection::vec(access(), 1..40)) {
            let mut layout = layout(Box::new(VecRegion::default()));
            let (b, c) = (layout.pages[0].1.0, layout.pages[3].1.0);
            let mut bytes = Bytes {
                seen: vec![Some((b, 0, 1)), Some((b, 1, 1)), Some((b, 1, 1)), Some((c, 0, 1)), None],
                contents: [(b, vec![0; 2 * 0x1000]), (c, vec![0; 0x1000])].into_iter().collect(),
            };
            for access in accesses {
                let addr = |page: usize, offset: u32| (u64::from(SEEN[page]) << 12) | u64::from(offset);
                let writable = |prot: usize| prot % 2 == 1;
                match access {
                    Access::Space(op) => match op {
                        Op::Map(index, which, at, prot) => {
                            let backing = if which || at == 1 { b } else { c };
                            let range = one_page(SEEN[index]);
                            let unmapped = layout.backings.unmap(&mut layout.kernel, layout.process, range);
                            prop_assert_eq!(unmapped, Ok(if bytes.seen[index].is_some() { PAGE } else { 0 }));
                            let source = MapSource::Backing { backing, offset: BackingOffset::new(at.wrapping_mul(PAGE)) };
                            layout.backings.map(&mut layout.kernel, layout.process, range, source, PROTS[prot]).unwrap();
                            bytes.seen[index] = Some((backing, at, prot));
                        }
                        Op::Unmap(index) => {
                            let removed = layout.backings.unmap(&mut layout.kernel, layout.process, one_page(SEEN[index]));
                            prop_assert_eq!(removed.ok(), Some(if bytes.seen[index].is_some() { PAGE } else { 0 }));
                            bytes.seen[index] = None;
                        }
                        Op::Protect(index, prot) => if bytes.seen[index].is_some() {
                            layout.backings.protect(&mut layout.kernel, layout.process, one_page(SEEN[index]), PROTS[prot]).unwrap();
                            bytes.seen[index] = bytes.seen[index].map(|(backing, at, _)| (backing, at, prot));
                        },
                        Op::Write(..) => {}
                    },
                    Access::Write(page, offset, data) => {
                        let at = addr(page, offset);
                        let allowed = bytes.reaches(at, data.len(), writable);
                        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
                        prop_assert_eq!(memory.write(Va::new(u32::try_from(at).unwrap()), &data).is_ok(), allowed);
                        prop_assert_eq!(memory.fault().is_some(), !allowed);
                        prop_assert!(memory.broken().is_none());
                        if allowed {
                            for (step, value) in data.iter().enumerate() {
                                let (backing, offset, _) = bytes.at(at.wrapping_add(u64::try_from(step).unwrap())).unwrap();
                                bytes.contents.get_mut(&backing).unwrap()[offset] = *value;
                            }
                        }
                    }
                    Access::WriteWord(page, offset, value) => {
                        let at = addr(page, offset);
                        let allowed = bytes.reaches(at, 4, writable);
                        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
                        prop_assert_eq!(memory.write_u32(Va::new(u32::try_from(at).unwrap()), value).is_ok(), allowed);
                        if allowed {
                            for (step, value) in value.to_le_bytes().iter().enumerate() {
                                let (backing, offset, _) = bytes.at(at.wrapping_add(u64::try_from(step).unwrap())).unwrap();
                                bytes.contents.get_mut(&backing).unwrap()[offset] = *value;
                            }
                        }
                    }
                    Access::Read(page, offset, len) => {
                        let at = addr(page, offset);
                        let mut out = vec![0xEEu8; len];
                        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
                        let read = memory.read(Va::new(u32::try_from(at).unwrap()), &mut out);
                        let allowed = bytes.reaches(at, len, |_| true);
                        prop_assert_eq!(read.is_ok(), allowed);
                        let expected: Vec<u8> = if allowed { (0..len).map(|step| bytes.byte(at.wrapping_add(u64::try_from(step).unwrap()))).collect() } else { vec![0xEE; len] };
                        prop_assert_eq!(out, expected, "読めなければ書かない");
                    }
                    Access::ReadWord(page, offset) => {
                        let at = addr(page, offset);
                        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
                        let expected = bytes.reaches(at, 4, |_| true).then(|| u32::from_le_bytes([0u64, 1, 2, 3].map(|step| bytes.byte(at.wrapping_add(step)))));
                        prop_assert_eq!(memory.read_u32(Va::new(u32::try_from(at).unwrap())).ok(), expected);
                    }
                    Access::Text(page, offset, limit) => {
                        let at = addr(page, offset);
                        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
                        let mut expected = Ok(None);
                        let mut text = Vec::new();
                        for step in 0..limit {
                            let here = at.wrapping_add(u64::try_from(step).unwrap());
                            if bytes.at(here).is_none() {
                                expected = Err(());
                                break;
                            }
                            let byte = bytes.byte(here);
                            if byte == 0 {
                                expected = Ok(Some(text.clone()));
                                break;
                            }
                            text.push(byte);
                        }
                        prop_assert_eq!(memory.read_c_string(Va::new(u32::try_from(at).unwrap()), limit).map_err(|_| ()), expected);
                    }
                    Access::Probe(page, offset, len, kind) => {
                        let at = addr(page, offset);
                        let (wanted, allowed): (sake_cpu::exec::Access, fn(usize) -> bool) = match kind {
                            0 => (sake_cpu::exec::Access::Read, |_| true),
                            1 => (sake_cpu::exec::Access::Write, |prot| prot % 2 == 1),
                            _ => (sake_cpu::exec::Access::Execute, |prot| prot >= 2),
                        };
                        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
                        prop_assert_eq!(memory.probe(Va::new(u32::try_from(at).unwrap()), len, wanted).is_ok(), bytes.reaches(at, len, allowed));
                    }
                }
            }
            layout.backings.exited(layout.process);
        }

        /// 実体の表は、置いた実体の数とバイト数の合計 (と最大) を数え、同じ実体を二度は置かず、外せば
        /// 数から引く。内容の全体は同じ長さでだけ置き換えられる。
        #[test]
        fn backings_count_what_they_hold(sizes in prop::collection::vec(1u64..4, 1..6), removes in prop::collection::vec(0usize..6, 0..6), fill_len in 0usize..0x5000) {
            let (mut kernel, process) = kernel();
            let mut backings = Backings::new(&mut kernel, 1 << 32).unwrap();
            let mut region = VecRegion::default();
            prop_assert!(backings.is_empty());
            let (mut held, mut total, mut peak) = (Vec::new(), 0u64, 0u64);
            for size in sizes {
                let backing = kernel.create_backing(process, size.wrapping_mul(PAGE)).unwrap();
                prop_assert!(backings.insert(&mut region, backing, size.wrapping_mul(PAGE)).is_ok());
                prop_assert!(backings.insert(&mut region, backing, PAGE).is_err(), "同じ実体を二度は置かない");
                held.push((backing, size.wrapping_mul(PAGE)));
                total = total.wrapping_add(size.wrapping_mul(PAGE));
                peak = peak.max(total);
                prop_assert_eq!((backings.len(), backings.total_bytes(), backings.peak_bytes()), (held.len(), total, peak));
            }
            let fills = held.first().map_or(0, |(_, len)| usize::try_from(*len).unwrap()) == fill_len;
            prop_assert_eq!(held.first().is_some_and(|(backing, _)| backings.fill(&mut region, *backing, &vec![7; fill_len])), fills);
            for at in removes {
                if at < held.len() {
                    let (backing, len) = held.remove(at);
                    prop_assert_eq!(backings.remove(backing), Ok(Reclaimed::Freed));
                    prop_assert_eq!(backings.remove(backing), Err(UnknownBacking), "外した実体はもう無い");
                    total = total.wrapping_sub(len);
                }
                prop_assert_eq!((backings.len(), backings.is_empty(), backings.total_bytes(), backings.peak_bytes()), (held.len(), held.is_empty(), total, peak));
            }
        }
    }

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
            memory.missed(page << 12, false);
            prop_assert_eq!(memory.fast().map(|fast| fast.region), base);
            // 同じ表のまま、番地を渡さずに作り直したアクセスは速い経路を開かない。
            let plain = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
            prop_assert!(plain.fast().is_none());
        }
    }

    /// 先頭から `cap` バイトまでしか伸ばせない領域 (ホストのメモリが足りなくなった実行器の模型)。
    #[derive(Default)]
    struct Capped {
        inner: VecRegion,
        cap: u64,
    }

    impl Region for Capped {
        fn reserve(&mut self, len: u64) -> Result<(), RegionFull> {
            if len > self.cap {
                return Err(RegionFull);
            }
            self.inner.reserve(len)
        }
        fn read(&self, at: u64, out: &mut [u8]) -> bool {
            self.inner.read(at, out)
        }
        fn write(&mut self, at: u64, data: &[u8]) -> bool {
            self.inner.write(at, data)
        }
        fn zero(&mut self, at: u64, len: u64) -> bool {
            self.inner.zero(at, len)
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
    }
}
