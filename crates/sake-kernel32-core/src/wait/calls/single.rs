//! 一つの対象の待ちと、時間だけの待ち。

use kome::{Kernel, ProcessId, Refusal, SignalOp, WaitMode};
use sake_save::Save;
use sake_winapi::args::{Bool32, Handle, Millis};
use sake_winapi::error::{WAIT_IO_COMPLETION, WAIT_OBJECT_0, WAIT_TIMEOUT, WinError};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::wait::{Signals, Wait, Woken};
use sake_winapi::word::{FALSE, TRUE};

use super::{Clock, Waiter, refused, taken};
use crate::handles::Object;
use crate::cases::Kernel32Case;
use crate::sync::MutexKey;
use crate::wait::handles::{Signalable, Waitable, broken, unwaitable};
use crate::wait::mutex::{Gave, Refused};

const CURRENT_PROCESS: Handle = Handle(0xFFFF_FFFF);
const CURRENT_THREAD: Handle = Handle(0xFFFF_FFFE);

/// 一つの待ちの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum One {
    /// 合図を取るだけ。
    Signal,
    /// 合図を取れば持ち主になる mutex。
    Mutex(MutexKey),
    /// 自分が持っている mutex。積まれた手続きを呼ばなければ、重ねて持つ。
    Mine(MutexKey),
}

/// 一つの待ちの一手。
type Waited = Result<Step<Wait, One>, Halt>;

impl Waiter<'_> {
    /// 待てるハンドル `handle` の中身。待てなければ最後のエラー。
    fn aim(&self, handle: Handle) -> Result<Result<Waitable, WinError>, Halt> {
        match self.lookup.one(handle)? {
            Waitable::Refused(case) => Err(Halt::Refused(case.into())),
            Waitable::Failed(handle) => Ok(Err(unwaitable(handle))),
            waitable @ (Waitable::Object(_) | Waitable::Mutex(_) | Waitable::Ourselves) => Ok(Ok(waitable)),
        }
    }

    /// `target` を待ち始める。自分が持っている mutex は待たずに取れるので、積まれた手続きだけを確かめる。
    fn wait(&mut self, target: Waitable, millis: Millis, alertable: Bool32) -> Waited {
        let alertable = alertable.0 != 0;
        let (signals, next) = match target {
            Waitable::Object(signal) => (Signals::One(signal), One::Signal),
            Waitable::Ourselves => (Signals::None, One::Signal),
            Waitable::Mutex(key) if self.holds(key)? => {
                return if alertable { Ok(Step::Ask(self.clock.alone(Millis(0), true), One::Mine(key))) } else { self.again(key) };
            }
            Waitable::Mutex(key) => (Signals::One(self.mutex(key)?.signal()), One::Mutex(key)),
            Waitable::Refused(_) | Waitable::Failed(_) => return Err(broken("待てない対象を待ち始めた")),
        };
        Ok(Step::Ask(Wait { signals, mode: WaitMode::Any, deadline: self.clock.after(millis), alertable }, next))
    }

    /// 持っている mutex を重ねて持って答える。
    fn again(&mut self, key: MutexKey) -> Waited {
        self.hold_again(key)?;
        Ok(Step::Done(Answer::new(WAIT_OBJECT_0)))
    }

    /// 解けた待ちの答え。
    fn woken(mut self, next: One, woken: Woken) -> Waited {
        let value = match woken {
            Woken::Refused => return Ok(refused(WinError::NO_SYSTEM_RESOURCES)),
            Woken::Alerted => WAIT_IO_COMPLETION,
            Woken::TimedOut => match next {
                One::Mine(key) => return self.again(key),
                One::Signal | One::Mutex(_) => WAIT_TIMEOUT,
            },
            Woken::Signaled(_) | Woken::All => match next {
                One::Signal => WAIT_OBJECT_0,
                One::Mutex(key) | One::Mine(key) => taken(self.take(key)?),
            },
        };
        Ok(Step::Done(Answer::new(value)))
    }
}

/// `WaitForSingleObject(handle, milliseconds)`。
pub struct WaitForSingleObject;

impl Operation for WaitForSingleObject {
    type Args = (Handle, Millis);
    type State<'a> = Waiter<'a>;
    type Ask = Wait;
    type Next = One;

