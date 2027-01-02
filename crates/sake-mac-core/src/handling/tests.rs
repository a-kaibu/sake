use proptest::prelude::*;

use super::deliver::{Next, Threaded};
use super::frame::{self, Interrupted, Registers, Saved, Trapped, layout};
use super::*;
use crate::signal::Sent;

const fn offered(size: u64, flags: u32) -> Offered {
    Offered { sp: 0x1000, size, flags }
}

#[test]
fn only_the_numbers_of_signals() {
    let known: Vec<i32> = (-2..40).filter(|&number| Number::new(number).is_some()).collect();
    assert_eq!(known, (1..=31).collect::<Vec<_>>());
    assert_eq!(Number::new(30).map(Number::bit), Some(1 << 29));
}

#[test]
fn what_sigaction_refuses() {
    let mut actions = Actions::default();
    for number in [-1, 0, 9, 17, 32] {
        assert_eq!(actions.change(number, None), Err(INVALID));
        assert_eq!(actions.change(number, Some(Action { handler: IGNORE, ..Action::default() })), Err(INVALID));
    }
    assert_eq!(actions, Actions::default());
}

#[test]
fn sigaction_reads_back_what_macos_keeps() {
    let mut actions = Actions::default();
    let new = Action { handler: 0x1000, mask: u32::MAX, flags: 0x7F };
    assert_eq!(actions.change(2, Some(new)), Ok(Action::default()));
    assert_eq!(actions.change(2, None), Ok(Action { handler: 0x1000, mask: 0xFFFE_FEFF, flags: 0x53 }));
    assert_eq!(actions.change(20, Some(new)), Ok(Action::default()));
    assert_eq!(actions.change(20, None), Ok(Action { handler: 0x1000, mask: 0xFFFE_FEFF, flags: 0x7B }));
}

#[test]
fn what_sigaltstack_refuses() {
    let mut stack = Alternate::default();
    assert_eq!(stack.flags(), STACK_DISABLED);
    assert_eq!(stack.change(offered(SMALLEST_STACK - 1, 0)), Err(NO_MEMORY));
    assert_eq!(stack.change(offered(0x10000, 2)), Err(INVALID));
    assert_eq!(stack.change(offered(0, STACK_DISABLED)), Err(NO_MEMORY));
    assert_eq!(stack, Alternate::default());
    assert_eq!(stack.change(offered(0x10000, 0)), Ok(()));
    assert_eq!(stack.flags(), 0);
    stack.on = true;
    assert_eq!(stack.change(offered(0x10000, 0)), Err(NOT_PERMITTED));
    assert_eq!(stack.flags(), STACK_ON);
}

#[test]
fn an_ignored_signal_is_not_kept() {
    let mut actions = Actions::default();
    let mut thread = Threaded { mask: u32::MAX, ..Threaded::default() };
    assert_eq!(actions.change(30, Some(Action { handler: IGNORE, ..Action::default() })).map(|_| ()), Ok(()));
    for number in [30, 20, 15] {
        thread.post(&actions, Number::new(number).unwrap());
    }
    assert_eq!(thread.pending, 1 << 14);
}

#[test]
fn a_handler_runs_with_its_mask() {
    let mut actions = Actions::default();
    let action = Action { handler: 0x1000, mask: 1 << 30, flags: RESET_HANDLER };
    for number in [30, 31] {
        assert_eq!(actions.change(number, Some(action)).map(|_| ()), Ok(()));
    }
    let mut thread = Threaded { mask: 1, ..Threaded::default() };
    thread.post(&actions, Number::new(30).unwrap());
    let Next::Handle(handled) = thread.next(&mut actions) else { panic!("no handler") };
    assert_eq!((handled.number.get(), handled.before, thread.mask), (30, 1, 1 | 1 << 29 | 1 << 30));
    assert_eq!(actions.action(handled.number), Action::default());
    thread.post(&actions, Number::new(31).unwrap());
    assert_eq!(thread.next(&mut actions), Next::Nothing);
    thread.mask = 0;
    assert!(matches!(thread.next(&mut actions), Next::Handle(_)));
    thread.post(&actions, Number::new(15).unwrap());
    thread.mask = 0;
    assert!(matches!(thread.next(&mut actions), Next::Default(Sent::Ends(_))));
}

#[test]
fn the_other_stack_is_taken_once() {
    let mut actions = Actions::default();
    assert_eq!(actions.change(30, Some(Action { handler: 0x1000, mask: 0, flags: ON_STACK })).map(|_| ()), Ok(()));
    let mut thread = Threaded::default();
    thread.post(&actions, Number::new(30).unwrap());
    let Next::Handle(handled) = thread.next(&mut actions) else { panic!("no handler") };
    assert!(!handled.switches(thread.stack));
    let other = Alternate { sp: 0x1000, size: 0x10000, disabled: false, on: false };
    assert!(handled.switches(other));
    assert!(!handled.switches(Alternate { on: true, ..other }));
}

