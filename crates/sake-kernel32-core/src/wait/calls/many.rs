//! 複数の対象の待ち (WaitForMultipleObjects・WaitForMultipleObjectsEx)。
//!
//! Windows 実機 (guest/waitmany.golden) で測った規則:
//! - 数は 1 から 64。0 と 65 は、待ち方に依らず ERROR_INVALID_PARAMETER で WAIT_FAILED (count.*)。
//! - ハンドルは前から順に確かめ、最初の待てないハンドルの誤りで WAIT_FAILED (シグナルの対象が前にあっても、closed.any・null.any)。
//! - 「どれか」は、シグナルの最も前の対象の位置を返し、その対象だけを取る (any.both)。同じ対象は二度あってもよい (twice.any)。
//! - 「全て」は、全てが同時にシグナルのときだけ全てを取る。揃わなければどれも取らない (all.one.0)。同じ対象が二度あれば
//!   ERROR_INVALID_PARAMETER (twice.all)。
//! - mutex は自分が持っていればシグナルで、取るたびに持った数が増える。捨てられた mutex を取れば、「どれか」は
//!   WAIT_ABANDONED + 位置 (abandoned.any)、「全て」は WAIT_ABANDONED (abandoned.all)。
//! - 済んだ待ちと期限切れは最後のエラーを変えない。

use kome::{ObjectId, WaitMode};
use sake_save::Save;
use sake_winapi::args::{Bool32, Handle, Millis, Number};
use sake_winapi::error::{WAIT_ABANDONED, WAIT_IO_COMPLETION, WAIT_OBJECT_0, WAIT_TIMEOUT, WinError};
use sake_winapi::guest::{Guest, OrFault as _};
use sake_winapi::portable::HandlesIn;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::wait::{Signals, Wait, Woken};
use sake_winapi::word::FALSE;

use super::{Waiter, refused};
use crate::cases::Kernel32Case;
use crate::counts::Cells;
use crate::sync::MutexKey;
use crate::wait::handles::{Waitable, broken, unwaitable};
use crate::wait::many::{self, Any, Mine, countable, every, placed, repeated};
use crate::wait::mutex::Taken;

/// kome の合図で待つ一つの対象。
type Target = many::Target<ObjectId, MutexKey>;

/// 合図を見る対象と、自分が持っている mutex。
type Waiting = many::Wait<ObjectId, MutexKey>;

/// 複数の待ちの続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Many {
    /// 「どれか」。合図が無ければ、自分が持っている mutex を取る。
    #[save(1)]
    Any(#[save(1)] Waiting, #[save(2)] Option<Mine<MutexKey>>),
    /// 「全て」。
    #[save(2)]
    All(#[save(1)] Waiting),
}

/// 複数の待ちの一手。
type Waited = Result<Step<Wait, Many>, Halt>;

/// 複数の対象を待つ関数の借りる状態。
pub struct Gatherer<'a> {
    /// 待つ状態。
    pub waiter: Waiter<'a>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl Gatherer<'_> {
    /// `at` の `count` 個のハンドル。
    fn handles(&mut self, count: Number, at: HandlesIn) -> Result<Vec<u32>, Halt> {
        let len = Cells { count: usize::try_from(count.0).map_err(|_| broken("対象の数"))?, width: at.stride() }.bytes();
        let mut bytes = vec![0; len];
        match self.guest.read_into(at.at(), &mut bytes).or_fault()? {
            Ok(()) => Ok(at.handles(&bytes)),
            Err(_) => Err(Halt::Refused(Kernel32Case::UnreadableWaitHandles.into())),
        }
    }
}

impl Waiter<'_> {
    /// ハンドルの指す対象。待てないハンドルがあれば、最初のものの最後のエラー。
    fn targets(&mut self, handles: &[u32]) -> Result<Result<Vec<Target>, WinError>, Halt> {
        let mut found = Vec::with_capacity(handles.len());
        for (index, handle) in (0..).zip(handles) {
            found.push(match self.lookup.opened(Handle(*handle))? {
                Waitable::Object(object) => Target { object, index, mutex: None },
                Waitable::Mutex(key) => Target { object: self.mutex(key)?.signal(), index, mutex: Some(key) },
                Waitable::Ourselves => return Err(Halt::Refused(Kernel32Case::WaitProcess.into())),
                Waitable::Refused(case) => return Err(Halt::Refused(case.into())),
                Waitable::Failed(handle) => return Ok(Err(unwaitable(handle))),
            });
        }
        Ok(Ok(found))
    }

    /// 「全て」の待ちで取った `wait` の全ての持ち主になる。
    fn settle(&mut self, wait: &Waiting) -> Result<u32, Halt> {
        let mut value = WAIT_OBJECT_0;
        for key in wait.targets.iter().filter_map(|target| target.mutex) {
            if self.take(key)? == Taken::Abandoned {
                value = WAIT_ABANDONED;
            }
        }
        for key in &wait.owned {
            self.hold_again(*key)?;
        }
        Ok(value)
    }

    /// 合図を一つも取らずに期限が来た待ちの答え。持っている mutex だけで足りる待ちは、ここで済む。
    fn unmoved(&mut self, next: &Many) -> Result<u32, Halt> {
        match next {
            Many::Any(_, None) => Ok(WAIT_TIMEOUT),
            Many::Any(_, Some(mine)) => {
                self.hold_again(mine.key)?;
                at(Taken::Released, mine.index)
            }
            Many::All(waiting) => {
                if waiting.targets.is_empty() {
                    self.settle(waiting)
                } else {
                    Ok(WAIT_TIMEOUT)
                }
            }
        }
    }

    /// 「どれか」の待ちで取った、`place` 番目の対象の持ち主になる。
    fn pick(&mut self, wait: &Waiting, place: u32) -> Result<u32, Halt> {
        let target = usize::try_from(place).ok().and_then(|place| wait.targets.get(place)).ok_or(broken("待機の対象の位置"))?;
        let taken = match target.mutex {
            Some(key) => self.take(key)?,
            None => Taken::Released,
        };
        at(taken, target.index)
    }
}

