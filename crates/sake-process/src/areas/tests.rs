//! 使われている範囲の表を、ページごとの表 (一ページずつ書き換えるだけのもの) と比べる。

use super::{Area, Areas, Kind, highest_gap, lowest_gap};
use kome::Prot;
use proptest::prelude::*;

const PAGES: usize = 24;
const PAGE: u64 = crate::space::PAGE_BYTES;

type Model = [Option<(Prot, Kind)>; PAGES];

#[derive(Clone, Debug)]
enum Step {
    Remove(usize, usize),
    Insert(usize, usize, Prot, Kind),
    Protect(usize, usize, Prot),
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
                *held = Some((area.prot, area.kind));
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
                areas.remove(at(start), at(end));
                model[start..end].fill(None);
            }
            Step::Insert(start, end, prot, kind) => {
                assert_eq!(areas.overlaps(at(start), at(end)), model[start..end].iter().any(Option::is_some));
                if !areas.overlaps(at(start), at(end)) {
                    areas.insert(Area { start: at(start), end: at(end), prot, kind });
                    model[start..end].fill(Some((prot, kind)));
                }
            }
            Step::Protect(start, end, prot) => {
                let covered = (start..end).find(|page| model[*page].is_none()).unwrap_or(end);
                assert_eq!(areas.protect(at(start), at(end), prot), at(covered));
                for held in model[start..covered].iter_mut().flatten() {
                    held.0 = prot;
                }
            }
            Step::ExtendDown(start, to) => {
                if start < PAGES && areas.at_or_above(at(start)).is_some_and(|area| area.start == at(start)) && !areas.overlaps(at(to), at(start)) {
                    areas.extend_down(at(start), at(to));
                    let held = model[start];
                    model[to..start].fill(held);
                }
            }
        }
        assert_eq!(pages(&areas), model);
    }
    (areas, model)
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
        // スタックの範囲の先頭の下は、`gap` ページだけ塞がっている。
        let mut taken = model.map(|held| held.is_some());
        for area in areas.as_slice().iter().filter(|area| area.kind == Kind::Stack) {
            for (page, held) in taken.iter_mut().enumerate() {
                *held |= at(page) < area.start && at(page) >= area.start.saturating_sub(at(gap));
            }
        }
        let fits = |start: &usize| start.saturating_add(len) <= high && taken.iter().skip(*start).take(len).all(|held| !held);
        prop_assert_eq!(highest_gap(areas.as_slice(), at(gap), at(low), at(high), at(len)), (low..PAGES).rev().find(fits).map(at));
        prop_assert_eq!(lowest_gap(areas.as_slice(), at(gap), at(low), at(high), at(len)), (low..PAGES).find(fits).map(at));
    }
}
