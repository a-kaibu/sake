use proptest::prelude::*;

use super::{Item, Pick, Ring, Slot, SystemItem, Way, beside, neighbour};

fn any_item() -> impl Strategy<Value = Item> {
    prop_oneof![any::<u32>().prop_map(Pick::Command), Just(Pick::Separator)].prop_map(|pick| Item { pick, state: 0, mnemonic: None })
}

/// 区切りでない位置を並べて数えた答え。
fn walked(items: &[Item], from: Option<u32>, way: Way) -> Option<u32> {
    let selectable: Vec<u32> = (0u32..).zip(items).filter(|(_, item)| item.pick != Pick::Separator).map(|(at, _)| at).collect();
    match way {
        Way::Next => selectable.iter().copied().find(|at| from.is_none_or(|from| *at > from)).or_else(|| selectable.first().copied()),
        Way::Previous => selectable.iter().rev().copied().find(|at| from.is_none_or(|from| *at < from)).or_else(|| selectable.last().copied()),
    }
}

/// 行の場所を順に並べた輪。
fn ring_slots(count: u32, system: SystemItem) -> Vec<Slot> {
    let head = match system {
        SystemItem::Present => Some(Slot::System),
        SystemItem::Absent => None,
    };
    head.into_iter().chain((0..count).map(Slot::Item)).collect()
}

proptest! {
    #[test]
    fn the_neighbour_is_the_next_item_that_is_not_a_separator(items in proptest::collection::vec(any_item(), 0..8), from in proptest::option::of(0u32..8), next in any::<bool>()) {
        let from = from.filter(|from| usize::try_from(*from).is_ok_and(|from| from < items.len()));
        let way = if next { Way::Next } else { Way::Previous };
        prop_assert_eq!(neighbour(&items, from, way), walked(&items, from, way));
    }

    #[test]
    fn beside_steps_once_around_the_bar(items in proptest::collection::vec(any_item(), 1..8), at in any::<proptest::sample::Index>(), present in any::<bool>(), next in any::<bool>()) {
        let system = if present { SystemItem::Present } else { SystemItem::Absent };
        let way = if next { Way::Next } else { Way::Previous };
        let Ok(count) = u32::try_from(items.len()) else {
            return Err(TestCaseError::fail("項目が多すぎる"));
        };
        let slots = ring_slots(count, system);
        let here = at.index(slots.len());
        let moved = match way {
            Way::Next => slots.iter().cycle().skip(here).nth(1),
            Way::Previous => slots.iter().rev().cycle().skip_while(|slot| **slot != slots[here]).nth(1),
        };
        prop_assert_eq!(beside(slots[here], Ring { items: &items, system }, way), moved.copied());
    }
}