    /// # 契約
    /// - 後: 警告可能でない [`WaitForSingleObjectEx`] と同じ @test(sake::guests waittimer::the_default_host_matches_windows)
    fn start(state: Waiter<'_>, (handle, millis): (Handle, Millis)) -> Waited {
        WaitForSingleObjectEx::start(state, (handle, millis, Bool32(FALSE)))
    }

    fn resume(state: Waiter<'_>, next: One, woken: Woken) -> Waited {
        state.woken(next, woken)
    }
}

/// `WaitForSingleObjectEx(handle, milliseconds, alertable)`。
pub struct WaitForSingleObjectEx;

impl Operation for WaitForSingleObjectEx {
    type Args = (Handle, Millis, Bool32);
    type State<'a> = Waiter<'a>;
    type Ask = Wait;
    type Next = One;

    /// # 契約
    /// - 拒む: ファイルとコンソールとレジストリのキーなど、待ちを扱わないハンドル。2^32 回重ねて持つ mutex
    /// - 後: 済めば WAIT_OBJECT_0 か WAIT_ABANDONED か WAIT_TIMEOUT、待つ間に積まれた手続きを呼べば WAIT_IO_COMPLETION。自分のプロセスとスレッド (疑似ハンドルも) は期限まで待つ @test(sake::guests dupself::the_default_host_matches_windows) @test(sake::guests apcwait::the_default_host_matches_windows)。待てないハンドルは [`unwaitable`] のエラーで WAIT_FAILED @test(sake::guests waittimer::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
    fn start(mut state: Waiter<'_>, (handle, millis, alertable): (Handle, Millis, Bool32)) -> Waited {
        match state.aim(handle)? {
            Ok(target) => state.wait(target, millis, alertable),
            Err(error) => Ok(refused(error)),
        }
    }

    fn resume(state: Waiter<'_>, next: One, woken: Woken) -> Waited {
        state.woken(next, woken)
    }
}

/// 合図してから待つ関数の借りる状態。
pub struct Signaler<'a> {
    /// 待つ状態。
    pub waiter: Waiter<'a>,
    /// kome。
    pub kernel: &'a mut Kernel,
    /// 呼んだプロセス。
    pub process: ProcessId,
}

impl Signaler<'_> {
    /// イベントなら立て、セマフォなら一つ増やし、mutex なら一度放す。できなければ何も変えずに最後のエラーを返す。
    fn hand(&mut self, signaled: Signalable) -> Result<Result<(), WinError>, Halt> {
        let (signal, how) = match signaled {
            Signalable::Event(Ok(signal)) => (signal, SignalOp::Set(1)),
            Signalable::Semaphore(Ok(signal)) => (signal, SignalOp::Add(1)),
            Signalable::Event(Err(error)) | Signalable::Semaphore(Err(error)) => return Ok(Err(error)),
            Signalable::Other => return Ok(Err(WinError::INVALID_HANDLE)),
            Signalable::Mutex(key) => {
                let me = self.waiter.me()?;
                let mutex = self.waiter.mutex(key)?;
                match mutex.release(me) {
                    Ok(Gave::Held) => return Ok(Ok(())),
                    Ok(Gave::Freed) => (mutex.signal(), SignalOp::Add(1)),
                    Err(Refused::NotOwner) => return Ok(Err(WinError::NOT_OWNER)),
                    Err(Refused::NoCount) => return Err(broken("mutex を持った回数")),
                }
            }
        };
        match self.kernel.signal(self.process, signal, how) {
            Ok(_) => Ok(Ok(())),
            Err(kome::Error::Refused(Refusal::SignalOverflow)) => Ok(Err(WinError::TOO_MANY_POSTS)),
            Err(error) => Err(error.into()),
        }
    }
}

/// `ReleaseMutex(hMutex)`: mutex を一度放す。mutex でないハンドルは ERROR_INVALID_HANDLE、持っていなければ ERROR_NOT_OWNER で FALSE。
///
/// # 契約
/// - 拒む: 疑似ハンドル
/// - 後: 上の通り。最後に放せば合図を 1 にする @test(every_sequence_of_waits_follows_the_rule) @test(sake::guests mutex::the_default_host_matches_windows)
///
/// # Errors
/// 扱わないハンドルと、kome の合図の失敗。
pub fn release_mutex(mut state: Signaler<'_>, (handle,): (Handle,)) -> Result<Answer, Halt> {
    if handle == CURRENT_PROCESS || handle == CURRENT_THREAD {
        return Err(Halt::Refused(Kernel32Case::PseudoHandle.into()));
    }
    let Some(Object::Mutex(mutex)) = state.waiter.lookup.handles.get(handle) else { return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)) };
    Ok(match state.hand(Signalable::Mutex(mutex.key))? {
        Ok(()) => Answer::new(TRUE),
        Err(error) => Answer::fail(error, FALSE),
    })
}

