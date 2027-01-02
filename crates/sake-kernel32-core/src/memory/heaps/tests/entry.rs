//! ヒープの関数の入口の性質: 順番を頼む前に何も変えず、頼んだ後の一手は覚えの関数と同じ答え。

use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::args::{Flags, HeapHandle};
use sake_winapi::portable::ByteSize;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::{TRUE, Word};

use super::World;
use crate::memory::heaps::entry::{
    ArenaOp, HeapAlloc, HeapLock, HeapSeat, HeapTurn, InTurn, Turned, get_process_heap, heap_create, heap_destroy, heap_size, heap_unlock, heap_walk,
};
use crate::memory::heaps::{PROCESS_HEAP, Target};

#[derive(Default)]
pub(super) struct Seat {
    pub(super) world: World,
    /// 覚えにした、確かめでない一手。
    changed: Vec<ArenaOp>,
    held: Vec<u32>,
    forgotten: Vec<u32>,
}

impl HeapSeat for Seat {
    fn arena(&mut self, target: Target, op: ArenaOp) -> Result<Answer, Halt> {
        if op != ArenaOp::Check {
            self.changed.push(op);
        }
        self.world.arena(Word::Narrow).perform(target, op)
    }

    fn enter(&mut self, heap: u32) -> Result<(), Halt> {
        self.held.push(heap);
        Ok(())
    }

    fn leave(&mut self, heap: u32) -> Result<(), Halt> {
        let at = self.held.iter().rposition(|held| *held == heap);
        at.map(|at| { self.held.remove(at); }).ok_or(Halt::Refused(crate::cases::Kernel32Case::HeapUnlockWithoutLock.into()))
    }

    fn forget(&mut self, heap: u32) -> Result<(), Halt> {
        self.forgotten.push(heap);
        Ok(())
    }
}

type Stepped = Result<Step<HeapTurn, Turned>, Halt>;

fn asked(step: Stepped) -> (HeapTurn, Turned) {
    match step {
        Ok(Step::Ask(turn, next)) => (turn, next),
        other => panic!("順番を頼まない: {other:?}"),
    }
}

fn done(step: Stepped) -> Answer {
    match step {
        Ok(Step::Done(answer)) => answer,
        other => panic!("答えない: {other:?}"),
    }
}

proptest! {
    #[test]
    fn the_turn_is_asked_before_any_change(size in 0_u32..5000, flags in prop_oneof![Just(0_u32), Just(1), Just(8), Just(9)]) {
        let mut seat = Seat::default();
        let (turn, next) = asked(InTurn::<HeapAlloc>::start(&mut seat, (HeapHandle(PROCESS_HEAP), Flags(flags), ByteSize(size))));
        prop_assert_eq!(turn, HeapTurn(Target { heap: PROCESS_HEAP, flags }));
        prop_assert!(seat.changed.is_empty());
        let block = done(InTurn::<HeapAlloc>::resume(&mut seat, next, ())).value;
        prop_assert_ne!(block, 0);
        let measured = heap_size(&mut seat, (HeapHandle(PROCESS_HEAP), Flags(0), Va::new(block)));
        prop_assert_eq!(measured.map(|answer| answer.value), Ok(size));
    }

    #[test]
    fn a_lock_is_entered_after_the_turn(depth in 1_usize..5) {
        let mut seat = Seat::default();
        for _ in 0..depth {
            let (_, next) = asked(InTurn::<HeapLock>::start(&mut seat, (HeapHandle(PROCESS_HEAP),)));
            prop_assert_eq!(done(InTurn::<HeapLock>::resume(&mut seat, next, ())).value, TRUE);
        }
        prop_assert_eq!(seat.held.len(), depth);
        for _ in 0..depth {
            prop_assert_eq!(heap_unlock(&mut seat, (HeapHandle(PROCESS_HEAP),)).map(|answer| answer.value), Ok(TRUE));
        }
        prop_assert!(heap_unlock(&mut seat, (HeapHandle(PROCESS_HEAP),)).is_err());
    }

    #[test]
    fn the_checks_refuse_the_same_handles_as_the_calls(handle in any::<u32>(), entry in any::<u32>()) {
        prop_assume!(handle != PROCESS_HEAP);
        let mut seat = Seat::default();
        let heap = HeapHandle(handle);
        prop_assert!(InTurn::<HeapAlloc>::start(&mut seat, (heap, Flags(0), ByteSize(1))).is_err());
        prop_assert!(heap_unlock(&mut seat, (heap,)).is_err());
        prop_assert!(heap_walk(&mut seat, (heap, Va::new(entry))).is_err());
    }
}

#[test]
fn the_process_heap_is_answered() {
    assert_eq!(get_process_heap(&mut Seat::default(), ()).map(|answer| answer.value), Ok(PROCESS_HEAP));
}

#[test]
fn a_destroyed_heap_forgets_its_lock() {
    let mut seat = Seat::default();
    let made = heap_create(&mut seat, (Flags(0), ByteSize(0), ByteSize(0))).map(|answer| answer.value);
    let Ok(made) = made else { panic!("作れない") };
    assert_eq!(heap_destroy(&mut seat, (HeapHandle(made),)).map(|answer| answer.value), Ok(TRUE));
    assert_eq!(seat.forgotten, [made]);
    assert!(heap_destroy(&mut seat, (HeapHandle(made),)).is_err());
}
