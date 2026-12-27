//! 仮想メモリの操作の列についての性質。

pub(crate) mod fake;

use sake_geom::Span;

use proptest::prelude::*;
use sake_ordered::BTreeSet;

use self::fake::Fake;
use super::calls::{Asked, MEM_DECOMMIT, MEM_RELEASE, faults};
use super::query::{Look, MEM_FREE};
use super::take::Reserving;
use super::{Origin, Space, View, Vm};
use crate::boundary::{SYSTEM_FIRST, USER_FIRST, USER_LIMIT};
use crate::memory::alloc::{MEM_COMMIT, MEM_RESERVE, MEM_TOP_DOWN};
use crate::memory::protect::PageProtect;
use crate::sync::{SectionKey, ViewKind};

const PAGE: u32 = 0x1000;

#[derive(Debug, Clone, Copy)]
enum Act {
    Alloc { pages: u32, kind: u32, protect: u32 },
    Commit { which: usize, page: u32, pages: u32, protect: u32 },
    Decommit { which: usize, page: u32, pages: u32 },
    Protect { which: usize, page: u32, pages: u32, protect: u32 },
    Release { which: usize },
}

fn protections() -> impl Strategy<Value = u32> {
    prop::sample::select(vec![0x01_u32, 0x02, 0x04, 0x10, 0x20, 0x40, 0x104])
}

fn acts() -> impl Strategy<Value = Act> {
    let kinds = prop::sample::select(vec![MEM_RESERVE, MEM_COMMIT, MEM_RESERVE | MEM_COMMIT, MEM_RESERVE | MEM_TOP_DOWN]);
    prop_oneof![
        (1_u32..40, kinds, protections()).prop_map(|(pages, kind, protect)| Act::Alloc { pages, kind, protect }),
        (0_usize..8, 0_u32..40, 1_u32..8, protections()).prop_map(|(which, page, pages, protect)| Act::Commit { which, page, pages, protect }),
        (0_usize..8, 0_u32..40, 1_u32..8).prop_map(|(which, page, pages)| Act::Decommit { which, page, pages }),
        (0_usize..8, 0_u32..40, 1_u32..8, protections()).prop_map(|(which, page, pages, protect)| Act::Protect { which, page, pages, protect }),
        (0_usize..8).prop_map(|which| Act::Release { which }),
    ]
}

const fn within(at: u32, page: u32, pages: u32) -> Span<u32> {
    Span { start: at.wrapping_add(page.wrapping_mul(PAGE)), len: pages.wrapping_mul(PAGE) }
}

fn run(vm: &mut Vm<'_>, act: Act) {
    let base = |space: &Space, which: usize| space.allocations.keys().nth(which).copied();
    match act {
        Act::Alloc { pages, kind, protect } => {
            vm.virtual_alloc(Asked { addr: 0, size: pages.wrapping_mul(PAGE), kind, protect }).unwrap().ok();
        }
        Act::Commit { which, page, pages, protect } => {
            let Some(at) = base(vm.space, which) else { return };
            vm.virtual_alloc(Asked { addr: at.wrapping_add(page.wrapping_mul(PAGE)), size: pages.wrapping_mul(PAGE), kind: MEM_COMMIT, protect }).unwrap().ok();
        }
        Act::Decommit { which, page, pages } => {
            let Some(at) = base(vm.space, which) else { return };
            // 確保の外を指すと、隣の確保に当たるか断られる。どちらも覚えは崩れない。
            vm.virtual_free(within(at, page, pages), MEM_DECOMMIT).unwrap().ok();
        }
        Act::Protect { which, page, pages, protect } => {
            let Some(at) = base(vm.space, which) else { return };
            vm.virtual_protect(within(at, page, pages), protect).unwrap().ok();
        }
        Act::Release { which } => {
            let Some(at) = base(vm.space, which) else { return };
            vm.virtual_free(Span { start: at, len: 0 }, MEM_RELEASE).unwrap().unwrap();
        }
    }
}

/// 利用者の範囲を `VirtualQuery` で端まで歩き、覚えの確保と合うことを確かめる。
fn walk(vm: &mut Vm<'_>) {
    let patched = BTreeSet::new();
    let mut at = USER_FIRST;
    let mut seen = BTreeSet::new();
    while at < SYSTEM_FIRST {
        let info = vm.virtual_query(at, &patched).unwrap().unwrap();
        assert!(info.size > 0 && info.size.is_multiple_of(PAGE) && info.bytes()[0..4] == at.to_le_bytes());
        match vm.space.at(at) {
            Some((base, _)) => {
                assert_eq!(info.allocation, base);
                seen.insert(base);
                let look = vm.look(at).unwrap();
                assert_eq!(matches!(look, Look::Page { .. }), info.state == MEM_COMMIT);
                let readable = info.state == MEM_COMMIT && info.protect != 0x01 && info.protect < 0x100;
                assert_eq!(vm.readable(Span { start: at, len: 1 }).unwrap(), readable);
            }
            None if info.allocation == 0 => assert_eq!(info.state, MEM_FREE),
            None => {}
        }
        at = at.saturating_add(info.size);
    }
    assert_eq!(seen.len(), vm.space.allocations.len());
}

