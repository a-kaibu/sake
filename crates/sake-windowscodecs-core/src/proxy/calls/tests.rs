//! `IWIC…_Proxy` の方法の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::relay::Relay;
use crate::grid::Grid;
use crate::testing::word;

/// 物と、表と、矩形と、出力先。
const THIS: u32 = 0x1000;
const TABLE: u32 = 0x2000;
const RECT: u32 = 0x3000;
const OUT: u32 = 0x4000;

/// 物と表を置いたメモリ。表の `slot` 番目は `target`、矩形は `rect`。
fn placed(slot: u32, target: u32, rect: [i32; 4]) -> BTreeMap<u32, u8> {
    let table = Grid { at: TABLE, stride: 4 }.row(slot);
    let words = rect.into_iter().flat_map(i32::to_le_bytes);
    (THIS..).zip(TABLE.to_le_bytes()).chain((table..).zip(target.to_le_bytes())).chain((RECT..).zip(words)).chain((OUT..OUT + 4).map(|at| (at, 0xcc))).collect()
}

/// メソッドを呼ぶ方法の借りる状態。
fn calling(memory: &mut BTreeMap<u32, u8>) -> State<'_> {
    State { guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))), word: sake_winapi::word::Word::Narrow }
}

proptest! {
    #[test]
    fn the_method_in_the_table_is_called(target in 0x1_0000u32.., second in 0u32..3) {
        let mut memory = placed(7, target, [0; 4]);
        let started = Relay::<PassedOn<7, 0b11, Of2>>::start(calling(&mut memory), (Passed(THIS), Passed(second)));
        match started {
            Ok(Step::Ask(call, ())) => {
                prop_assert!(second != 0);
                prop_assert_eq!(call, Invoke { target, args: vec![Argument::Value(THIS), Argument::Value(second)] });
            }
            other => {
                prop_assert_eq!(second, 0);
                prop_assert_eq!(other, Ok(Step::Done(Answer::new(0x8007_0057))));
            }
        }
    }

    #[test]
    fn an_empty_rectangle_is_passed_as_null(rect in proptest::array::uniform4(-2i32..3)) {
        let mut memory = placed(WRITE_SOURCE, 0x5000, rect);
        let started = Relay::<WriteSource>::start(calling(&mut memory), (ComObject(THIS), ComObject(0x9000), Va::new(RECT)));
        let passed = match started {
            Ok(Step::Ask(call, ())) => call.args.get(2).cloned(),
            _ => None,
        };
        let expected = drawable(rect).map(|some| Argument::Value(if some { RECT } else { 0 }));
        prop_assert_eq!(passed, expected);
    }

    #[test]
    fn the_count_is_copied_out(count in any::<u32>(), value in any::<u32>()) {
        let mut memory = placed(GET_COLOR_COUNT, 0x5000, [0; 4]);
        let started = GetColorCount::start(calling(&mut memory), (ComObject(THIS), Va::new(OUT)));
        let Ok(Step::Ask(_, next)) = started else { return Err(TestCaseError::fail("呼んでいない")) };
        let returned = Returned { value, blocks: vec![count.to_le_bytes().to_vec()] };
        let done = GetColorCount::resume(calling(&mut memory), next, returned);
        prop_assert_eq!(done, Ok(Step::Done(Answer::new(value))));
        prop_assert_eq!(word(&memory, OUT), count);
    }
}
