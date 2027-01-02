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
use crate::memory::heaps::information::{HeapClass, Informing, heap_set_information};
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
