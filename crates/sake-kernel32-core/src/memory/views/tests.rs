//! 見え方を置く・確定する・権限を変える・外す処理の性質。kome は偽のもの ([`Fake`])。

use kome::{BackingId, InstanceId, ProcessId, Prot};
use proptest::prelude::*;
use sake_core::end::Broken;
use sake_geom::Span;
use sake_winapi::error::WinError;
use sake_winapi::guest::sole_process;
use sake_winapi::step::Halt;
use std::num::NonZeroU32;

use super::rules::{Found, Reprotect, Unmap, commit_protect, reprotect, unmap_answer, view_free};
use super::{Source, Views, view_at, view_flushes};
use crate::boundary::USER_LAST;
use crate::mapping::New;
use crate::mapping::table::Mappings;
use crate::memory::alloc::MEM_COMMIT;
use crate::memory::pages::PAGE;
use crate::memory::regions::Region;
use crate::memory::space::calls::{Asked, MEM_DECOMMIT, MEM_RELEASE};
use crate::memory::space::tests::fake::Fake;
use crate::memory::space::{Space, View, Vm, broken};
use crate::sync::{SectionKey, SectionProtect, ViewKind};

/// 写像のページの数。
const PAGES: u32 = 8;
/// 見え方を置く、離れた番地。
const HERE: [u32; 2] = [0x20_0000, 0x40_0000];
const THERE: u32 = 0x60_0000;
/// PAGE_READONLY と PAGE_READWRITE。
const READ: u32 = 2;
const WRITE: u32 = 4;

/// `number` 番の実体。
fn backing(number: u32) -> BackingId {
    BackingId::saved(number, NonZeroU32::MIN, InstanceId::new(1))
}

/// 他のプロセス。
fn other() -> ProcessId {
    ProcessId::saved(2, NonZeroU32::MIN, InstanceId::new(1))
}

/// 模型の失敗を試験の失敗にする。
fn halted(halt: Halt) -> TestCaseError {
    TestCaseError::fail(format!("{halt:?}"))
}

/// 一つの写像と、二つのプロセスの覚え。
struct World {
    space: Space,
    there: Space,
    sections: Mappings<u8>,
    fake: Fake,
    section: SectionKey,
}

impl World {
    /// [`PAGES`] ページの、読み書きの写像がある。
    fn new(reserve: bool) -> Result<Self, Halt> {
        let mut sections = Mappings::default();
        let new = New { backing: backing(7), len: PAGES.wrapping_mul(PAGE), protect: SectionProtect::ReadWrite, reserve };
        let section = sections.insert(new, sole_process(), None).map_err(broken)?;
        Ok(Self { space: Space::default(), there: Space::default(), sections, fake: Fake::default(), section })
    }

    /// 今のプロセスの処理。
    fn views(&mut self) -> Views<'_, u8> {
        Views { vm: Vm { space: &mut self.space, mapper: &mut self.fake }, sections: &mut self.sections, process: sole_process(), others: vec![(other(), &self.there)] }
    }

    /// 写像の `first` ページ目から `count` ページの見え方を `base` へ置く。
    fn place(&mut self, (first, count): (u32, u32), base: u32, kind: ViewKind) -> Result<Result<u32, WinError>, Halt> {
        let view = View { section: self.section, offset: first.wrapping_mul(PAGE), kind };
        self.views().place(view, Region { base, len: count.wrapping_mul(PAGE) })
    }

    /// 他のプロセスに、写像の全ての見え方を [`THERE`] へ置く。
    fn place_there(&mut self) -> Result<Result<u32, WinError>, Halt> {
        let view = View { section: self.section, offset: 0, kind: ViewKind::Read };
        let vm = Vm { space: &mut self.there, mapper: &mut self.fake };
        Views { vm, sections: &mut self.sections, process: other(), others: Vec::new() }.place(view, Region { base: THERE, len: PAGES.wrapping_mul(PAGE) })
    }

    /// 番地 `base` から `count` ページの、見せている写像のページの番号。
    fn faces(&self, process: ProcessId, base: u32, count: u32) -> Vec<Option<u32>> {
        let at = |page: u32| self.fake.face(process, base.wrapping_add(page.wrapping_mul(PAGE)));
        (0..count).map(|page| at(page).map(|Source { offset, .. }| offset >> 12)).collect()
    }
}

