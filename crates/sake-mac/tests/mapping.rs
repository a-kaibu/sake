//! 番地の対応づけのモデル試験: ページごとの保護だけを覚えたモデルと、mmap・munmap・mprotect・msync の答えと触れた結果を比べる。

#[cfg(test)]
#[path = "common/start.rs"]
mod start;

#[cfg(test)]
mod mapping {
    use proptest::prelude::*;

    use kome::{Access, AddrWidth, InstanceId, Kernel, Limits};
    use sake_files::store::InMemory;
    use sake_files::{Access as FileAccess, Create, LastLink, Open, Path, Refusal, Status};
    use sake_guestmem::region::VecRegion;
    use sake_mac::end::{Case, Signal};
    use sake_geom::Span;
    use sake_mac::mman::{Failure, Layout, ProcessMemory, Request};
    use sake_process::space::Spaces;

    use crate::start::files_on;

    const PAGE: u64 = 0x1000;
    const BASE: u64 = 1 << 32;
    const PAGES: usize = 12;
    const READ: u32 = 1;
    const WRITE: u32 = 2;
    /// MAP_PRIVATE | MAP_FIXED | MAP_ANON。
    const FIXED: u32 = 0x1012;

    #[derive(Clone, Copy, Debug)]
    enum Step {
        /// 対応づける。
        Map(u32),
        /// 外す。
        Unmap,
        /// 保護を変える。
        Protect(u32),
        /// 書き戻す。
        Sync(u32),
        /// 一バイトを読み書きする。
        Touch,
    }

    fn steps() -> impl Strategy<Value = Vec<(Step, u64, u64)>> {
        let step = prop_oneof![
            4 => (0u32..4).prop_map(Step::Map),
            2 => Just(Step::Unmap),
            3 => prop_oneof![4 => 0u32..4, 1 => Just(0x80u32), 1 => Just(0x20u32)].prop_map(Step::Protect),
            2 => prop::sample::select(vec![0u32, 1, 0x10, 0x11]).prop_map(Step::Sync),
            4 => Just(Step::Touch),
        ];
        // 番地はページの途中も、大きさは 0 とページの途中も含む。page zero も少し。
        let at = prop_oneof![8 => (0u64..12).prop_map(|page| BASE.strict_add(page.strict_mul(PAGE))), 1 => (0u64..0xC000).prop_map(|at| BASE.strict_add(at)), 1 => Just(BASE.strict_sub(PAGE))];
        let size = prop_oneof![6 => (1u64..5).prop_map(|pages| pages.strict_mul(PAGE)), 2 => 0u64..0x3000, 1 => Just(u64::MAX)];
        prop::collection::vec((step, at, size), 1..40)
    }

    /// 番地の範囲のページ。揃っていない番地か、終わりが回るなら無い。
    fn pages(at: u64, size: u64) -> Option<core::ops::Range<u64>> {
        let end = at.checked_add(size)?.checked_next_multiple_of(PAGE)?;
        at.is_multiple_of(PAGE).then(|| at.wrapping_div(PAGE)..end.wrapping_div(PAGE))
    }

    /// モデルの中のページの番号。
    fn slot(page: u64) -> Option<usize> {
        usize::try_from(page.checked_sub(BASE.wrapping_div(PAGE))?).ok()
    }