/// 確保はマッピングで隙間なく覆われ、確保の外にマッピングは無い。
fn covered(space: &Space, fake: &Fake) {
    let mut total = 0_u64;
    for (&base, allocation) in &space.allocations {
        let mut at = base;
        while at < base.wrapping_add(allocation.len) {
            let (&first, &(last, ..)) = fake.mapped.range(..=at).next_back().unwrap();
            assert!(first <= at && at <= last && last < base.wrapping_add(allocation.len));
            at = last.wrapping_add(1);
        }
        total = total.wrapping_add(u64::from(allocation.len));
    }
    assert_eq!(u64::from(space.bytes()), total);
    let mapped: u64 = fake.mapped.iter().map(|(&first, entry)| u64::from(entry.0.wrapping_sub(first)).wrapping_add(1)).sum();
    assert_eq!(mapped, total);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn any_sequence_keeps_the_records_and_the_mappings_together(steps in prop::collection::vec(acts(), 1..24), budget in prop::option::of(0_u32..12)) {
        let (mut space, mut fake) = (Space::default(), Fake { commits: budget, ..Fake::default() });
        for act in steps {
            run(&mut Vm { space: &mut space, mapper: &mut fake }, act);
            covered(&space, &fake);
        }
        walk(&mut Vm { space: &mut space, mapper: &mut fake });
        let bases: Vec<u32> = space.allocations.keys().copied().collect();
        for base in bases {
            Vm { space: &mut space, mapper: &mut fake }.release(base).unwrap();
        }
        prop_assert!(fake.mapped.is_empty());
    }

    /// 途中で資源が尽きた確定は、ページの実体と権限を変えない。
    #[test]
    fn a_commit_that_runs_out_changes_nothing(holes in prop::collection::vec((0_u32..16, 1_u32..3), 0..5), budget in 0_u32..4) {
        let (mut space, mut fake) = (Space::default(), Fake::default());
        let mut vm = Vm { space: &mut space, mapper: &mut fake };
        let base = vm.reserve_committing(Reserving { len: PAGE.wrapping_mul(16), commit: 0 }, Origin::Virtual).unwrap().unwrap();
        for (page, pages) in holes {
            vm.virtual_alloc(Asked { addr: base.wrapping_add(page.wrapping_mul(PAGE)), size: pages.wrapping_mul(PAGE), kind: MEM_COMMIT, protect: 0x02 }).unwrap().ok();
        }
        let before = fake.pages();
        fake.commits = Some(budget);
        let outcome = Vm { space: &mut space, mapper: &mut fake }.commit_reserved(crate::memory::regions::Region { base, len: PAGE.wrapping_mul(16) }).unwrap();
        if outcome.is_err() {
            prop_assert_eq!(fake.pages(), before);
        } else {
            prop_assert_eq!(fake.backed(), u64::from(PAGE.wrapping_mul(16)));
        }
    }

    /// 上から探す確保は利用者の範囲の中で、下から探すものより上に来る。
    #[test]
    fn the_taken_places_stay_in_their_ranges(len in 1_u32..64, system in 1_u32..4) {
        let (mut space, mut fake) = (Space::default(), Fake::default());
        let mut vm = Vm { space: &mut space, mapper: &mut fake };
        let len = len.wrapping_mul(PAGE);
        let low = vm.allocate(len, Origin::Heap).unwrap().unwrap();
        let executable = vm.allocate_as(len, Origin::Image, PageProtect::ExecuteRead).unwrap().unwrap();
        prop_assert!(executable > low);
        let header = vm.table_header().unwrap().unwrap();
        let top = vm.find_user_top(len).unwrap().unwrap();
        prop_assert!(low >= USER_FIRST && low < header && header < top && top.wrapping_add(len) <= USER_LIMIT);
        let block = vm.system_block(system.wrapping_mul(PAGE)).unwrap().unwrap();
        prop_assert!(block >= SYSTEM_FIRST);
        prop_assert!(vm.release_system_page(low).is_err());
        vm.release_system_page(block).unwrap();
        prop_assert_eq!(vm.mapping_run(low..low.wrapping_add(len)).unwrap(), (Some(0x04), low.wrapping_add(len)));
        prop_assert_eq!(vm.commit_pages(crate::memory::pages::Pages { first: low, end: low.wrapping_add(len) }, kome::Prot::READ).unwrap(), Ok(()));
        prop_assert_eq!(vm.find_user(PAGE).unwrap().is_some(), true);
    }

    #[test]
    fn only_views_are_mapped_views(section in any::<u32>(), offset in any::<u32>()) {
        let view = View { section: SectionKey::new(section), offset, kind: ViewKind::Copy };
        let allocation = |origin| super::Allocation { len: PAGE, protect: view.kind.value(), origin };
        prop_assert_eq!(allocation(Origin::View(view)).mapped_view(), Some(view));
        prop_assert_eq!(allocation(Origin::Virtual).mapped_view(), None);
        prop_assert_eq!(faults(view.kind.prot()), false);
        prop_assert!(faults(ViewKind::NoAccess.prot()));
    }
}
