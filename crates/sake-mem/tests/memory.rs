//! ゲストのメモリの見張り ([`sake_guestmem::backing::Backing::watch`]): 見張った頁に見えている実体の頁への
//! 書き込みは、どのアドレス (同じ実体の別名の頁) から書いても数え、それ以外の書き込みは数えない。
//! 無作為な見張りと書き込みの列を、実体の頁の模型と比べる (性質試験)。
//!
//! 頁の世代 ([`sake_guestmem::backing::Backing::generation`]): 頁に見えるバイト (どの実体のどの頁か)・頁の
//! 権限・その実体の頁の内容のどれかが変われば必ず変わり、一つの実体の区間に見えている頁では、他の
//! 頁の対応・保護の変更では変わらない。無作為な対応・保護・書き込みの列を模型と比べる。

#[cfg(test)]
#[path = "common/memory_kernel.rs"]
mod memory_kernel;

#[cfg(test)]
#[path = "common/memory_layout.rs"]
mod memory_layout;

#[cfg(test)]
mod memory {
    use super::memory_kernel::{PAGE, kernel};
    use super::memory_layout::{Layout, layout, protect_all};
    use sake_ordered::BTreeSet;

    use kome::{BackingId, BackingOffset, GuestAddr, GuestRange, MapSource, Prot};
    use proptest::prelude::*;
    use sake_mem::guest::Va;
    use sake_mem::mem::{Backings, Memory, Reclaimed, UnknownBacking};
    use sake_guestmem::backing::{Backing, Filled};
    use sake_guestmem::region::{Region, RegionSource, VecRegion};

