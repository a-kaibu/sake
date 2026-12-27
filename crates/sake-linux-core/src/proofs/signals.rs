//! シグナルの証明。

use super::*;

/// 終わらせることも止めることもできる番号の、任意のシグナル。
pub(super) fn signal() -> (u32, Signal) {
    let number: u32 = kani::any();
    let Some(signal) = Signal::numbered(number) else {
        kani::assume(false);
        unreachable!()
    };
    (number, signal)
}

/// 任意の動作。
pub(super) fn action() -> Action {
    Action { handler: kani::any(), flags: kani::any(), restorer: kani::any(), mask: kani::any() }
}

/// 任意のシグナルに任意の動作を頼み、任意の並びを止めた設定。
pub(super) struct Installed {
    number: u32,
    signal: Signal,
    new: Action,
    /// 動作を替えられたか。
    accepted: bool,
    handlers: ProcessSignals,
    signals: Signals,
}

pub(super) fn installed() -> Installed {
    let (number, signal) = signal();
    let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
    let (new, blocked): (Action, u64) = (action(), kani::any());
    let accepted = handlers.action(number, Some(new)).is_ok();
    signals.block(Change::Replace, blocked);
    Installed { number, signal, new, accepted, handlers, signals }
}

/// 任意の別のスタック。
pub(super) fn stack() -> AltStack {
    AltStack { start: kani::any(), flags: kani::any(), size: kani::any() }
}

/// どの別のスタックと番地でも、使うのは大きさがあるときで、その上にいるのは配るときに外す旗が無く、先頭より上で大きさ以内のときだけであること。
#[kani::proof]
pub(super) fn alternate_stack_bounds() {
    let (stack, pointer) = (stack(), kani::any::<u64>());
    assert_eq!(stack.enabled(), stack.size != 0);
    let above = pointer > stack.start && pointer - stack.start <= stack.size;
    assert_eq!(stack.holds(pointer), stack.flags >> 31 == 0 && above);
}

/// どの替え方でも、別のスタックの上では EPERM、知らない旗は EINVAL、小さ過ぎれば ENOMEM で、断ったときは何も変わらないこと。
#[kani::proof]
pub(super) fn alternate_stack_changes() {
    let mut signals = Signals::default();
    let (first, second) = (stack(), stack());
    let (pointer, smallest, seen): (u64, u64, u64) = (kani::any(), kani::any(), kani::any());
    let installed = signals.set_stack(first, Standing { pointer: 0, smallest: 0 }).is_ok();
    let running = installed && signals.stack(pointer).flags & 1 != 0;
    let before = signals.stack(seen);
    let mode = second.flags & 0x7FFF_FFFF;
    match signals.set_stack(second, Standing { pointer, smallest }) {
        Ok(()) => assert!(!running && matches!(mode, 0..=2)),
        Err(error) => {
            assert_eq!(signals.stack(seen), before);
            match error {
                Errno::NotPermitted => assert!(running),
                Errno::Invalid => assert!(!running && !matches!(mode, 0..=2)),
                Errno::NoMemory => assert!(!running && mode != 2 && second.size < smallest),
                _ => unreachable!(),
            }
        }
    }
}

/// どのシグナルと動作でも、命令の失敗をゲストの関数が処理するのは、関数があって止めていないときだけで、配ると渡す欄と旗が動作のとおりで、
/// 一度だけの動作は既定に戻り、枠を置くと動作の並びと (止めない旗が無ければ) 自身を止めること。
#[kani::proof]
#[kani::unwind(2)]
pub(super) fn delivering_a_signal() {
    let Installed { number, signal, accepted, mut handlers, mut signals, .. } = installed();
    assert_eq!(accepted, number != 9 && number != 19);
    let kept = handlers.action(number, None).unwrap().old;
    let handled = kept.handler > 1 && signals.blocked() & signal.bit() == 0;
    assert_eq!(signals.fate(&handlers, signal) == Fate::Handled, handled);
    let Some(caught) = signals.catch(&mut handlers, signal) else {
        assert!(!handled);
        return;
    };
    assert!(handled && u32::from(caught.number) == number && caught.handler == kept.handler);
    assert_eq!(caught.blocked, signals.blocked());
    assert_eq!(caught.restorer, (kept.flags & 0x0400_0000 != 0).then_some(kept.restorer));
    assert_eq!(caught.detailed, kept.flags & 4 != 0);
    assert_eq!(caught.alternate, kept.flags & 0x0800_0000 != 0);
    let after = handlers.action(number, None).unwrap().old.handler;
    assert_eq!(after, if kept.flags & 0x8000_0000 != 0 { 0 } else { kept.handler });
    let before = signals.blocked();
    signals.entered(&caught);
    let own = if kept.flags & 0x4000_0000 == 0 { signal.bit() } else { 0 };
    assert_eq!(signals.blocked(), before | (kept.mask | own) & !(1 << 8 | 1 << 18));
}

/// 枠を置けなかったシグナルは、どの番号でも既定の動作に戻ること。
#[kani::proof]
#[kani::unwind(2)]
pub(super) fn surrendering_a_signal() {
    let (number, signal) = signal();
    let (mut handlers, signals) = (ProcessSignals::default(), Signals::default());
    let installed = handlers.action(number, Some(action())).is_ok();
    handlers.surrender(signal);
    assert_eq!(handlers.action(number, None).map(|replaced| replaced.old.handler), Ok(0));
    assert!(installed || number == 9 || number == 19);
    assert_eq!(signals.fate(&handlers, signal), Fate::Ends);
}

/// SIGCHLD のどの動作でも、止まった知らせと終わった子を残すかが、動作の旗のとおりであること。
#[kani::proof]
#[kani::unwind(2)]
pub(super) fn child_notices() {
    let mut handlers = ProcessSignals::default();
    let new = action();
    assert!(handlers.action(17, Some(new)).is_ok());
    assert_eq!(handlers.hears_stops(), new.handler != 1 && new.flags & 1 == 0);
    assert_eq!(handlers.keeps_children(), new.handler != 1 && new.flags & 2 == 0);
}

/// 実行するファイルが入れ替わると、どの番号の動作も無視は無視のまま他は既定になり、止めているシグナルは変わらないこと。
#[kani::proof]
#[kani::unwind(65)]
pub(super) fn executing_clears_handlers() {
    let Installed { number, new, accepted, mut handlers, mut signals, .. } = installed();
    let kept = signals.blocked();
    handlers.execute();
    signals.execute();
    let handler = if accepted && new.handler == 1 { 1 } else { 0 };
    assert_eq!(handlers.action(number, None).map(|replaced| replaced.old), Ok(Action { handler, ..Action::default() }));
    assert_eq!(signals.blocked(), kept);
}

/// 残ったシグナル一つを先に取り出すのは、止めておらず、既定の動作が止めるもののときだけであること。
#[kani::proof]
#[kani::unwind(3)]
pub(super) fn taking_a_stop() {
    let (number, signal) = signal();
    let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
    let blocked: u64 = kani::any();
    signals.block(Change::Replace, blocked);
    let handled: bool = kani::any();
    let handler = if handled { 2 } else { 0 };
    let installed = handlers.action(number, Some(Action { handler, ..Action::default() })).is_ok();
    signals.post(&mut handlers, signal, Cause::Kernel, Queue::Process);
    let waits = signals.blocked() & signal.bit() != 0;
    let stops = matches!(number, 19..=22) && (!handled || !installed) && !waits;
    assert_eq!(signals.take_stop(&mut handlers), stops.then_some(signal));
}
