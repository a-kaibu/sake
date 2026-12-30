//! 頁の世代の変わり方。

use super::memory_kernel::PAGE;
use super::writes::narrow;
use super::memory_layout::{Layout, layout, protect_all};

use kome::{BackingId, BackingOffset, GuestAddr, GuestRange, MapSource, Prot};
use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_mem::mem::Memory;
use sake_guestmem::backing::Backing;
use sake_guestmem::region::VecRegion;

/// 世代の試験の頁: ゲストの頁 0x10・0x11・0x20・0x30 と、初めは何も無い 0x40。
pub(super) const SEEN: [u32; 5] = [0x10, 0x11, 0x20, 0x30, 0x40];
/// 権限の選び方。
pub(super) const PROTS: [Prot; 4] = [Prot::READ, Prot::READ_WRITE, Prot::READ_EXECUTE, Prot::READ_WRITE_EXECUTE];

/// 一つの操作: 頁を (実体の選び方、実体の中の頁、権限) で対応づけ直す・外す・権限を変える・書く。
#[derive(Clone, Copy, Debug)]
pub(super) enum Op {
    Map(usize, bool, u64, usize),
    Unmap(usize),
    Protect(usize, usize),
    Write(usize, u32),
}

pub(super) fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0usize..5, any::<bool>(), 0u64..2, 0usize..4).prop_map(|(page, which, at, prot)| Op::Map(page, which, at, prot)),
        (0usize..5).prop_map(Op::Unmap),
        (0usize..5, 0usize..4).prop_map(|(page, prot)| Op::Protect(page, prot)),
        (0usize..5, 0u32..0xFFC).prop_map(|(page, offset)| Op::Write(page, offset)),
    ]
}

pub(super) fn one_page(page: u32) -> GuestRange {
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
