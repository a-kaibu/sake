//! HeapSetInformation の種類ごとの答えを、測った表と比べる。

use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::args::{FromArg as _, HeapHandle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::portable::ByteSize;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::entry::Seat;
use crate::memory::heaps::entry::heap_create;
use crate::memory::heaps::information::{HeapClass, Informing, heap_query_information, heap_set_information};
use crate::memory::heaps::{PROCESS_HEAP, Target};
use sake_winapi::args::Flags;

impl Informing for Seat {
    fn guest(&mut self) -> Guest<'_> {
        let id = self.world.arena(Word::Narrow).id;
        Guest::new(&mut self.world.machine, id)
    }
}

proptest! {
    #[test]
    fn each_kind_answers_as_measured(kind in 0_u32..6, value in 0_u32..4, length in 0_u32..8, known in any::<bool>(), null in any::<bool>()) {
        let mut seat = Seat::default();
        let made = heap_create(&mut seat, (Flags(0), ByteSize(0), ByteSize(0)))?.value;
        let Ok(block) = seat.world.arena(Word::Narrow).heap_alloc(Target { heap: made, flags: 0 }, 4) else { return Err(TestCaseError::fail("取れないブロック")) };
        let info = Va::new(block.value);
        seat.guest().write(info, &value.to_le_bytes())?;
        let heap = HeapHandle(if known { PROCESS_HEAP } else { 0x33 });
        let at = if null { Va::new(0) } else { info };
        let answer = heap_set_information(&mut seat, (heap, HeapClass::from_arg(kind), at, ByteSize(length)));
        let fail = |error| Ok(Answer::fail(error, FALSE));
        let yes = Ok(Answer::new(TRUE));
        match (kind, known, null) {
            (1, _, _) => prop_assert_eq!(answer, yes),
            (3, _, true) => prop_assert_eq!(answer, fail(WinError::INVALID_PARAMETER)),
            (3, _, false) | (_, false, _) => prop_assert!(matches!(answer, Err(Halt::Refused(_)))),
            (0, true, _) if length < 4 => prop_assert_eq!(answer, fail(WinError::INSUFFICIENT_BUFFER)),
            (0, true, true) => prop_assert!(matches!(answer, Err(Halt::Fault(_)))),
            (0, true, false) => prop_assert_eq!(answer, if value == 2 { yes } else { fail(WinError::GEN_FAILURE) }),
            (_, true, _) => prop_assert_eq!(answer, yes),
        }
    }
}

proptest! {
    /// プロセスのヒープは 2、作ったヒープは 0 で、低断片化にすると 2。短い入れ物は要る長さだけを書く。
    #[test]
    fn a_query_tells_the_fragmentation(set in any::<bool>(), length in 0_u32..8, options in 0_u32..2, maximum in prop_oneof![Just(0_u32), Just(0x1_0000)]) {
        let mut seat = Seat::default();
        let made = heap_create(&mut seat, (Flags(options), ByteSize(0), ByteSize(maximum)))?.value;
        let Ok(block) = seat.world.arena(Word::Narrow).heap_alloc(Target { heap: made, flags: 0 }, 8) else { return Err(TestCaseError::fail("取れないブロック")) };
        let info = Va::new(block.value);
        let needed = Va::new(block.value.wrapping_add(4));
        seat.guest().write(info, &2_u32.to_le_bytes())?;
        if set {
            let able = options == 0 && maximum == 0;
            let answer = heap_set_information(&mut seat, (HeapHandle(made), HeapClass::from_arg(0), info, ByteSize(4)))?;
            prop_assert_eq!(answer, if able { Answer::new(TRUE) } else { Answer::fail(WinError::INVALID_PARAMETER, FALSE) });
        }
        seat.guest().write(info, &7_u32.to_le_bytes())?;
        let answer = heap_query_information(&mut seat, (HeapHandle(made), HeapClass::from_arg(0), info, ByteSize(length), needed))?;
        prop_assert_eq!(answer.value, u32::from(length >= 4));
        prop_assert_eq!(seat.guest().read::<4>(needed).map(u32::from_le_bytes)?, 4);
        let expected = if length < 4 { 7 } else if set && options == 0 && maximum == 0 { 2 } else { 0 };
        prop_assert_eq!(seat.guest().read::<4>(info).map(u32::from_le_bytes)?, expected);
        let process = heap_query_information(&mut seat, (HeapHandle(PROCESS_HEAP), HeapClass::from_arg(0), info, ByteSize(4), Va::new(0)))?;
        prop_assert_eq!(process.value, 1);
        prop_assert_eq!(seat.guest().read::<4>(info).map(u32::from_le_bytes)?, 2);
    }
}

proptest! {
    /// 低断片化にできたヒープだけが、その値を答える。
    #[test]
    fn only_able_heaps_are_fragmented(options in 0_u32..2, maximum in prop_oneof![Just(0_u32), Just(0x1_0000)]) {
        let mut seat = Seat::default();
        let made = heap_create(&mut seat, (Flags(options), ByteSize(0), ByteSize(maximum)))?.value;
        let heaps = &mut *seat.world.arena(Word::Narrow).heaps;
        let target = Target { heap: made, flags: 0 };
        prop_assert_eq!(heaps.compatibility(target)?, 0);
        let able = options == 0 && maximum == 0;
        prop_assert_eq!(heaps.fragment(target)?, able);
        prop_assert_eq!(heaps.compatibility(target)?, if able { 2 } else { 0 });
    }
}
