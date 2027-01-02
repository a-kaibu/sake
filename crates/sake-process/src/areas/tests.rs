//! 使われている範囲の表を、ページごとの表 (一ページずつ書き換えるだけのもの) と比べる。

use super::{Wanted, Area, Areas, Dumping, Kind, Marking, Marks, SharedObject, View, highest_gap, lowest_gap};
use crate::areas::KernelPage;
use kome::Prot;
use proptest::prelude::*;

const PAGES: usize = 24;
const PAGE: u64 = crate::space::PAGE_BYTES;

type Model = [Option<(Prot, Kind, bool)>; PAGES];

#[derive(Clone, Debug)]
enum Step {
    Remove(usize, usize),
    Insert(usize, usize, Prot, Kind),
    Protect(usize, usize, Prot),
    Lock(usize, usize, bool),
    UnlockAll,
    ExtendDown(usize, usize),
}

fn at(page: usize) -> u64 {
    u64::try_from(page).unwrap().saturating_mul(PAGE)
}

fn step() -> impl Strategy<Value = Step> {
    let range = (0..PAGES, 1..=8usize).prop_map(|(start, len)| (start, start.saturating_add(len).min(PAGES)));
    let prot = prop::sample::select(vec![Prot::NONE, Prot::READ, Prot::READ_WRITE]);
    let kind = prop::sample::select(vec![Kind::Private, Kind::Stack, Kind::Object(1), Kind::Object(2)]);
    prop_oneof![
        range.clone().prop_map(|(start, end)| Step::Remove(start, end)),
        (range.clone(), prot.clone(), kind).prop_map(|((start, end), prot, kind)| Step::Insert(start, end, prot, kind)),
        (range.clone(), prot).prop_map(|((start, end), prot)| Step::Protect(start, end, prot)),
        (range.clone(), any::<bool>()).prop_map(|((start, end), locked)| Step::Lock(start, end, locked)),
        Just(Step::UnlockAll),
        range.prop_map(|(to, start)| Step::ExtendDown(start, to)),
    ]
}

/// 表をページごとに書き下したもの。続きの範囲がまとまっていることも確かめる。
fn pages(areas: &Areas) -> Model {
    let mut pages = [None; PAGES];
    let mut below: Option<Area> = None;
    for area in areas.as_slice() {
        assert!(area.start < area.end && below.is_none_or(|below| below.end <= area.start && !area.continues(&below)), "{areas:?}");
        for (page, held) in pages.iter_mut().enumerate() {
            if (area.start..area.end).contains(&at(page)) {
                *held = Some((area.prot, area.kind, area.locked));
            }
        }
        below = Some(*area);
    }
    assert_eq!(areas.count(), areas.as_slice().len());
    pages
}

fn follow(steps: Vec<Step>) -> (Areas, Model) {
    let mut areas = Areas::default();
    let mut model: Model = [None; PAGES];
    for step in steps {
        match step {
            Step::Remove(start, end) => {
                areas.remove(&(at(start)..at(end)));
                model[start..end].fill(None);
            }
            Step::Insert(start, end, prot, kind) => {
                assert_eq!(areas.overlaps(&(at(start)..at(end))), model[start..end].iter().any(Option::is_some));
                if !areas.overlaps(&(at(start)..at(end))) {
                    areas.insert(Area { start: at(start), end: at(end), prot, kind, locked: false, marks: Marks::default() });
                    model[start..end].fill(Some((prot, kind, false)));
                }
            }
            Step::Protect(start, end, prot) => {
                let covered = (start..end).find(|page| model[*page].is_none()).unwrap_or(end);
                assert_eq!(areas.protect(&(at(start)..at(end)), prot), at(covered));
                for held in model[start..covered].iter_mut().flatten() {
                    held.0 = prot;
                }
            }
            Step::Lock(start, end, locked) => {
                let covered = (start..end).find(|page| model[*page].is_none()).unwrap_or(end);
                assert_eq!(areas.lock(&(at(start)..at(end)), locked), at(covered));
                for held in model[start..covered].iter_mut().flatten() {
                    held.2 = locked;
                }
                let held = model[start..end].iter().filter(|page| page.is_some_and(|held| held.2)).count();
                assert_eq!(areas.locked_within(&(at(start)..at(end))), at(held));
            }
            Step::UnlockAll => {
                areas.unlock_all();
                for held in model.iter_mut().flatten() {
                    held.2 = false;
                }
            }
            Step::ExtendDown(start, to) => {
                if start < PAGES && areas.at_or_above(at(start)).is_some_and(|area| area.start == at(start)) && !areas.overlaps(&(at(to)..at(start))) {
                    areas.extend_down(&(at(to)..at(start)));
                    let held = model[start];
                    model[to..start].fill(held);
                }
            }
        }
        assert_eq!(pages(&areas), model);
    }
    (areas, model)
}