/// 写像の中のページの範囲 (始めと数)。
fn any_window() -> impl Strategy<Value = (u32, u32)> {
    (0..PAGES).prop_flat_map(|first| (Just(first), 1..=PAGES.wrapping_sub(first)))
}

proptest! {
    /// 見え方は写像の同じ位置を見せ、中のどの番地からも見つかり、終わりまで書き出せる。中のどの番地で外しても全てが
    /// 消え、最後のハンドルが閉じていれば写像も表から外れる。
    #[test]
    fn a_view_shows_its_section_until_it_is_removed((first, count) in any_window(), fixed: bool, reserve: bool, closed: bool, inside: u32, size: u32) {
        let mut world = World::new(reserve).map_err(halted)?;
        let asked = if fixed { HERE[0] } else { 0 };
        let base = world.place((first, count), asked, ViewKind::Write).map_err(halted)?.map_err(|error| TestCaseError::fail(format!("{error:?}")))?;
        prop_assert!(!fixed || base == asked);
        let shown = (first..first.wrapping_add(count)).map(|page| (!reserve).then_some(page)).collect::<Vec<_>>();
        prop_assert_eq!(world.faces(sole_process(), base, count), shown);
        prop_assert_eq!(world.sections.get(world.section).map(|section| section.views), Some(1));

        let len = count.wrapping_mul(PAGE);
        let into = inside.checked_rem(len).unwrap_or_default();
        let addr = base.wrapping_add(into);
        let found = view_at(&world.space, addr).map(|placed| (placed.region.base, placed.region.len));
        prop_assert_eq!(found, Some((base, len)));
        prop_assert_eq!(view_flushes(&world.space, Span { start: addr, len: size }), u64::from(into).saturating_add(u64::from(size)) <= u64::from(len));
        let after = Span { start: base.wrapping_add(len), len: 0 };
        prop_assert!(!view_flushes(&world.space, after));

        // 同じ所へは置けない。
        prop_assert_eq!(world.place((first, count), base, ViewKind::Write), Ok(Err(WinError::INVALID_ADDRESS)));
        if closed {
            prop_assert!(world.sections.handles_closed(world.section).map_err(TestCaseError::fail)?.is_none());
        }
        let unused = world.views().unmap(addr).map_err(halted)?;
        prop_assert_eq!(unused.map(|unused| unused.map(|unused| unused.backing)), Ok(closed.then_some(backing(7))));
        prop_assert!(world.fake.mapped.is_empty() && world.space.allocations.is_empty());
        prop_assert_eq!(world.sections.get(world.section).map(|section| section.views), (!closed).then_some(0));
        prop_assert!(matches!(world.views().unmap(addr), Ok(Err(WinError::INVALID_ADDRESS))));
    }

    /// 途中で資源が尽きた見え方は何も残さず、利用者の範囲の外の先頭は測っていない。
    #[test]
    fn a_view_that_does_not_fit_leaves_nothing(taken in prop::collection::btree_set(0..PAGES, 0..4), left in 0u32..3) {
        let mut world = World::new(true).map_err(halted)?;
        let section = world.section;
        let runs = taken.iter().filter(|page| page.checked_sub(1).is_none_or(|before| !taken.contains(&before))).count();
        if let Some(section) = world.sections.get_mut(section) {
            section.committed.extend(taken.iter().map(|page| page.wrapping_mul(PAGE)));
        }
        world.fake.commits = Some(left);
        let placed = world.place((0, PAGES), HERE[0], ViewKind::Write).map_err(halted)?;
        if u32::try_from(runs).is_ok_and(|runs| runs <= left) {
            prop_assert_eq!(placed, Ok(HERE[0]));
        } else {
            prop_assert_eq!(placed, Err(WinError::NOT_ENOUGH_MEMORY));
            prop_assert!(world.fake.mapped.is_empty() && world.space.allocations.is_empty());
            prop_assert_eq!(world.sections.get(section).map(|section| section.views), Some(0));
        }
        prop_assert!(world.place((0, 1), USER_LAST.wrapping_add(1), ViewKind::Write).is_err());
    }

    /// 確定した写像のページは、両方のプロセスの、そのページを含む全ての見え方に現れ、他のページは現れない。求めた
    /// 権限になるのは求めた見え方の求めた範囲だけ。
    #[test]
    fn a_committed_page_appears_in_every_view(windows: [(u32, u32); 2], asked in prop::collection::vec((0..PAGES, 0..PAGES, any::<bool>()), 1..4)) {
        let mut world = World::new(true).map_err(halted)?;
        let windows = windows.map(|(first, count)| {
            let first = first & 7;
            (first, (count & 7).min(PAGES.wrapping_sub(first).wrapping_sub(1)).wrapping_add(1))
        });
        for (window, base) in windows.into_iter().zip(HERE) {
            prop_assert_eq!(world.place(window, base, ViewKind::Write), Ok(Ok(base)));
        }
        prop_assert_eq!(world.place_there(), Ok(Ok(THERE)));
        let mut committed = std::collections::BTreeSet::new();
        let (shown, count) = windows[0];
        for (page, pages, writes) in asked {
            let addr = HERE[0].wrapping_add(page.wrapping_mul(PAGE));
            let commit = Asked { addr, size: pages.wrapping_mul(PAGE).wrapping_add(1), kind: MEM_COMMIT, protect: if writes { WRITE } else { READ } };
            if page >= count {
                continue;
            }
            let answer = world.views().virtual_alloc(commit);
            if page.wrapping_add(pages) >= count {
                prop_assert_eq!(answer, Ok(Err(WinError::INVALID_ADDRESS)));
                continue;
            }
            prop_assert_eq!(answer, Ok(Ok(addr)));
            committed.extend((page..=page.wrapping_add(pages)).map(|page| shown.wrapping_add(page)));
            let prot = if writes { Prot::READ_WRITE } else { Prot::READ };
            let now = world.fake.pages();
            for (at, held) in now.into_iter().filter(|(at, _)| (addr..=addr.wrapping_add(pages.wrapping_mul(PAGE))).contains(at)) {
                prop_assert_eq!((at, held), (at, Some(prot)));
            }
        }
        let expected = |(first, count): (u32, u32)| (first..first.wrapping_add(count)).map(|page| committed.contains(&page).then_some(page)).collect::<Vec<_>>();
        for (window, base) in windows.into_iter().zip(HERE) {
            prop_assert_eq!(world.faces(sole_process(), base, window.1), expected(window));
        }
        prop_assert_eq!(world.faces(other(), THERE, PAGES), expected((0, PAGES)));
    }

    /// 見え方の権限は、全てのページの答えが同じ時だけ変わる。写したページと写していないページは答えが違う。
    #[test]
    fn a_view_is_protected_as_one(written in prop::collection::btree_set(0..PAGES, 0..5), copy: bool, page in 0..PAGES, pages in 1..=PAGES, value in prop::sample::select(vec![2u32, 4, 8, 0x40, 0x10])) {
        let mut world = World::new(false).map_err(halted)?;
        let kind = if copy { ViewKind::Copy } else { ViewKind::Write };
        prop_assert_eq!(world.place((0, PAGES), HERE[0], kind), Ok(Ok(HERE[0])));
        let written = if copy { written } else { std::collections::BTreeSet::new() };
        for page in &written {
            world.fake.copy(HERE[0].wrapping_add(page.wrapping_mul(PAGE)), backing(9));
        }
        let before = world.fake.pages();
        let addr = HERE[0].wrapping_add(page.wrapping_mul(PAGE));
        let answer = world.views().virtual_protect(Span { start: addr, len: pages.wrapping_mul(PAGE) }, value);
        let end = page.wrapping_add(pages);
        let mut answers: Vec<_> = (page..end).map(|page| reprotect(SectionProtect::ReadWrite, kind, written.contains(&page), value)).collect();
        answers.dedup();
        match answers.as_slice() {
            [Reprotect::To(prot)] if end <= PAGES => {
                prop_assert!(matches!(answer, Ok(Ok(_))));
                let changed = world.fake.pages();
                let inside = |at: u32| (addr..addr.wrapping_add(pages.wrapping_mul(PAGE))).contains(&at);
                let want: Vec<_> = before.into_iter().map(|(at, held)| (at, if inside(at) { Some(*prot) } else { held })).collect();
                prop_assert_eq!(changed, want);
            }
            [Reprotect::Invalid] if end <= PAGES => prop_assert_eq!(answer, Ok(Err((WinError::INVALID_PARAMETER, 1)))),
            _ => prop_assert!(matches!(answer, Err(Halt::Refused(_)))),
        }
    }
}