#[test]
fn the_frame_is_where_macos_puts_it() {
    // (kikizake の signal_stack と fault_frames の距離)
    let top = 0x7000_0001_0000;
    let other = layout(0, Some(top));
    assert_eq!((top - other.base, other.context - other.base, other.info - other.base, other.machine - other.base), (0x548, 0x490, 0x428, 0x20));
    for lower in 0..16u64 {
        let rsp = 0x7000_0000_0000 - lower;
        let below = layout(rsp, None);
        assert_eq!(rsp - below.base, (rsp.wrapping_sub(0x540 + 8) & 15) + 0x540);
        assert_eq!(rsp - below.context, 0xB8);
        assert_eq!(below.base - below.entry, 16);
    }
}

proptest! {
    #[test]
    fn a_mask_never_holds_kill_or_stop(old: u32, how in -1i32..6, set: u32) {
        match masked(blockable(old), Change { how, set }) {
            Ok(mask) => {
                prop_assert!((1..=3).contains(&how));
                prop_assert_eq!(mask & (1 << 8 | 1 << 16), 0);
            }
            Err(error) => prop_assert_eq!((error, (1..=3).contains(&how)), (INVALID, false)),
        }
    }

    #[test]
    fn a_signal_is_kept_or_dropped_by_its_action(number in 1i32..32, handler in 0u64..3, mask: u32, flags: u32, size in 0u64..0x20000, stack_flags in 0u32..6) {
        let Some(number) = Number::new(number) else { return Err(TestCaseError::fail("番号が無い")) };
        let mut actions = Actions::default();
        let changed = actions.change(i32::from(number.get()), Some(Action { handler, mask, flags }));
        prop_assert_eq!(changed.is_err(), number.fixed());
        let mut thread = Threaded::default();
        thread.post(&actions, number);
        let dropped = actions.action(number).handler == IGNORE || (actions.action(number).handler == DEFAULT && crate::signal::sent(i32::from(number.get())) == Sent::Dropped);
        prop_assert_eq!(thread.pending, if dropped { 0 } else { number.bit() });
        thread.forget(&actions, number);
        prop_assert_eq!(thread.pending & number.bit() == 0, dropped);
        let changed = thread.stack.change(Offered { sp: 0x1000, size, flags: stack_flags });
        prop_assert_eq!(changed.is_ok(), stack_flags & !STACK_DISABLED == 0 && size >= SMALLEST_STACK);
        let handled = super::deliver::Handled { number, action: Action { handler, mask, flags }, before: 0 };
        prop_assert_eq!(handled.switches(thread.stack), flags & ON_STACK != 0 && !thread.stack.disabled);
    }

    #[test]
    fn the_frame_lies_below_without_overlap(rsp in 0x10_000u64..0x7FFF_FFFF_0000) {
        let at = layout(rsp, None);
        prop_assert!(at.context.wrapping_add(frame::CONTEXT_BYTES) <= rsp.wrapping_sub(128));
        prop_assert_eq!(at.info.wrapping_add(frame::INFO_BYTES), at.context);
        prop_assert_eq!(at.machine.wrapping_add(frame::MACHINE_BYTES), at.info);
        prop_assert!(at.base.wrapping_add(16) <= at.machine);
        prop_assert_eq!(at.base % 16, 8);
        prop_assert!(at.entry % 16 == 8);
    }

    #[test]
    fn what_is_put_is_read_back(general: [u64; 16], rip: u64, flags: u64, float_byte: u8, on_stack: bool, mask: u32, size: u64, stack_flags: u32) {
        let registers = Registers { general, rip, flags };
        let interrupted = Interrupted { registers, float: [float_byte; 512], trap: Trapped::default() };
        let saved = Saved { on_stack, mask, stack_size: size, stack_flags };
        let context = frame::context(layout(0x10_0000, None), saved);
        let machine = frame::machine(&interrupted);
        prop_assert_eq!(frame::restored(&context, &machine), (registers, [float_byte; 512], saved));
    }

    #[test]
    fn a_signal_is_added_to_a_set_as_macos_did(set: u32, signo: i32) {
        let bit = if (1..=32).contains(&signo) { 1u32.wrapping_shl(signo.cast_unsigned().wrapping_sub(1)) } else { 0 };
        prop_assert_eq!(super::added(set, signo), if signo.cast_unsigned() > 32 { Err(INVALID) } else { Ok(set | bit) });
    }
}

proptest! {
    #[test]
    fn executing_resets_caught_signals(handlers in prop::collection::vec(0u64..3, 31), defaults: u32) {
        let mut actions = Actions::default();
        for (number, handler) in (1..=31).zip(&handlers) {
            if Number::new(number).is_some_and(|number| !number.fixed()) {
                actions.change(number, Some(Action { handler: *handler, mask: 3, flags: RESTART })).unwrap();
            }
        }
        let after = actions.executed(defaults);
        for number in (1..=31).filter_map(Number::new) {
            let kept = actions.action(number).handler == IGNORE && defaults & number.bit() == 0;
            let handler = if kept { IGNORE } else { DEFAULT };
            prop_assert_eq!(after.action(number), Action { handler, mask: 0, flags: 0 });
        }
    }
}
