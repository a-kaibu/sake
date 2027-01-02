//! タイマーの鳴ることと、そのシグナルを配ること。

use sake_linux_core::limits::Overrun;
use sake_linux_core::schedule;
use sake_linux_core::signal::Signal;
use sake_linux_core::signals::{Cause, Queue, Signals};

use crate::end::{End, state};
use crate::thread::ProcessState;

/// スレッド `thread` の順番に、時刻の来たタイマーを鳴らしてシグナルを残す。残せば真。
///
/// # 契約
/// - 拒む: 残せなければ、内部の食い違い
/// - 後: 鳴ったタイマーのシグナルは、残っているか、捨てる動作で捨てた @test(timers_ring_like_linux) @test(processes_behave_like_linux)
pub(crate) fn ring(process: &mut ProcessState, signals: &mut Signals, suspended: bool, (thread, now): (u32, u64)) -> Result<bool, End> {
    let ProcessState { handlers, timer, .. } = process;
    let mut left = false;
    if timer.interval.ring(now) {
        schedule::post(handlers, signals, suspended, Signal::ALARM, Cause::Kernel, Queue::Process).map_err(|_| state("SIGALRM を残せない"))?;
        left = true;
    }
    signals.retain_timers(handlers, |stamp| timer.posix.current(stamp));
    for firing in timer.posix.ring(now, thread) {
        // (鳴って配っていないタイマーは、残っていなければもう一度残す。無視していたものを受けることにした後など)
        if signals.holds_timer(handlers, firing.stamp.id) {
            continue;
        }
        let cause = Cause::Timer { stamp: firing.stamp, value: firing.value, overrun: 0 };
        let queue = if firing.thread.is_some() { Queue::Thread } else { Queue::Process };
        schedule::post(handlers, signals, suspended, firing.signal, cause, queue).map_err(|_| state("タイマーのシグナルを残せない"))?;
        if signals.holds_timer(handlers, firing.stamp.id) {
            left = true;
        } else {
            timer.posix.ignored(firing.stamp.id);
        }
    }
    Ok(left)
}

/// 使った CPU の時間が上限を超えていれば、SIGXCPU を残す。上げられる上限も超えていれば、終わらせるシグナル。
///
/// # 契約
/// - 拒む: 残せなければ、内部の食い違い
/// - 後: 今の上限を超えるたびに SIGXCPU を一つ残して今の上限を 1 秒上げ、上げられる上限を超えれば SIGKILL @test(cpu_time_is_limited_like_linux)
pub(super) fn overran(process: &mut ProcessState, signals: &mut Signals) -> Result<Option<Signal>, End> {
    match process.limits.charge(process.account.own.time) {
        None => Ok(None),
        Some(Overrun::Kill) => Ok(Some(Signal::KILL)),
        Some(Overrun::Warn) => {
            schedule::post(&mut process.handlers, signals, false, Signal::CPU_TIME_LIMIT, Cause::Kernel, Queue::Process).map_err(|_| state("SIGXCPU を残せない"))?;
            Ok(None)
        }
    }
}

/// 配るシグナルの原因。タイマーのものは、ここで過ぎた回数を数えて掛け直す。古いシグナルなら `None`。
pub(crate) fn delivered(process: &mut ProcessState, cause: Cause, now: u64) -> Option<Cause> {
    match cause {
        Cause::Timer { stamp, value, .. } => process.timer.posix.deliver(stamp, now).map(|overrun| Cause::Timer { stamp, value, overrun }),
        Cause::Sent { .. } | Cause::Directed { .. } | Cause::Kernel | Cause::Trapped { .. } | Cause::Child { .. } | Cause::Fault { .. } | Cause::Syscall { .. } | Cause::Rewritten { .. } | Cause::Ready { .. } => Some(cause),
    }
}
