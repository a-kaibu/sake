//! ゲストのメモリの見張り ([`sake_wasm::dispatch::Backing::watch`]): 見張った頁に見えている実体の頁への
//! 書き込みは、どのアドレス (同じ実体の別名の頁) から書いても数え、それ以外の書き込みは数えない。
//! 無作為な見張りと書き込みの列を、実体の頁の模型と比べる (性質試験)。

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
}
