//! シグナルの判断の性質: どんな順に送り、止め、動作を替えて、配っても保たれること。

use crate::pidns::Shown;
use crate::userns::Global;
use proptest::prelude::*;

use super::*;

mod traced;

/// シグナルの設定への操作一つ。
#[derive(Clone, Copy, Debug)]
enum Operation {
    Post(Signal, Queue),
    Send(Signal, Queue),
    Block(Change, u64),
    Act(Signal, u64, u64),
    Due,
    Suspend(u64),
    Unsuspend,
}

/// 性質が効くように、特別なシグナル (命令の失敗・子・止める・続ける・実時間) に寄せて選ぶ。
fn signal() -> impl Strategy<Value = Signal> {
    prop_oneof![prop::sample::select(vec![4_u32, 9, 10, 11, 15, 17, 18, 19, 20, 31, 32, 35, 64]), 1_u32..=64].prop_filter_map("番号は 1 から 64", Signal::numbered)
}

fn queue() -> impl Strategy<Value = Queue> {
    prop_oneof![Just(Queue::Thread), Just(Queue::Process)]
}

/// シグナルの並び。少しのシグナルのビットを立てたものと、任意のもの。
fn set() -> impl Strategy<Value = u64> {
    prop_oneof![prop::collection::vec(signal(), 0..5).prop_map(|signals| signals.into_iter().fold(0, |set, signal| set | signal.bit())), any::<u64>()]
}

fn operation() -> impl Strategy<Value = Operation> {
    let handler = prop_oneof![Just(DEFAULT), Just(IGNORE), Just(0x1000_u64)];
    let flags = prop_oneof![Just(0), Just(RESTARTS), Just(NOT_DEFERRED), Just(ONCE)];
    let change = prop_oneof![Just(Change::Block), Just(Change::Unblock), Just(Change::Replace)];
    prop_oneof![
        4 => (signal(), queue()).prop_map(|(signal, queue)| Operation::Post(signal, queue)),
        1 => (signal(), queue()).prop_map(|(signal, queue)| Operation::Send(signal, queue)),
        2 => (change, set()).prop_map(|(change, set)| Operation::Block(change, set)),
        2 => (signal(), handler, flags).prop_map(|(signal, handler, flags)| Operation::Act(signal, handler, flags)),
        2 => Just(Operation::Due),
        1 => set().prop_map(Operation::Suspend),
        1 => Just(Operation::Unsuspend),
    ]
}

const CAUSE: Cause = Cause::Sent { process: Shown::initial(2), user: Global::new(3) };

/// 列ごとの、残っているシグナル。
fn waiting(process: &ProcessSignals, signals: &Signals) -> Vec<(Queue, Signal)> {
    let thread = signals.pending.iter().map(|waiting| (Queue::Thread, waiting.signal));
    thread.chain(process.pending.iter().map(|waiting| (Queue::Process, waiting.signal))).collect()
}

fn apply(handlers: &mut ProcessSignals, signals: &mut Signals, operation: Operation) {
    match operation {
        Operation::Post(signal, queue) => {
            signals.post(handlers, signal, CAUSE, queue);
        }
        Operation::Send(signal, queue) => {
            signals.send(handlers, signal, CAUSE, queue);
        }
        Operation::Block(change, set) => signals.block(change, set),
        Operation::Act(signal, handler, flags) => {
            let new = Action { handler, flags, restorer: 0, mask: 0 };
            // (SIGKILL と SIGSTOP は替えられない)
            let replaced = handlers.action(signal.number().into(), Some(new));
            assert_eq!(replaced.is_err(), KERNEL_ONLY & signal.bit() != 0);
            if let Ok(Replaced { ignored: Some(ignored), .. }) = replaced {
                signals.discard(handlers, ignored);
            }
        }
        Operation::Due => {
            signals.due(handlers);
        }
        Operation::Suspend(set) => signals.suspend(set),
        Operation::Unsuspend => signals.unsuspend(),
    }
}

/// 配るシグナルと、その番号。
fn delivered(due: Due) -> Signal {
    match due {
        Due::Ends(signal) | Due::Catch(signal, _) | Due::Stops(signal) | Due::Reports(signal, _) | Due::Traps(signal) => signal,
    }
}

