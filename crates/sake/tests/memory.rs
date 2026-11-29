//! ゲストのメモリの見張り ([`sake_wasm::dispatch::Backing::watch`]): 見張った頁に見えている実体の頁への
//! 書き込みは、どのアドレス (同じ実体の別名の頁) から書いても数え、それ以外の書き込みは数えない。
//! 無作為な見張りと書き込みの列を、実体の頁の模型と比べる (性質試験)。
//!
//! 頁の世代 ([`sake_wasm::dispatch::Backing::generation`]): 頁に見えるバイト (どの実体のどの頁か)・頁の
//! 権限・その実体の頁の内容のどれかが変われば必ず変わり、一つの実体の区間に見えている頁では、他の
//! 頁の対応・保護の変更では変わらない。無作為な対応・保護・書き込みの列を模型と比べる。

#[cfg(test)]
mod memory {
    use std::collections::BTreeSet;

    use kome::{AddrWidth, BackingId, BackingOffset, GuestAddr, GuestRange, InstanceId, Kernel, Limits, MapSource, PageSize, ProcessId, Prot};
    use proptest::prelude::*;
    use sake::guest::Va;
    use sake::mem::{Backings, Memory};
    use sake_wasm::dispatch::{Backing, Engine};
    use sake_wasm::region::{Region, VecRegion};

    const PAGE: u64 = 0x1000;

    /// ゲストの頁 (アドレスを 12 ビットずらした番号) と、そこに見える (実体、実体の中の頁)。
    /// 0x10・0x11 は実体 b の頁 0・1、0x20 は b の頁 1 の別名、0x30 は別の実体 c の頁 0。
    struct Layout {
        kernel: Kernel,
        process: ProcessId,
        backings: Backings,
        pages: [(u32, (BackingId, u64)); 4],
    }

    fn layout(region: Box<dyn Region>) -> Layout {
        let mut kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap();
        let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(PAGE).unwrap()).unwrap();
        let mut backings = Backings::new(region, 1 << 32);
        let b = kernel.create_backing(process, 2 * PAGE).unwrap();
        let c = kernel.create_backing(process, PAGE).unwrap();
        backings.insert(b, 2 * PAGE).unwrap();
        backings.insert(c, PAGE).unwrap();
        for (at, len, backing, offset) in [(0x10000, 2 * PAGE, b, 0), (0x20000, PAGE, b, PAGE), (0x30000, PAGE, c, 0)] {
            let range = GuestRange::new(GuestAddr::new(at), len).unwrap();
            let source = MapSource::Backing { backing, offset: BackingOffset::new(offset) };
            kernel.map(process, range, source, Prot::READ_WRITE).unwrap();
        }
        Layout { kernel, process, backings, pages: [(0x10, (b, 0)), (0x11, (b, 1)), (0x20, (b, 1)), (0x30, (c, 0))] }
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
            in_wasmi in any::<bool>(),
        ) {
            let region: Box<dyn Region> = if in_wasmi {
                <sake_wasmi::Wasmi as Engine<Memory<'_>>>::region(&mut sake_wasmi::Wasmi::new().unwrap())
            } else {
                Box::new(VecRegion::default())
            };
            let mut layout = layout(region);
            let pages = layout.pages;
            let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings);
            let mut model: BTreeSet<(BackingId, u64)> = BTreeSet::new();
            for index in &watched {
                let (page, seen) = pages[*index];
                memory.watch(page);
                model.insert(seen);
            }
            for (at, (index, offset, len)) in writes.into_iter().enumerate() {
                if at == unwatch_at {
                    memory.unwatch();
                    model.clear();
                }
                let (page, (backing, first)) = pages[index];
                let addr = (page << 12).wrapping_add(offset);
                // 頁の終わりを越えた分は、0x10 なら 0x11 (同じ実体の次の頁)、ほかは何も無い所。
                let crosses = u64::from(offset).wrapping_add(u64::try_from(len).unwrap()) > PAGE;
                let reached: Vec<(BackingId, u64)> = if crosses { vec![(backing, first), (backing, first.wrapping_add(1))] } else { vec![(backing, first)] };
                let before = memory.watched_writes();
                let written = memory.write(Va::new(addr), &vec![0xA5; len]);
                prop_assert_eq!(written.is_ok(), !crosses || page == 0x10, "{:#x} {}", addr, len);
                let counted = memory.watched_writes() != before;
                let expected = written.is_ok() && reached.iter().any(|seen| model.contains(seen));
                prop_assert_eq!(counted, expected, "{:#x} {} 見張り {:?}", addr, len, model);
            }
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
            let (b, c) = (layout.pages[0].1.0, layout.pages[3].1.0);
            // 模型: ゲストの頁ごとの (実体、実体の中の頁、権限)、実体の頁ごとの書き込みの数。
            let mut seen: Vec<Option<(BackingId, u64, usize)>> = vec![Some((b, 0, 1)), Some((b, 1, 1)), Some((b, 1, 1)), Some((c, 0, 1)), None];
            let mut writes: std::collections::BTreeMap<(BackingId, u64), u32> = std::collections::BTreeMap::new();
            let model = |seen: &[Option<(BackingId, u64, usize)>], writes: &std::collections::BTreeMap<(BackingId, u64), u32>, index: usize| {
                seen[index].map(|(backing, at, prot)| (backing, at, prot, writes.get(&(backing, at)).copied().unwrap_or(0)))
            };
            let generations = |layout: &mut Layout| -> Vec<sake_wasm::dispatch::Generation> {
                let memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings);
                SEEN.iter().map(|page| memory.generation(*page)).collect()
            };
            for op in ops {
                let before: Vec<_> = (0..5).map(|index| model(&seen, &writes, index)).collect();
                let old = generations(&mut layout);
                match op {
                    Op::Map(index, which, at, prot) => {
                        let backing = if which || at == 1 { b } else { c };
                        let range = one_page(SEEN[index]);
                        let _ = layout.backings.unmap(&mut layout.kernel, layout.process, range);
                        let source = MapSource::Backing { backing, offset: BackingOffset::new(at.wrapping_mul(PAGE)) };
                        layout.backings.map(&mut layout.kernel, layout.process, range, source, PROTS[prot]).unwrap();
                        seen[index] = Some((backing, at, prot));
                    }
                    Op::Unmap(index) => {
                        let _ = layout.backings.unmap(&mut layout.kernel, layout.process, one_page(SEEN[index]));
                        seen[index] = None;
                    }
                    Op::Protect(index, prot) => {
                        if seen[index].is_some() {
                            layout.backings.protect(&mut layout.kernel, layout.process, one_page(SEEN[index]), PROTS[prot]).unwrap();
                            seen[index] = seen[index].map(|(backing, at, _)| (backing, at, prot));
                        }
                    }
                    Op::Write(index, offset) => {
                        let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings);
                        let written = memory.write(Va::new((SEEN[index] << 12) | offset), &[0x5A; 4]);
                        let writable = seen[index].is_some_and(|(_, _, prot)| prot % 2 == 1);
                        prop_assert_eq!(written.is_ok(), writable, "{:?}", op);
                        if let (Ok(()), Some((backing, at, _))) = (written, seen[index]) {
                            let count = writes.entry((backing, at)).or_insert(0);
                            *count = count.wrapping_add(1);
                        }
                    }
                }
                let new = generations(&mut layout);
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
}