/// 取った対象の位置 `index` の答え。
fn at(taken: Taken, index: u32) -> Result<u32, Halt> {
    placed(taken, index).ok_or(broken("待機の対象の位置"))
}

/// 対象の合図の並び。
fn signals(targets: &[Target]) -> Signals {
    match targets {
        [] => Signals::None,
        [target] => Signals::One(target.object),
        targets => Signals::Many(targets.iter().map(|target| target.object).collect()),
    }
}

/// `WaitForMultipleObjects(nCount, lpHandles, bWaitAll, dwMilliseconds)`。
pub struct WaitForMultipleObjects;

impl Operation for WaitForMultipleObjects {
    type Args = (Number, HandlesIn, Bool32, Millis);
    type State<'a> = Gatherer<'a>;
    type Ask = Wait;
    type Next = Many;

    /// # 契約
    /// - 後: 警告可能でない [`WaitForMultipleObjectsEx`] と同じ @test(sake::guests waitmany::the_default_host_matches_windows)
    fn start(state: Gatherer<'_>, (count, handles, all, millis): (Number, HandlesIn, Bool32, Millis)) -> Waited {
        WaitForMultipleObjectsEx::start(state, (count, handles, all, millis, Bool32(FALSE)))
    }

    fn resume(state: Gatherer<'_>, next: Many, woken: Woken) -> Waited {
        WaitForMultipleObjectsEx::resume(state, next, woken)
    }
}

/// `WaitForMultipleObjectsEx(nCount, lpHandles, bWaitAll, dwMilliseconds, bAlertable)`。
pub struct WaitForMultipleObjectsEx;

impl Operation for WaitForMultipleObjectsEx {
    type Args = (Number, HandlesIn, Bool32, Millis, Bool32);
    type State<'a> = Gatherer<'a>;
    type Ask = Wait;
    type Next = Many;

    /// # 契約
    /// - 拒む: 読めないハンドルの並び、待ちを扱わないハンドル、自分のプロセス、2^32 回重ねて持つ mutex
    /// - 後: 数とハンドルと「全て」の重なる対象の誤りは WAIT_FAILED (積まれた手続きは残る)。自分が持っている mutex はいつもシグナルなので、「どれか」はその手前の対象だけを今の時刻で確かめ、「全て」は残りが揃ってから持った数を重ねる @test(sake::guests waitmany::the_default_host_matches_windows) @test(sake::guests apcwait::the_default_host_matches_windows)
    fn start(mut state: Gatherer<'_>, (count, handles, all, millis, alertable): (Number, HandlesIn, Bool32, Millis, Bool32)) -> Waited {
        if !countable(count.0) {
            return Ok(refused(WinError::INVALID_PARAMETER));
        }
        let handles = state.handles(count, handles)?;
        let mut waiter = state.waiter;
        let found = match waiter.targets(&handles)? {
            Ok(found) => found,
            Err(error) => return Ok(refused(error)),
        };
        let (next, waited, waits, mode) = if all.0 == 0 {
            let Any { waiting, held } = many::any(&found, |key| waiter.holds(key))?;
            let waited = signals(&waiting.targets);
            let waits = held.is_none();
            (Many::Any(waiting, held), waited, waits, WaitMode::Any)
        } else if repeated(&found) {
            return Ok(refused(WinError::INVALID_PARAMETER));
        } else {
            let waiting = every(&found, |key| waiter.holds(key))?;
            let (waited, waits) = (signals(&waiting.targets), !waiting.targets.is_empty());
            (Many::All(waiting), waited, waits, WaitMode::All)
        };
        let ask = Wait { signals: waited, mode, deadline: waiter.clock.after(if waits { millis } else { Millis(0) }), alertable: alertable.0 != 0 };
        Ok(Step::Ask(ask, next))
    }

    /// # 契約
    /// - 後: 取った mutex の持ち主になる。値は WAIT_OBJECT_0 か WAIT_ABANDONED (「どれか」は対象の位置を足す)、期限切れは WAIT_TIMEOUT @test(sake::guests waitmany::the_default_host_matches_windows)
    fn resume(Gatherer { mut waiter, .. }: Gatherer<'_>, next: Many, woken: Woken) -> Waited {
        let value = match woken {
            Woken::Refused => return Ok(refused(WinError::NO_SYSTEM_RESOURCES)),
            Woken::Alerted => WAIT_IO_COMPLETION,
            Woken::Signaled(place) => match &next {
                Many::Any(waiting, _) => waiter.pick(waiting, place)?,
                Many::All(_) => return Err(broken("待ち方と違う解け方")),
            },
            Woken::All => match &next {
                Many::All(waiting) => waiter.settle(waiting)?,
                Many::Any(..) => return Err(broken("待ち方と違う解け方")),
            },
            Woken::TimedOut => waiter.unmoved(&next)?,
        };
        Ok(Step::Done(Answer::new(value)))
    }
}