proptest! {
    #[test]
    fn what_holds_after_any_operations(operations in prop::collection::vec(operation(), 0..60)) {
        let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
        for operation in operations {
            apply(&mut handlers, &mut signals, operation);
            prop_assert_eq!(signals.blocked() & KERNEL_ONLY, 0);
            prop_assert_eq!(signals.pending(&handlers) & !signals.blocked(), 0);
            let held = waiting(&handlers, &signals);
            for (index, (queue, signal)) in held.iter().enumerate() {
                let again = held.iter().skip(index.saturating_add(1)).any(|other| *other == (*queue, *signal));
                prop_assert!(*signal >= Signal::REALTIME || !again, "実時間でないシグナルは列に一つ");
            }
            let has = |wanted: u64| held.iter().any(|(_, signal)| signal.bit() & wanted != 0);
            prop_assert!(!(has(STOPPING) && has(Signal::CONTINUE.bit())), "止めるシグナルと続けるシグナルは一緒に残らない");
        }
        // 配るシグナルは、止めても捨ててもいないもので、動作に合う。
        let (mut next, mut after) = (signals.clone(), handlers.clone());
        let interrupting = signals.interrupting(&handlers);
        let due = next.due(&mut after);
        prop_assert_eq!(interrupting.is_some(), due.is_some());
        if let Some(due) = due {
            let signal = delivered(due);
            let handler = handlers.disposition(signal).handler;
            prop_assert_eq!(signals.blocked() & signal.bit(), 0);
            prop_assert!(!handlers.ignores(signal));
            match due {
                Due::Ends(_) => prop_assert!(handler == DEFAULT && signal.default_action() == DefaultAction::Ends),
                Due::Stops(_) => prop_assert!(handler == DEFAULT && signal.default_action() == DefaultAction::Stops),
                Due::Catch(..) => prop_assert!(handler != DEFAULT && handler != IGNORE),
                Due::Reports(..) => prop_assert!(signals.traced()),
                Due::Traps(_) => prop_assert!(signals.traced()),
            }
        }
        prop_assert!(waiting(&handlers.forked(), &signals.forked()).is_empty());
    }

    #[test]
    fn cleared_handlers_keep_only_ignoring(operations in prop::collection::vec(operation(), 0..60)) {
        let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
        for operation in operations {
            apply(&mut handlers, &mut signals, operation);
        }
        let mut cleared = handlers.clone();
        cleared.reset();
        for number in 1..=64 {
            let signal = Signal::numbered(number).unwrap();
            let (before, after) = (handlers.disposition(signal), cleared.disposition(signal));
            prop_assert_eq!(after.handler, if before.handler == IGNORE { IGNORE } else { DEFAULT });
            prop_assert_eq!((after.flags, after.restorer, after.mask), (0, 0, 0));
        }
    }

    /// 実行するファイルが入れ替わると、無視の他の動作は残らず、スレッドの別のスタックも無くなる。捨てたシグナルは残らない。
    #[test]
    fn a_new_program_keeps_only_ignoring(operations in prop::collection::vec(operation(), 0..60), discarded in signal()) {
        let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
        for operation in operations {
            apply(&mut handlers, &mut signals, operation);
        }
        let (mut replaced, mut thread) = (handlers.clone(), signals.clone());
        replaced.execute();
        thread.execute();
        thread.discard(&mut replaced, discarded);
        for number in 1..=64 {
            let signal = Signal::numbered(number).unwrap();
            prop_assert_eq!(replaced.disposition(signal).handler, if handlers.disposition(signal).handler == IGNORE { IGNORE } else { DEFAULT });
        }
        prop_assert_eq!(thread.blocked(), signals.blocked());
        prop_assert_eq!((thread.stack.start, thread.stack.size), (0, 0));
        prop_assert!(waiting(&replaced, &thread).iter().all(|(_, signal)| *signal != discarded));
    }

    /// 全てを止めて送り、止めるのをやめると、列ごと・命令の失敗が先・番号の順に、送ったものを配る。
    #[test]
    fn held_signals_are_delivered_in_order(sent in prop::collection::vec((signal(), queue()), 0..40)) {
        let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
        for number in (1..=64).filter(|number| Signal::numbered(*number).is_some_and(|signal| KERNEL_ONLY & signal.bit() == 0) && !(19..=22).contains(number)) {
            assert_eq!(handlers.action(number, Some(Action { handler: 0x1000, ..Action::default() })).map(|replaced| replaced.ignored), Ok(None));
        }
        signals.block(Change::Replace, u64::MAX);
        let held: Vec<(Signal, Queue)> = sent.into_iter().filter(|(signal, _)| KERNEL_ONLY & signal.bit() == 0 && STOPPING & signal.bit() == 0).collect();
        for &(signal, queue) in &held {
            signals.post(&mut handlers, signal, CAUSE, queue);
        }
        let mut expected: Vec<(Queue, bool, Signal)> = held.iter().map(|&(signal, queue)| (queue, SYNCHRONOUS & signal.bit() == 0, signal)).collect();
        expected.sort_unstable();
        expected.dedup_by(|a, b| a == b && a.2 < Signal::REALTIME);
        signals.block(Change::Replace, 0);
        let got: Vec<Signal> = std::iter::from_fn(|| signals.due(&mut handlers)).map(delivered).collect();
        prop_assert_eq!(got, expected.into_iter().map(|(.., signal)| signal).collect::<Vec<_>>());
    }
}

