use crate::userns::Global;
use crate::pidns::Shown;
use proptest::prelude::*;

use super::*;
use crate::signals::{Action, ProcessSignals};

const DEFAULT: u64 = 0;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 順番は、`after` を境に回した並べ替え。
    #[test]
    fn the_turn_goes_around(numbers in prop::collection::btree_set(0_u32..40, 0..12), after in 0_u32..40) {
        let order = turns(numbers.iter().copied(), after);
        let mut model: Vec<u32> = numbers.iter().copied().collect();
        let split = model.partition_point(|number| *number <= after);
        model.rotate_left(split);
        prop_assert_eq!(order, model);
    }

    /// 終わった子のうち番号の一番小さいものを受け取る。
    #[test]
    fn reaping_takes_the_lowest_ended_child(children in prop::collection::vec((0_u32..20, any::<bool>()), 0..8), at_once in any::<bool>()) {
        let lowest = children.iter().filter(|(_, ended)| *ended).map(|(number, _)| *number).min();
        let expected = match lowest {
            Some(number) => Reap::Take(number),
            None if children.is_empty() => Reap::NoChild,
            None if at_once => Reap::Nothing,
            None => Reap::Wait,
        };
        prop_assert_eq!(reap(children.iter().copied(), at_once), expected);
    }

    /// 一番早い時刻まで待つ。入力を待つものがあれば入力も待つ。
    #[test]
    fn idling_waits_for_the_earliest(waits in prop::collection::vec((prop::option::of(0_u64..50), any::<bool>()), 0..6)) {
        let earliest = waits.iter().filter_map(|(until, _)| *until).min();
        let reads = waits.iter().any(|(_, input)| *input);
        let expected = if reads { Idle::Input(earliest) } else { earliest.map_or(Idle::Never, Idle::Until) };
        prop_assert_eq!(idle(waits.iter().copied()), expected);
    }

    /// 断るシグナルは、宛先を変えない。断らないものは、答えが 0 (一杯のスレッドだけ EAGAIN)。
    #[test]
    fn refused_signals_change_nothing(number in 1_u32..=64, handler in prop_oneof![Just(DEFAULT), Just(1_u64), Just(0x1000_u64)], suspended in any::<bool>(), directed in any::<bool>()) {
        let signal = Signal::numbered(number).unwrap();
        let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
        if handler != DEFAULT {
            // (SIGKILL と SIGSTOP の動作は変えられない)
            prop_assert_eq!(handlers.action(number, Some(Action { handler, flags: 0, restorer: 0, mask: 0 })).is_err(), number == 9 || number == 19);
        }
        let before = (handlers.clone(), signals.clone());
        let queue = if directed { Queue::Thread } else { Queue::Process };
        let answer = post(&mut handlers, &mut signals, suspended, signal, Cause::Sent { process: Shown::initial(2), user: Global::new(3) }, queue);
        let action = signal.default_action();
        let by_default = handlers.defaults(signal);
        if by_default && suspended && action == DefaultAction::Ends {
            prop_assert_eq!(answer, Err(Refused::KillWaiter));
            prop_assert_eq!((&handlers, &signals), (&before.0, &before.1));
        } else {
            prop_assert_eq!(answer, Ok(0));
        }
    }

    /// 終わり方の語と SIGCHLD の値は、終了コードとシグナルを取り違えない。
    #[test]
    fn exits_are_told_apart(code in any::<u8>(), number in 1_u32..=64) {
        let signal = Signal::numbered(number).unwrap();
        prop_assert_eq!(Exit::Code(code).word(), u32::from(code) * 256);
        prop_assert_eq!(Exit::Signal(signal).word(), number);
        prop_assert_eq!(Exit::Code(code).child(), (1, u32::from(code)));
        prop_assert_eq!(Exit::Signal(signal).child(), (2, number));
    }
}

/// スレッドを指す実時間シグナルは、一杯なら EAGAIN。
#[test]
fn a_full_thread_queue_is_told() {
    let number = 40;
    let signal = Signal::numbered(number).unwrap();
    let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
    assert!(handlers.action(number, Some(Action { handler: 0x1000, flags: 0, restorer: 0, mask: 0 })).is_ok_and(|replaced| replaced.ignored.is_none()));
    signals.block(crate::signals::Change::Block, u64::MAX);
    let mut answers = Vec::new();
    for _ in 0..=crate::signals::PENDING_LIMIT {
        answers.push(post(&mut handlers, &mut signals, false, signal, Cause::Sent { process: Shown::initial(2), user: Global::new(3) }, Queue::Thread));
    }
    assert_eq!(answers.first(), Some(&Ok(0)));
    assert_eq!(answers.last(), Some(&Ok(u64::from(Errno::Again.number()).wrapping_neg())));
}
