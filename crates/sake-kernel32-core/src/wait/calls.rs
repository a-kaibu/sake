//! 待つ関数の処理: WaitForSingleObject・WaitForSingleObjectEx・SignalObjectAndWait・Sleep・SleepEx・WaitForMultipleObjects・
//! WaitForMultipleObjectsEx。
//!
//! 警告可能な待ちは、ハンドルの誤りを確かめた後で、積まれた手続きがあれば対象を取らずに WAIT_IO_COMPLETION を返す (Windows 実機
//! guest/apcwait.golden)。手続きを呼ぶのは頼みを運ぶ側 ([`Wait`]) で、ここは解け方だけを見る。

pub mod many;
pub mod pool;
pub mod single;
#[cfg(test)]
mod tests;

use kome::{Deadline, Instant, ObjectId, ThreadId, WaitMode};
use sake_winapi::args::Millis;
use sake_winapi::error::{INFINITE, WAIT_ABANDONED, WAIT_FAILED, WAIT_OBJECT_0, WinError};
use sake_winapi::step::{Answer, Halt, Step};
use sake_winapi::wait::{Signals, Wait};

use super::handles::{Lookup, broken};
use super::mutex::{Mutex, Taken};
use crate::cases::Kernel32Case;
use crate::sync::{MutexKey, Mutexes};
use crate::ticks::Periods;

/// 時間を区切る待ちを数え始める時刻 = 呼んだ今。
///
/// kome の時刻はホストから読んだ所までしか進んでいない (命令を決まった数だけ実行するごとと、眠る前に読む) ので、
/// 期限の元にはできない。互換層は `Env::started` でホストの今を読んで作る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Started(pub Instant);

/// 今から `millis` ミリ秒の待ちの期限 (INFINITE なら無し)。0 は今 (待たずに確かめるだけ)、他は時計の割り込みで
/// 解ける ([`Periods::wake_after`]、Windows 実機: guest/sleepgrid.golden)。
///
/// # 契約
/// - 後: INFINITE なら `Deadline::Never`、0 なら今、他は今から `millis` ミリ秒の後の最初の時計の割り込み @test(sake::guests sleepgrid::the_default_host_matches_windows)
#[must_use]
pub fn deadline_after(periods: &Periods, Started(now): Started, millis: u32) -> Deadline {
    match millis {
        INFINITE => Deadline::Never,
        0 => Deadline::At(now),
        _ => Deadline::At(periods.wake_after(now, millis)),
    }
}

/// 時計。
#[derive(Clone, Copy)]
pub struct Clock<'a> {
    /// 時計の割り込みの間隔。
    pub periods: &'a Periods,
    /// 今の時刻。
    pub now: Started,
}

impl Clock<'_> {
    /// `millis` の待ちの期限。
    fn after(&self, millis: Millis) -> Deadline {
        deadline_after(self.periods, self.now, millis.0)
    }

    /// `millis` の期限だけの待ち。
    fn alone(&self, millis: Millis, alertable: bool) -> Wait {
        Wait { signals: Signals::None, mode: WaitMode::Any, deadline: self.after(millis), alertable }
    }
}

/// 待つ関数の借りる状態。
pub struct Waiter<'a> {
    /// ハンドル。
    pub lookup: Lookup<'a>,
    /// mutex。
    pub mutexes: &'a mut Mutexes,
    /// 時計。
    pub clock: Clock<'a>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

impl Waiter<'_> {
    /// 呼んだスレッドの番号。
    fn me(&self) -> Result<u32, Halt> {
        self.lookup.outside.number_of(self.thread).ok_or(broken("待つスレッドの番号が無い"))
    }

    /// `key` の mutex。
    fn mutex(&mut self, key: MutexKey) -> Result<&mut Mutex<ObjectId>, Halt> {
        self.mutexes.get_mut(key).ok_or(broken("mutex のハンドルに状態が無い"))
    }

    /// 呼んだスレッドが `key` の mutex を持っているか (持っていれば待たずに重ねて持てる)。
    fn holds(&self, key: MutexKey) -> Result<bool, Halt> {
        let me = self.me()?;
        self.mutexes.get(key).map(|mutex| mutex.held_by(me)).ok_or(broken("mutex のハンドルに状態が無い"))
    }

    /// 持っている `key` の mutex をもう一度持つ。
    fn hold_again(&mut self, key: MutexKey) -> Result<(), Halt> {
        self.mutex(key)?.hold_again().ok_or(Halt::Refused(Kernel32Case::MutexRecursionOverflow.into()))
    }

    /// 合図を取った `key` の mutex の持ち主になる。
    fn take(&mut self, key: MutexKey) -> Result<Taken, Halt> {
        let me = self.me()?;
        Ok(self.mutex(key)?.take(me))
    }
}

/// 一手も頼まずに断る。
const fn refused<A, N>(error: WinError) -> Step<A, N> {
    Step::Done(Answer::fail(error, WAIT_FAILED))
}

/// 持ち主になったスレッドの、一つだけの待ちの値。
const fn taken(taken: Taken) -> u32 {
    match taken {
        Taken::Released => WAIT_OBJECT_0,
        Taken::Abandoned => WAIT_ABANDONED,
    }
}
