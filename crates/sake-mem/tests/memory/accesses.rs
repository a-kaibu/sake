//! 読み書きが、全て済むか何も変えないか。

use super::memory_kernel::{PAGE, kernel};
use super::generations::{Op, PROTS, SEEN, one_page, op};
use super::memory_layout::{Layout, layout};

use kome::{BackingId, BackingOffset, MapSource};
use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_mem::mem::{Backings, Memory, Reclaimed, UnknownBacking};
use sake_guestmem::region::VecRegion;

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