/// 見え方の VirtualFree は何も変えずに断り、見え方の数が食い違った表は内部の障害になる。
#[test]
fn a_view_is_not_freed() -> Result<(), Halt> {
    let mut world = World::new(true)?;
    assert_eq!(world.place((0, PAGES), HERE[0], ViewKind::Write)?, Ok(HERE[0]));
    assert_eq!(world.views().virtual_free(Span { start: HERE[0], len: 0 }, MEM_RELEASE)?, Err(WinError::INVALID_PARAMETER));
    assert_eq!(world.views().virtual_free(Span { start: HERE[0] + PAGE, len: PAGE }, MEM_DECOMMIT)?, Err(WinError::INVALID_PARAMETER));
    world.sections.view_added(world.section).map_err(broken)?;
    let commit = Asked { addr: HERE[0], size: 1, kind: MEM_COMMIT, protect: WRITE };
    assert_eq!(world.views().virtual_alloc(commit), Err(Halt::Broken(Broken::State("写像の見え方の数"))));
    Ok(())
}

/// guest/filemap.golden の view.protect_*・reserve.commit と guest/filemap2.golden の copy.*・reserve.commit_* の組。
#[test]
fn view_reprotects_match_the_golden() {
    let rw = SectionProtect::ReadWrite;
    assert_eq!(reprotect(rw, ViewKind::Write, false, 0x02), Reprotect::To(Prot::READ));
    assert_eq!(reprotect(rw, ViewKind::Write, false, 0x40), Reprotect::Invalid);
    assert_eq!(reprotect(rw, ViewKind::Write, false, 0x08), Reprotect::To(Prot::READ.copy_on_write()));
    assert_eq!(reprotect(rw, ViewKind::Copy, false, 0x04), Reprotect::Invalid);
    assert_eq!(reprotect(rw, ViewKind::Copy, true, 0x08), Reprotect::To(Prot::READ_WRITE));
    assert_eq!(commit_protect(rw, ViewKind::Write, 0x02), Reprotect::To(Prot::READ));
    assert_eq!(commit_protect(rw, ViewKind::Write, 0x04), Reprotect::To(Prot::READ_WRITE));
    assert_eq!(commit_protect(rw, ViewKind::Copy, 0x04), Reprotect::Invalid);
    assert_eq!(commit_protect(rw, ViewKind::Copy, 0x08), Reprotect::To(Prot::READ.copy_on_write()));
}

/// guest/filemap.golden の unmap.* と view.virtualfree、guest/filemap2.golden の reserve.decommit の答え。
#[test]
fn view_unmaps_and_frees_match_the_golden() {
    assert_eq!(unmap_answer(Found::View), Unmap::Remove);
    assert_eq!(unmap_answer(Found::Nothing), Unmap::Refused(WinError::INVALID_ADDRESS));
    assert_eq!(unmap_answer(Found::Private), Unmap::Refused(WinError::INVALID_ADDRESS));
    assert_eq!(view_free(true, true, false), Some(WinError::INVALID_PARAMETER));
    assert_eq!(view_free(false, false, true), Some(WinError::INVALID_PARAMETER));
}