#[test]
fn a_full_real_time_queue_keeps_one_of_each() {
    let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
    let [first, other] = [Signal::numbered(40).unwrap(), Signal::numbered(41).unwrap()];
    signals.block(Change::Block, first.bit() | other.bit());
    for _ in 0..PENDING_LIMIT {
        assert_eq!(signals.post(&mut handlers, first, CAUSE, Queue::Process), Sent::Passed);
    }
    assert_eq!(signals.post(&mut handlers, first, CAUSE, Queue::Process), Sent::Full);
    assert_eq!(signals.queued(&handlers), PENDING_LIMIT);
    assert_eq!(signals.post(&mut handlers, other, CAUSE, Queue::Thread), Sent::Full);
    assert_eq!(signals.queued(&handlers), PENDING_LIMIT + 1);
    assert_eq!(signals.post(&mut handlers, other, CAUSE, Queue::Thread), Sent::Full);
    assert_eq!(signals.queued(&handlers), PENDING_LIMIT + 1);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_masks_follow_the_actions(operations in prop::collection::vec(operation(), 0..40)) {
        let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
        for operation in operations {
            apply(&mut handlers, &mut signals, operation);
        }
        let [pending, blocked, ignored, caught] = signals.masks(&handlers);
        for number in 1..=64 {
            let signal = Signal::numbered(number).unwrap();
            let handler = handlers.disposition(signal).handler;
            prop_assert_eq!(ignored & signal.bit() != 0, handler == IGNORE);
            prop_assert_eq!(caught & signal.bit() != 0, handler != IGNORE && handler != DEFAULT);
            let waits = signals.pending.iter().any(|waiting| waiting.signal == signal);
            prop_assert_eq!(pending & signal.bit() != 0, waits);
        }
        prop_assert_eq!(blocked, signals.blocked);
    }

    #[test]
    fn the_queues_are_told_apart(operations in prop::collection::vec(operation(), 0..40)) {
        let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
        for operation in operations {
            apply(&mut handlers, &mut signals, operation);
        }
        let held = waiting(&handlers, &signals);
        prop_assert_eq!(signals.queued(&handlers), held.len());
        prop_assert_eq!(signals.any_pending(&handlers), !held.is_empty());
        for number in 1..=64 {
            let signal = Signal::numbered(number).unwrap();
            prop_assert_eq!(handlers.queued() & signal.bit() != 0, held.contains(&(Queue::Process, signal)));
        }
    }

    #[test]
    fn a_new_thread_keeps_only_the_mask(mask in any::<u64>()) {
        let mut first = Signals::default();
        first.block(Change::Replace, mask);
        let second = first.spawned();
        prop_assert_eq!(second.blocked(), first.blocked());
        prop_assert!(!second.stack(0).enabled());
        prop_assert_eq!(second.private(), 0);
    }

    #[test]
    fn the_leader_takes_the_process_signals_it_does_not_block(blocked in any::<bool>()) {
        let mut process = ProcessSignals::default();
        let (mut leader, mut other) = (Signals::default(), Signals::default());
        if blocked {
            leader.block(Change::Replace, Signal::HANG_UP.bit());
        }
        other.post(&mut process, Signal::HANG_UP, Cause::Kernel, Queue::Process);
        other.defer(Some(&leader));
        prop_assert_eq!(other.interrupting(&process).is_some(), blocked);
        prop_assert_eq!(other.due(&mut process).is_some(), blocked);
        prop_assert_eq!(leader.due(&mut process).is_some(), !blocked);
    }
}

proptest! {
    #[test]
    fn an_alternate_stack_is_entered_only_from_outside(start in 0x1_0000_u64..0x1000_0000, size in prop_oneof![Just(0_u64), 2048_u64..65536], offset in 0_u64..0x2_0000, alternate: bool, disarm: bool) {
        let stack = AltStack { start, flags: if disarm { AUTO_DISARM } else { 0 }, size };
        let pointer = start.wrapping_sub(0x8000).wrapping_add(offset);
        let on_it = pointer > start && pointer.wrapping_sub(start) <= size && !disarm;
        prop_assert_eq!(stack.enters(alternate, pointer), alternate && size != 0 && !on_it);
    }
}

proptest! {
    #[test]
    fn awaited_signals_are_left_to_the_wait(set in set(), posted in prop::collection::vec((signal(), queue()), 0..6)) {
        let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
        signals.block(Change::Block, u64::MAX);
        for (signal, queue) in posted {
            signals.post(&mut handlers, signal, CAUSE, queue);
        }
        signals.block(Change::Replace, 0);
        signals.await_set(set);
        let awaited = signals.awaited();
        prop_assert_eq!(awaited, set & !KERNEL_ONLY);
        let mut left = signals.clone();
        let mut held = handlers.clone();
        while let Some(due) = left.due(&mut held) {
            let (Due::Ends(signal) | Due::Catch(signal, _) | Due::Reports(signal, _) | Due::Stops(signal) | Due::Traps(signal)) = due;
            prop_assert_eq!(awaited & signal.bit(), 0);
        }
        prop_assert_eq!(left.interrupting(&held), None);
        prop_assert_eq!(left.raised(&held) & !awaited, 0);
        signals.stop_awaiting();
        prop_assert_eq!(signals.awaited(), 0);
    }
}
