//! 切り抜きの初期化の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::grid::Grid;
use crate::object::Face;

/// 切り抜きと、ゲストの作った源と、その表と、矩形。
const THIS: u32 = 0x1000;
const SOURCE: u32 = 0x2000;
const TABLE: u32 = 0x3000;
const RECT: u32 = 0x4000;

/// 源の表の番号 `slot` の呼び先。
const fn target(slot: u32) -> u32 {
    slot.saturating_add(0x7000)
}

fn placed(words: [i32; 4]) -> BTreeMap<u32, u8> {
    let table = [ADD_REF, GET_SIZE].into_iter().flat_map(|slot| (Grid { at: TABLE, stride: 4 }.row(slot)..).zip(target(slot).to_le_bytes()));
    (SOURCE..).zip(TABLE.to_le_bytes()).chain(table).chain((RECT..).zip(words.into_iter().flat_map(i32::to_le_bytes))).collect()
}

/// 初期化の方法の借りる状態。
fn clipping<'a>(objects: &'a mut Objects, memory: &'a mut BTreeMap<u32, u8>) -> State<'a> {
    State { objects, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))), word: sake_winapi::word::Word::Narrow }
}

proptest! {
    #[test]
    fn a_guest_source_is_sized_then_referenced(words in proptest::array::uniform4(0i32..6), width in 1u32..6, height in 1u32..6) {
        let mut objects = Objects::default();
        objects.insert(Face::Clipper, THIS, Object::Clipper(None));
        let mut memory = placed(words);
        let started = InitializeClipper::start(clipping(&mut objects, &mut memory), (ComObject(THIS), ComObject(SOURCE), Va::new(RECT)));
        let Ok(Step::Ask(call, next)) = started else { return Err(TestCaseError::fail("大きさを聞いていない")) };
        prop_assert_eq!(call.target, target(GET_SIZE));
        let returned = Returned { value: 0, blocks: vec![width.to_le_bytes().to_vec(), height.to_le_bytes().to_vec()] };
        let resumed = InitializeClipper::resume(clipping(&mut objects, &mut memory), next, returned);
        let inside = clipped(words, Size { width, height }).is_ok();
        match resumed {
            Ok(Step::Ask(call, next)) => {
                prop_assert!(inside);
                prop_assert_eq!(call.target, target(ADD_REF));
                prop_assert_eq!(next, Initializing::Referenced(0));
                let held = matches!(objects.kind_ref(THIS), Some(Object::GuestClipper(_)));
                prop_assert!(held);
            }
            other => {
                prop_assert!(!inside);
                prop_assert_eq!(other, Ok(Step::Done(Answer::new(0x8007_0057))));
            }
        }
    }
}
