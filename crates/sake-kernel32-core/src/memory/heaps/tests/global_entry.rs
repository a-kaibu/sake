//! Global と Local の入口の性質: 順番を頼んでから一手をし、手の中身と鍵の数が保たれる。

use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::args::{DataLength, Flags, Hglobal};
use sake_winapi::portable::ByteSize;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::Word;

use super::World;
use crate::memory::globals::Globals;
use crate::memory::heaps::entry::HeapTurn;
use crate::memory::heaps::global::Blocks;
use crate::memory::heaps::global::entry::{
    Allocate, BlockOp, BlockSeat, Global, InProcessTurn, Local, Measure, Queued, Reallocate, Release, flags, handle_of, lock, unlock,
};
use crate::memory::heaps::{PROCESS_HEAP, Target};
use crate::memory::moveable::{Family, MOVEABLE};

#[derive(Default)]
struct Seat {
    world: World,
    globals: Globals,
}

impl BlockSeat for Seat {
    fn blocks(&mut self, family: Family, op: BlockOp) -> Result<Answer, Halt> {
        Blocks { globals: &mut self.globals, arena: self.world.arena(Word::Narrow) }.perform(family, op)
    }
}

/// 順番を頼み、その後の一手の答えを返す。
fn called<F: Queued>(seat: &mut Seat, args: F::Args) -> Result<u32, Halt> {
    let Step::Ask(turn, next) = InProcessTurn::<Global, F>::start(seat, args)? else { panic!("順番を頼まない") };
    assert_eq!(turn, HeapTurn(Target { heap: PROCESS_HEAP, flags: 0 }));
    let Step::Done(answer) = InProcessTurn::<Global, F>::resume(seat, next, ())? else { panic!("答えない") };
    Ok(answer.value)
}

proptest! {
    #[test]
    fn each_call_answers_as_its_step(bytes in 1_u32..5000, grown in 1_u32..5000) {
        let mut seat = Seat::default();
        let handle = Hglobal(called::<Allocate>(&mut seat, (Flags(MOVEABLE), ByteSize(bytes))).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?);
        prop_assert_eq!(called::<Measure>(&mut seat, (handle,)), Ok(bytes));
        let data = lock::<Global>(&mut seat, (handle,)).map(|answer| answer.value);
        prop_assert!(data.is_ok_and(|data| data != 0));
        prop_assert_eq!(flags::<Local>(&mut seat, (handle,)).map(|answer| answer.value), Ok(1));
        prop_assert_eq!(handle_of::<Global>(&mut seat, (Va::new(data.unwrap_or_default()),)).map(|answer| answer.value), Ok(handle.0));
        prop_assert!(unlock::<Global>(&mut seat, (handle,)).is_ok());
        prop_assert_eq!(called::<Reallocate>(&mut seat, (handle, DataLength(grown), Flags(MOVEABLE))), Ok(handle.0));
        prop_assert_eq!(called::<Measure>(&mut seat, (handle,)), Ok(grown));
        prop_assert_eq!(called::<Release>(&mut seat, (handle,)), Ok(0));
        prop_assert!(called::<Measure>(&mut seat, (handle,)).is_err());
    }
}