/// Linux 6.18 (x86-64) に `MAP_GROWSDOWN` の範囲を置いて測った答え: 間に別の範囲があれば、空きはその範囲のすぐ下まで。
/// 無ければ、伸びる範囲から隙間だけ離れる。
#[test]
fn only_the_nearest_area_above_keeps_its_gap() {
    let area = |start, end, kind| Area { start: at(start), end: at(end), prot: Prot::READ, kind, locked: false, marks: Marks::default() };
    let stack = area(20, 24, Kind::Stack);
    let object = area(16, 17, Kind::Object(1));
    for (areas, end) in [(&[stack][..], 12), (&[object, stack][..], 16)] {
        assert_eq!(highest_gap(areas, &(0..at(24)), Wanted { len: at(3), gap: at(8) }), Some(at(end - 3)));
        // 下から探すと、同じ端までの長さがちょうど入り、一ページ長ければ入らない。
        assert_eq!(lowest_gap(areas, &(0..at(24)), Wanted { len: at(end), gap: at(8) }), Some(0));
        assert_eq!(lowest_gap(areas, &(0..at(24)), Wanted { len: at(end + 1), gap: at(8) }), None);
    }
}

proptest! {
    #[test]
    fn the_table_follows_a_page_map(steps in proptest::collection::vec(step(), 1..24), page in 0..PAGES) {
        let (areas, model) = follow(steps);
        let above = areas.at_or_above(at(page));
        prop_assert_eq!(above.is_some_and(|area| area.start <= at(page)), model[page].is_some());
        prop_assert_eq!(above.is_some(), model[page..].iter().any(Option::is_some));
        let below = areas.below(at(page));
        let last = (0..page).rev().find(|below| model[*below].is_some());
        // 最後の使われているページが今のページへ続いていなければ、そこで終わる範囲が下にある。
        if let Some(last) = last.filter(|last| last.saturating_add(1) < page || model[page].is_none()) {
            prop_assert_eq!(below.map(|area| area.end), Some(at(last.saturating_add(1))));
        }
    }

    #[test]
    fn gaps_match_an_exhaustive_search(steps in proptest::collection::vec(step(), 1..24), low in 0..PAGES, high in 0..=PAGES, len in 1..6usize, gap in 0..3usize) {
        let (areas, model) = follow(steps);
        // 置く範囲は空いていて、そのすぐ上の使われているページがスタックなら `gap` ページだけ離れている。
        let fits = |start: &usize| {
            let end = start.saturating_add(len);
            let above = (end..PAGES).find_map(|page| model[page].map(|(_, kind, _)| (page, kind)));
            end <= high
                && model[*start..end.min(PAGES)].iter().all(Option::is_none)
                && above.is_none_or(|(page, kind)| kind != Kind::Stack || end.saturating_add(gap) <= page)
        };
        prop_assert_eq!(highest_gap(areas.as_slice(), &(at(low)..at(high)), Wanted { len: at(len), gap: at(gap) }), (low..PAGES).rev().find(fits).map(at));
        prop_assert_eq!(lowest_gap(areas.as_slice(), &(at(low)..at(high)), Wanted { len: at(len), gap: at(gap) }), (low..PAGES).find(fits).map(at));
    }
}

proptest! {
    #[test]
    fn kernel_pages_are_listed_by_their_names(page in prop::sample::select(vec![KernelPage::Code, KernelPage::Data])) {
        let expected: &[u8] = if page == KernelPage::Code { b"[vdso]" } else { b"[vvar]" };
        prop_assert_eq!(page.listed_name(), expected);
    }
}

#[test]
fn written_private_areas_stay_accounted() {
    let mut areas = Areas::default();
    let area = |start, kind, prot| Area { start: at(start), end: at(start + 1), prot, kind, locked: false, marks: Marks::default() };
    areas.insert(area(0, Kind::Private, Prot::READ));
    areas.insert(area(2, Kind::Private, Prot::READ_WRITE));
    areas.insert(area(4, Kind::Unreserved, Prot::READ_WRITE));
    let accounted = |areas: &Areas| areas.as_slice().iter().map(|area| area.marks.accounted).collect::<Vec<_>>();
    assert_eq!(accounted(&areas), [false, true, false]);
    areas.protect(&(at(0)..at(3)), Prot::NONE);
    assert_eq!(accounted(&areas), [false, true, false]);
}

proptest! {
    #[test]
    fn marking_changes_only_the_asked_range(start in 0..8usize, len in 1..4usize) {
        let mut areas = Areas::default();
        areas.insert(Area { start: at(0), end: at(12), prot: Prot::READ, kind: Kind::Private, locked: false, marks: Marks::default() });
        areas.mark(&(at(start)..at(start.saturating_add(len))), Marking::Dumping(Dumping::Left));
        for page in 0..12 {
            let asked = page >= start && page < start.saturating_add(len);
            let found = areas.at_or_above(at(page)).unwrap().marks.dumping;
            prop_assert_eq!(found, if asked { Dumping::Left } else { Dumping::Kept });
        }
        areas.mark(&(at(0)..at(12)), Marking::Dumping(Dumping::Kept));
        prop_assert_eq!(areas.count(), 1);
    }

    #[test]
    fn shared_content_ignores_where_it_was_placed(base in 0..64usize, other in 0..64usize, offset in 0..64usize, writable: bool) {
        let view = |base, writable| SharedObject::File(View { object: 7, base, writable });
        let first = view(at(base), writable);
        prop_assert_eq!(first.content(at(base.saturating_add(offset))), view(at(other), false).content(at(other.saturating_add(offset))));
        prop_assert_eq!(first.may_write(), writable);
    }
}
