use proptest::prelude::*;

use sake_guestmem::Page;
use sake_guestmem::backing::Generation;

use super::{Chain, Claim, Placements};
use crate::abi::{Running, Slot, Span, Spans, Watch};

/// `start` から 1 バイトのブロックの命令。
fn running(start: u32) -> Running {
    Running { span: Spans::one(Span { start, bytes: 1 }), watch: Watch::new(&[(Page::of(start), Generation::default())]).unwrap() }
}

proptest! {
    /// 置く・空にする・module を返すを好きな順に行っても、欄と module の対応は一対一で、素朴な配列の模型と同じ。
    #[test]
    fn placements_keep_one_slot_per_module(ops in proptest::collection::vec((0u8..4, 0u32..6, 0i32..6), 0..60)) {
        let mut placements = Placements::new();
        let mut model = [None::<i32>; 6];
        let at = |model: &[Option<i32>; 6], module| (0u32..).zip(model).find(|(_, held)| **held == Some(module)).map(|(slot, _)| Slot::new(slot));
        for (op, slot, module) in ops {
            let index = usize::try_from(slot).unwrap();
            match op {
                0 => {
                    let other = at(&model, module).filter(|other| *other != Slot::new(slot));
                    if let Some(other) = other {
                        model[usize::try_from(other.index()).unwrap()] = None;
                    }
                    model[index] = Some(module);
                    prop_assert_eq!(placements.put(Slot::new(slot), module), other);
                }
                1 => {
                    model[index] = None;
                    placements.empty(Slot::new(slot));
                }
                2 => {
                    let held = at(&model, module);
                    if let Some(held) = held {
                        model[usize::try_from(held.index()).unwrap()] = None;
                    }
                    prop_assert_eq!(placements.remove(module), held);
                }
                _ => {
                    model = [None; 6];
                    placements.clear();
                }
            }
        }
        for module in 0i32..6 {
            prop_assert_eq!(placements.remove(module), at(&model, module));
        }
    }

    /// 欄を空けると、同じ番地はまたその欄を取り、他の番地の欄は保たれる。
    #[test]
    fn a_released_slot_is_taken_again(start: u32, apart in 1u32..1024) {
        let other = start.wrapping_add(apart);
        let mut chain: Chain = Chain::default();
        prop_assert_eq!(chain.release(start), None);
        let Claim::Take(slot) = chain.claim(start) else { return Err(TestCaseError::fail("空の表の欄は取れる")) };
        chain.insert(slot, start, running(start));
        let Claim::Take(neighbour) = chain.claim(other) else { return Ok(()) };
        chain.insert(neighbour, other, running(other));
        prop_assert_eq!(chain.release(start), Some(slot));
        prop_assert_eq!(chain.release(start), None);
        prop_assert_eq!(chain.claim(other), Claim::Held);
        prop_assert_eq!(chain.claim(start), Claim::Take(slot));
    }
}