    proptest! {
        /// 答えも、触れた結果も、書いた内容も、ページごとの保護だけのモデルと同じ。拒んだ呼び出しは何も変えない。
        #[test]
        fn answers_match_a_table_of_pages(steps in steps()) {
            let mut files = files_on(InMemory::new(1 << 24));
            let (mut spaces, process) = Spaces::alone(Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0, VecRegion::default(), AddrWidth::Bits64).unwrap();
            let mut memory = ProcessMemory { space: spaces.of(process), layout: &mut Layout::new(BASE) };
            // 保護と、ページの初めのバイト。
            let mut model: Vec<Option<(u32, u8)>> = vec![None; PAGES.strict_mul(2)];
            for (step, at, size) in steps {
                let range = pages(at, size);
                let below = at < BASE;
                let whole = |model: &[Option<(u32, u8)>], range: core::ops::Range<u64>| range.into_iter().all(|page| slot(page).and_then(|slot| model.get(slot)).is_some_and(Option::is_some));
                match step {
                    Step::Map(bits) => {
                        let Some(range) = range.filter(|range| !range.is_empty() && !below && size < BASE) else { continue };
                        prop_assert_eq!(memory.map(&mut files, Request { at, size, protection: bits, flags: FIXED, fd: -1, offset: 0 }), Ok(at));
                        for slot in range.filter_map(slot) {
                            model[slot] = Some((bits, 0));
                        }
                    }
                    Step::Unmap => {
                        let wanted = match &range {
                            Some(range) if !range.is_empty() => if below { Err(Failure::Unmeasured(Case::PageZero)) } else { Ok(()) },
                            Some(_) | None => Err(Failure::Refused(Refusal::Invalid)),
                        };
                        prop_assert_eq!(memory.unmap(Span { start: at, len: size }), wanted);
                        if wanted.is_ok() {
                            for slot in range.unwrap_or_default().filter_map(slot) {
                                model[slot] = None;
                            }
                        }
                    }
                    Step::Protect(bits) => {
                        let wanted = match &range {
                            None => Err(Failure::Refused(Refusal::Invalid)),
                            Some(range) if range.is_empty() => Ok(()),
                            Some(_) if below => Err(Failure::Unmeasured(Case::PageZero)),
                            Some(range) if !whole(&model, range.start..range.start.strict_add(1)) => Err(Failure::NoMemory),
                            Some(_) if bits == 0x80 => Err(Failure::Refused(Refusal::Invalid)),
                            Some(_) if bits == 0x20 => Err(Failure::Unmeasured(Case::Signing)),
                            Some(range) if !whole(&model, range.clone()) => Err(Failure::NoMemory),
                            Some(_) => Ok(()),
                        };
                        prop_assert_eq!(memory.protect(Span { start: at, len: size }, bits), wanted);
                        if wanted.is_ok() {
                            for slot in range.unwrap_or_default().filter_map(slot) {
                                model[slot] = model[slot].map(|(_, byte)| (bits, byte));
                            }
                        }
                    }
                    Step::Sync(flags) => {
                        let wanted = match range {
                            Some(range) if !range.is_empty() && flags != 0x11 => {
                                if below { Err(Failure::Unmeasured(Case::PageZero)) } else if whole(&model, range) { Ok(()) } else { Err(Failure::NoMemory) }
                            }
                            Some(_) | None => Err(Failure::Refused(Refusal::Invalid)),
                        };
                        prop_assert_eq!(memory.sync(Span { start: at, len: size }, flags), wanted);
                    }
                    Step::Touch => {
                        let at = at.wrapping_div(PAGE).strict_mul(PAGE);
                        let held = slot(at.wrapping_div(PAGE)).and_then(|slot| model[slot]);
                        // 書けるページは読める。
                        let (reads, writes) = held.map_or((false, false), |(bits, _)| (bits != 0, bits & WRITE != 0));
                        let refused = if held.is_some() { Signal::Bus } else { Signal::Segmentation };
                        // 許された触れ方で失敗するのは、まだ置いていないページだけ (置くのは次の写しが行う)。
                        for (access, allowed) in [(Access::Read, reads), (Access::Write, writes)] {
                            if !allowed {
                                prop_assert_eq!(memory.touch(&mut files, at, access), Ok(Some(refused)));
                            }
                        }
                        let mut byte = [0xEE];
                        prop_assert_eq!(memory.copy_in(&mut files, at, &mut byte), Ok(usize::from(reads)));
                        if let Some((_, wanted)) = held.filter(|_| reads) {
                            prop_assert_eq!(byte, [wanted]);
                        }
                        let next = size.to_le_bytes()[1] | 1;
                        prop_assert_eq!(memory.copy_out(&mut files, at, &[next]), Ok(usize::from(writes)));
                        if let Some(held) = slot(at.wrapping_div(PAGE)).and_then(|slot| model[slot].as_mut()).filter(|_| writes) {
                            held.1 = next;
                        }
                    }
                }
            }
        }

        /// ファイルの終わりより後の写しは、ファイルが伸びたときに、伸びた所を含むページだけが見えるようになる。
        #[test]
        fn a_private_copy_follows_a_growing_file(grows in prop::collection::vec(0u64..0x1800, 1..5), first in 0u64..3) {
            const LEN: u64 = 6;
            let mut files = files_on(InMemory::new(1 << 24));
            let how = Open { access: FileAccess::ReadWrite, status: Status::NONE, create: Create::New(0o600), link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 };
            let fd = files.open(Path::here(b"f"), how).unwrap();
            let (mut spaces, process) = Spaces::alone(Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0, VecRegion::default(), AddrWidth::Bits64).unwrap();
            let mut memory = ProcessMemory { space: spaces.of(process), layout: &mut Layout::new(BASE) };
            let offset = first.strict_mul(PAGE);
            prop_assert_eq!(memory.map(&mut files, Request { at: BASE, size: LEN.strict_mul(PAGE), protection: READ, flags: 0x12, fd, offset }), Ok(BASE));
            let mut written: Vec<u8> = Vec::new();
            for (turn, grow) in (1u8..).zip(grows) {
                let data = vec![turn; usize::try_from(grow).unwrap()];
                if !data.is_empty() {
                    prop_assert_eq!(files.write(fd, &data), Ok(()));
                }
                let before = u64::try_from(written.len()).unwrap();
                written.extend(&data);
                memory.follow(&mut files).unwrap();
                let size = u64::try_from(written.len()).unwrap();
                for page in 0..LEN {
                    let at = BASE.strict_add(page.strict_mul(PAGE));
                    let from = offset.strict_add(page.strict_mul(PAGE));
                    let mut seen = vec![0xEE; 0x1000];
                    let shown = from < size;
                    prop_assert_eq!(memory.copy_in(&mut files, at, &mut seen), Ok(if shown { 0x1000 } else { 0 }), "{} の {} ページ目", size, page);
                    // 新しく見えたページは、ファイルの内容と、その後ろの 0。
                    if shown && from >= before {
                        let mut wanted: Vec<u8> = written.iter().copied().skip(usize::try_from(from).unwrap()).take(0x1000).collect();
                        wanted.resize(0x1000, 0);
                        prop_assert!(seen == wanted, "{} の {} ページ目の内容", size, page);
                    }
                }
            }
        }
    }
}