    /// 32 ビットの番地で引く側の [`Backing`] (番地の幅を決めるだけ)。
    fn narrow<'a, 'm>(memory: &'a mut Memory<'m>) -> &'a mut (impl Backing + use<'m>) {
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
            let mut writes: sake_ordered::BTreeMap<(BackingId, u64), u32> = sake_ordered::BTreeMap::new();
            let model = |seen: &[Option<(BackingId, u64, usize)>], writes: &sake_ordered::BTreeMap<(BackingId, u64), u32>, index: usize| {
                seen[index].map(|(backing, at, prot)| (backing, at, prot, writes.get(&(backing, at)).copied().unwrap_or(0)))
            };
            // 頁の対応と保護 (mapping) は、いつも頁の世代の map と同じ (統括は内容を数えずに対応だけを確かめる)。
            let generations = |layout: &mut Layout| -> Result<(Option<sake_guestmem::backing::Stamp>, Vec<sake_guestmem::backing::Generation>), TestCaseError> {
                let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
                let pages: Vec<sake_guestmem::Page> = SEEN.iter().map(|page| sake_guestmem::Page::numbered(*page).unwrap()).collect();
                let generations: Vec<sake_guestmem::backing::Generation> = pages.iter().map(|page| memory.generation(*page)).collect();
                let mappings: Vec<sake_guestmem::backing::MapId> = pages.iter().map(|page| memory.mapping(*page)).collect();
                let maps: Vec<sake_guestmem::backing::MapId> = generations.iter().map(|generation| generation.map).collect();
                prop_assert_eq!(mappings, maps, "頁の対応と保護が頁の世代の map と違う");
                Ok((narrow(&mut memory).stamp(), generations))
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
        Wide(usize, u32, usize),
        Probe(usize, u32, usize, usize),
        Fetch(usize, u32, usize),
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
            2 => (at.clone(), 0usize..8).prop_map(|((page, offset), limit)| Access::Wide(page, offset, limit)),
            1 => (at.clone(), 0usize..10, 0usize..3).prop_map(|((page, offset), len, kind)| Access::Probe(page, offset, len, kind)),
            3 => (at, 1usize..16).prop_map(|((page, offset), len)| Access::Fetch(page, offset, len)),
        ]
    }

    /// 模型: ゲストの頁ごとの (実体、実体の中の頁、権限の選び方) と、実体ごとの内容。
    /// 命令の取り出しは覚えた頁から読んでも、対応・保護・内容の変化の後で基準の経路と同じ。
    fn check_fetch(layout: &mut Layout, bytes: &Bytes, at: u64, len: usize) -> Result<(), TestCaseError> {
        let mut out = vec![0xEEu8; len];
        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
        let fetched = sake_cpu::exec::Bus::fetch(&mut memory, u32::try_from(at).unwrap(), &mut out);
        let allowed = bytes.reaches(at, len, |prot| prot >= 2);
        prop_assert_eq!(fetched.is_ok(), allowed);
        prop_assert!(memory.broken().is_none());
        let expected: Vec<u8> = if allowed { (0..len).map(|step| bytes.byte(at.wrapping_add(u64::try_from(step).unwrap()))).collect() } else { vec![0xEE; len] };
        prop_assert_eq!(&out, &expected, "取り出せなければ書かない");
        if allowed {
            prop_assert_eq!(memory.fetch_page(), Some(at >> 12), "取り出した頁を覚える");
            let walks = memory.fetch_walks();
            let mut again = vec![0xEEu8; len];
            let refetched = sake_cpu::exec::Bus::fetch(&mut memory, u32::try_from(at).unwrap(), &mut again);
            prop_assert_eq!((refetched.is_ok(), &again), (true, &out), "覚えた頁から読んでも同じ");
            prop_assert_eq!(memory.fetch_walks() == walks, at.wrapping_add(u64::try_from(len).unwrap()).wrapping_sub(1) >> 12 == at >> 12, "一つの頁に収まる取り出しだけが、覚えた頁から読む");
        }
        Ok(())
    }

    /// UTF-16 の文字列は二バイトの単位ずつ前から読み、単位の二バイトのどちらかが見えなければ失敗。
    fn check_wide(layout: &mut Layout, bytes: &Bytes, at: u64, limit: usize) -> Result<(), TestCaseError> {
        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
        let mut expected = Ok(None);
        let mut text = Vec::new();
        for step in 0..limit {
            let here = at.wrapping_add(u64::try_from(step).unwrap().wrapping_mul(2));
            if !bytes.reaches(here, 2, |_| true) {
                expected = Err(());
                break;
            }
            let unit = u16::from_le_bytes([bytes.byte(here), bytes.byte(here.wrapping_add(1))]);
            if unit == 0 {
                expected = Ok(Some(text.clone()));
                break;
            }
            text.push(unit);
        }
        prop_assert_eq!(memory.read_wide_string(Va::new(u32::try_from(at).unwrap()), limit).map_err(|_| ()), expected);
        Ok(())
    }

    struct Bytes {
        seen: Vec<Option<(BackingId, u64, usize)>>,
        contents: sake_ordered::BTreeMap<BackingId, Vec<u8>>,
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
            self.at(addr).map_or(0, |(backing, offset, _)| self.contents.get(&backing).unwrap()[offset])
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

        /// 読み書きは、範囲の全てが見えていて許されていれば全てを読み書きし (同じ実体の別名の頁からも
        /// 同じ内容が見える)、そうでなければ何も変えずに失敗して理由を残す。32 ビットの値は小さい端から、
        /// 0 で終わるバイト列と UTF-16 の文字列は終わりの 0 を含めず、`limit` バイト (単位) で終わらなければ `None`。
        #[test]
        fn accesses_are_whole_or_change_nothing(accesses in prop::collection::vec(access(), 1..40)) {
            let mut layout = layout(Box::new(VecRegion::default()));
            let (b, c) = (layout.pages[0].1.0, layout.pages[3].1.0);
            // 初めは読み書き実行のどれもできる頁にする (命令の取り出しが覚えた頁を使い、その後の対応・保護の変化を通る)。
            for page in &SEEN[..4] {
                layout.backings.protect(&mut layout.kernel, layout.process, one_page(*page), PROTS[3]).unwrap();
            }
            let mut bytes = Bytes {
                seen: vec![Some((b, 0, 3)), Some((b, 1, 3)), Some((b, 1, 3)), Some((c, 0, 3)), None],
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
                    Access::Wide(page, offset, limit) => {
                        check_wide(&mut layout, &bytes, addr(page, offset), limit)?;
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
                    Access::Fetch(page, offset, len) => check_fetch(&mut layout, &bytes, addr(page, offset), len)?,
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
            // 番地に置いていなくても、実体の中だけを読み書きできる
            for (backing, len) in &held {
                let mut out = [0; 2];
                prop_assert!(backings.write(&mut region, *backing, len.wrapping_sub(2), &[1, 2]) && backings.read(&region, *backing, len.wrapping_sub(2), &mut out));
                prop_assert_eq!(out, [1, 2]);
                prop_assert!(!backings.write(&mut region, *backing, len.wrapping_sub(1), &[3, 4]) && !backings.read(&region, *backing, len.wrapping_sub(1), &mut out));
                prop_assert_eq!(out, [1, 2]);
            }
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
}