/// `SignalObjectAndWait(合図するもの, 待つもの, ミリ秒, 警告可能)`。
///
/// Windows 実機 (guest/signalwait.golden) で測った規則:
/// - 誤りは、合図するハンドルが無い (6)、待つハンドルが待てない (無ければ 6、権利が無ければ 5)、合図できない (種類が違えば 6、権利が無ければ 5、
///   セマフォが最大なら 298、持っていない mutex は 288) の順に確かめる。誤りがあれば合図も待ちもしない。
/// - 合図した後で待つので、警告可能で積まれた手続きがあって待たずに戻っても、合図は立っている。
pub struct SignalObjectAndWait;

impl Operation for SignalObjectAndWait {
    type Args = (Handle, Handle, Millis, Bool32);
    type State<'a> = Signaler<'a>;
    type Ask = Wait;
    type Next = One;

    /// # 契約
    /// - 拒む: [`WaitForSingleObjectEx`] の拒むもの
    /// - 後: 合図してから、[`WaitForSingleObjectEx`] と同じに待つ @test(sake::guests signalwait::the_default_host_matches_windows)
    fn start(mut state: Signaler<'_>, (signal, wait, millis, alertable): (Handle, Handle, Millis, Bool32)) -> Waited {
        let Some(signaled) = state.waiter.lookup.signaled(signal) else { return Ok(refused(WinError::INVALID_HANDLE)) };
        let target = match state.waiter.aim(wait)? {
            Ok(target) => target,
            Err(error) => return Ok(refused(error)),
        };
        match state.hand(signaled)? {
            Ok(()) => state.waiter.wait(target, millis, alertable),
            Err(error) => Ok(refused(error)),
        }
    }

    fn resume(state: Signaler<'_>, next: One, woken: Woken) -> Waited {
        state.waiter.woken(next, woken)
    }
}

/// `SleepEx(milliseconds, alertable)`。
pub struct SleepEx;

impl Operation for SleepEx {
    type Args = (Millis, Bool32);
    type State<'a> = Clock<'a>;
    type Ask = Wait;
    type Next = ();

    /// # 契約
    /// - 後: 期限まで待って 0。0 なら直ぐに 0、INFINITE なら戻らない。待ちを始められなければ直ぐに 0 @test(sake::guests sleepex::the_default_host_matches_windows)。警告可能で積まれた手続きを呼べば WAIT_IO_COMPLETION @test(sake::guests apcwait::the_default_host_matches_windows)
    fn start(clock: Clock<'_>, (millis, alertable): (Millis, Bool32)) -> Result<Step<Wait, ()>, Halt> {
        Ok(Step::Ask(clock.alone(millis, alertable.0 != 0), ()))
    }

    fn resume(_: Clock<'_>, (): (), woken: Woken) -> Result<Step<Wait, ()>, Halt> {
        Ok(Step::Done(Answer::new(match woken {
            Woken::Alerted => WAIT_IO_COMPLETION,
            Woken::Signaled(_) | Woken::All | Woken::TimedOut | Woken::Refused => 0,
        })))
    }
}

/// `Sleep(milliseconds)`。
pub struct Sleep;

impl Operation for Sleep {
    type Args = (Millis,);
    type State<'a> = Clock<'a>;
    type Ask = Wait;
    type Next = ();

    /// # 契約
    /// - 後: 警告可能でない [`SleepEx`] と同じ待ち (戻る値は無い) @test(sake::guests sleepgrid::the_default_host_matches_windows)
    fn start(clock: Clock<'_>, (millis,): (Millis,)) -> Result<Step<Wait, ()>, Halt> {
        SleepEx::start(clock, (millis, Bool32(FALSE)))
    }

    fn resume(clock: Clock<'_>, (): (), woken: Woken) -> Result<Step<Wait, ()>, Halt> {
        SleepEx::resume(clock, (), woken)
    }
}
