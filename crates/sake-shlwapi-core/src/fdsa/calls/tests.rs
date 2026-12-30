//! FDSA の処理の性質: 任意の番号の挿入と削除は、列の模型と同じ並びを配列に残す。

use proptest::prelude::{ProptestConfig, any, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use sake_winapi::portable::FdsaAt;
use super::{Destroy, InsertItem, fdsa_delete_item, fdsa_initialize};
use crate::heap::Heap;
use crate::fdsa::{Array, ON_HEAP};
use crate::testing::{place, process};

const AT: u32 = 0x1000;
const ITEMS: u32 = 0x2000;
const ITEM: u32 = 0x3000;
const BLOCKS: u32 = 0x1_0000;

fn guest(memory: &mut BTreeMap<u32, u8>) -> Guest<'_> {
    Guest::new(memory, process())
}

/// 配列の中の要素。
fn items(memory: &mut BTreeMap<u32, u8>) -> Vec<u8> {
    let array = Array::from_bytes(guest(memory).read(Va::new(AT)).unwrap());
    guest(memory).read_vec(Va::new(array.items), usize::try_from(array.count).unwrap()).unwrap()
}

/// 大きさ 1、伸ばす数 2 の、初めの配列の数 `count` の配列。
fn initialized(count: u32) -> (BTreeMap<u32, u8>, Option<Answer>) {
    let mut memory = BTreeMap::new();
    place(&mut memory, Va::new(AT), &[0xCC; 16]);
    place(&mut memory, Va::new(ITEMS), &[0xCC; 16]);
    place(&mut memory, Va::new(ITEM), &[0]);
    let answer = fdsa_initialize(guest(&mut memory), (DataLength(1), DataLength(2), FdsaAt::narrow(Va::new(AT)), Va::new(ITEMS), DataLength(count))).ok();
    (memory, answer)
}

/// 要素 `value` を番号 `index` に入れる。ヒープは、呼ぶたびに新しい所を返す模型。
fn insert(memory: &mut BTreeMap<u32, u8>, blocks: &mut u32, index: u32, value: u8) -> Option<Answer> {
    place(memory, Va::new(ITEM), &[value]);
    let mut step = InsertItem::start(guest(memory), (FdsaAt::narrow(Va::new(AT)), Index(index), Va::new(ITEM))).ok()?;
    loop {
        match step {
            Step::Done(answer) => return Some(answer),
            Step::Ask(Heap::Zeroed(size) | Heap::Block(size), next) => {
                *blocks = blocks.saturating_add(0x100);
                place(memory, Va::new(*blocks), &vec![0; usize::try_from(size).unwrap()]);
                step = InsertItem::resume(guest(memory), next, Some(*blocks)).ok()?;
            }
            Step::Ask(Heap::Free(block) | Heap::Return(block), next) => step = InsertItem::resume(guest(memory), next, Some(block)).ok()?,
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn inserted_items_stay_in_order(steps in proptest::collection::vec((0..10u32, any::<u8>()), 0..12)) {
        let (mut memory, _) = initialized(2);
        let mut blocks = BLOCKS;
        let mut model: Vec<u8> = Vec::new();
        for (index, value) in steps {
            let place = usize::try_from(index).unwrap().min(model.len());
            model.insert(place, value);
            prop_assert_eq!(insert(&mut memory, &mut blocks, index, value), Some(Answer::new(u32::try_from(place).unwrap())));
            prop_assert_eq!(items(&mut memory), model.clone());
        }
    }

    #[test]
    fn deleting_closes_the_gap(values in proptest::collection::vec(any::<u8>(), 0..8), index in 0..10u32) {
        let (mut memory, _) = initialized(8);
        let mut blocks = BLOCKS;
        for (at, &value) in (0u32..).zip(&values) {
            insert(&mut memory, &mut blocks, at, value);
        }
        let place = usize::try_from(index).unwrap();
        let mut model = values.clone();
        let held = place < model.len();
        if held {
            model.remove(place);
        }
        prop_assert_eq!(fdsa_delete_item(guest(&mut memory), (FdsaAt::narrow(Va::new(AT)), Index(index))), Ok(Answer::new(u32::from(held))));
        prop_assert_eq!(items(&mut memory), model);
    }

    #[test]
    fn an_initialized_array_is_empty_and_zeroed(half in 0..6u32) {
        let count = half.saturating_mul(2);
        let (mut memory, answer) = initialized(count);
        prop_assert_eq!(answer, Some(Answer::new(1)));
        prop_assert_eq!(items(&mut memory), Vec::new());
        let zeroed = guest(&mut memory).read_vec(Va::new(ITEMS), usize::try_from(count).unwrap()).unwrap();
        let expected = vec![0; usize::try_from(count).unwrap()];
        prop_assert_eq!(zeroed, expected);
    }

    #[test]
    fn only_a_heap_array_is_returned(flags: bool, block in 1..100u32) {
        let mut memory = BTreeMap::new();
        let array = Array { count: 0, items: block, capacity: 0, grow: 1, size: 1, flags: if flags { ON_HEAP } else { 0 }, rest: 0 };
        place(&mut memory, Va::new(AT), &array.bytes());
        let step = Destroy::start(guest(&mut memory), (FdsaAt::narrow(Va::new(AT)),));
        let expected = if flags { Step::Ask(Heap::Free(block), ()) } else { Step::Done(Answer::new(1)) };
        prop_assert_eq!(step, Ok(expected));
    }
}
