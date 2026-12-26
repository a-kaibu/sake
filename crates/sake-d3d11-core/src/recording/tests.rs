//! 写しの帳簿の性質。確保の失敗を混ぜた操作の列を、番ごとの素朴な見本と突き合わせる。

use std::collections::BTreeMap;

use proptest::prelude::*;

use super::{Mapped, Sub, close, discard, reopen};
use crate::lives::{Id, Kind, Objects};

/// 何も持たない物。
struct Bare;

impl Kind for Bare {
    fn holding(&self) -> Vec<Id> {
        Vec::new()
    }
}

/// 三つの資源。
fn resources() -> [Id; 3] {
    let mut objects: Objects<Bare> = Objects::default();
    [(); 3].map(|()| objects.place(Bare, Vec::new(), Vec::new()).unwrap())
}

/// 帳簿への一つの操作。
#[derive(Clone, Copy, Debug)]
enum Step {
    /// WRITE_DISCARD。`bool` は領域を確保できたか。
    Discard(usize, u32, bool),
    /// WRITE_NO_OVERWRITE。
    Reopen(usize, u32),
    /// Unmap。
    Close(usize, u32),
}

fn step() -> impl Strategy<Value = Step> {
    let at = (0usize..3, 0u32..2);
    prop_oneof![
        (at.clone(), prop::bool::weighted(0.8)).prop_map(|((resource, sub), kept)| Step::Discard(resource, sub, kept)),
        at.clone().prop_map(|(resource, sub)| Step::Reopen(resource, sub)),
        at.prop_map(|(resource, sub)| Step::Close(resource, sub)),
    ]
}

proptest! {
    #[test]
    fn closing_returns_each_open_region_once(steps in prop::collection::vec(step(), 0..60)) {
        let resources = resources();
        let mut maps: Vec<Mapped<u32>> = Vec::new();
        // 番ごとの今の領域と、開いているか。
        let mut model: BTreeMap<(usize, u32), (u32, bool)> = BTreeMap::new();
        let mut allocated = Vec::new();
        for (memory, step) in (1u32..).zip(steps) {
            match step {
                Step::Discard(resource, sub, kept) => {
                    if kept {
                        discard(&mut maps, Sub { resource: resources[resource], sub }, memory, 16);
                        model.insert((resource, sub), (memory, true));
                        allocated.push(memory);
                    }
                }
                Step::Reopen(resource, sub) => {
                    let expected = model.get_mut(&(resource, sub)).map(|entry| {
                        entry.1 = true;
                        entry.0
                    });
                    prop_assert_eq!(reopen(&mut maps, Sub { resource: resources[resource], sub }), expected);
                }
                Step::Close(resource, sub) => {
                    let expected = model.get_mut(&(resource, sub)).filter(|entry| entry.1).map(|entry| {
                        entry.1 = false;
                        entry.0
                    });
                    let closed = close(&mut maps, Sub { resource: resources[resource], sub }).map(|mapped| mapped.memory);
                    prop_assert_eq!(closed, expected);
                }
            }
            // どの時点でも、確保した領域は一度ずつ帳簿にあり (返し漏れも二度返しも無い)、開いている領域は見本と同じ。
            let held: Vec<u32> = maps.iter().map(|mapped| mapped.memory).collect();
            prop_assert_eq!(&held, &allocated);
            let mut open: Vec<u32> = maps.iter().filter(|mapped| mapped.open).map(|mapped| mapped.memory).collect();
            let mut wanted: Vec<u32> = model.values().filter(|entry| entry.1).map(|entry| entry.0).collect();
            open.sort_unstable();
            wanted.sort_unstable();
            prop_assert_eq!(open, wanted);
        }
    }
}

#[test]
fn discarding_replaces_the_region_of_the_part() {
    let [resource, ..] = resources();
    let at = Sub { resource, sub: 0 };
    let mut maps: Vec<Mapped<u32>> = Vec::new();
    discard(&mut maps, at, 1, 4);
    discard(&mut maps, at, 2, 4);
    assert_eq!(maps.iter().map(|mapped| (mapped.memory, mapped.open)).collect::<Vec<_>>(), [(1, false), (2, true)]);
}

#[test]
fn writing_without_discard_needs_an_earlier_discard() {
    let [resource, other, _] = resources();
    let mut maps: Vec<Mapped<u32>> = Vec::new();
    discard(&mut maps, Sub { resource, sub: 0 }, 1, 4);
    assert_eq!(reopen(&mut maps, Sub { resource, sub: 1 }), None);
    assert_eq!(reopen(&mut maps, Sub { resource: other, sub: 0 }), None);
    assert_eq!(reopen(&mut maps, Sub { resource, sub: 0 }), Some(1));
}
