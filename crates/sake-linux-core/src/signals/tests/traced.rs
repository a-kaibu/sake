//! 追われているスレッドのシグナルの性質。


use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_joined_stop_comes_first(number in 1_u32..=64, blocked: bool, killed: bool) {
        let (mut process, mut signals) = (ProcessSignals::default(), Signals::default());
        let Some(signal) = Signal::numbered(number) else { return Ok(()) };
        if blocked {
            signals.block(Change::Block, signal.bit());
        }
        signals.trace(true);
        let _sent = signals.post(&mut process, signal, Cause::Kernel, Queue::Thread);
        if killed {
            let _sent = signals.post(&mut process, Signal::KILL, Cause::Kernel, Queue::Thread);
        }
        signals.join_stop(Signal::STOP);
        prop_assert!(signals.interrupting(&process).is_some());
        let due = signals.due(&mut process);
        let joined = matches!(due, Some(Due::Traps(Signal::STOP)));
        prop_assert_eq!(joined, !killed && signal != Signal::KILL);
        signals.join_stop(Signal::STOP);
        signals.trace(false);
        let due = signals.due(&mut process);
        let left = matches!(due, Some(Due::Traps(_)));
        prop_assert!(!left);
    }

    #[test]
    fn traced_signals_are_reported(number in 1_u32..=64, blocked: bool) {
        let signal = Signal::numbered(number).filter(|signal| *signal != Signal::KILL && *signal != Signal::STOP).unwrap_or(Signal::CHILD);
        let mut process = ProcessSignals::default();
        let mut signals = Signals::default();
        signals.trace(true);
        prop_assert!(signals.traced());
        if blocked {
            signals.block(Change::Block, signal.bit());
        }
        // (追われていれば、捨てる動作や終わらせる動作でも残る)
        prop_assert_eq!(signals.send(&mut process, signal, Cause::Kernel, Queue::Thread), Sent::Passed);
        prop_assert_eq!(signals.take_stop(&mut process), None);
        prop_assert_eq!(signals.interrupting(&process).is_some(), !blocked);
        prop_assert_eq!(signals.due(&mut process), (!blocked).then_some(Due::Reports(signal, Cause::Kernel)));
        let wanted = match signal.default_action() {
            _ if blocked || signal.default_action() == DefaultAction::Ignored => None,
            DefaultAction::Stops => Some(Due::Stops(signal)),
            DefaultAction::Ends | DefaultAction::Ignored => Some(Due::Ends(signal)),
        };
        prop_assert_eq!(signals.inject(&mut process, signal, Cause::Kernel), wanted);
        prop_assert!(!signals.killed(&process));
        prop_assert!(!Signals::restarts(&process, signal));
        prop_assert_eq!(signals.post(&mut process, Signal::KILL, Cause::Kernel, Queue::Process), Sent::Passed);
        prop_assert!(signals.killed(&process));
        prop_assert_eq!(signals.due(&mut process), Some(Due::Ends(Signal::KILL)));
    }
}
