//! 名前のパイプの空きを待つこと (kernel32 の WaitNamedPipeA・WaitNamedPipeW)。
//!
//! 待つスレッドは、その名前のパイプの一つが相手を待つ段階になるか、サーバーの端が全て閉じるか、時間が過ぎるまで
//! 止まる。どちらも、同じ名前を待つ全てのスレッドが一度に済む (Windows 実機 guest/npopen.golden)。

#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use kome::{Deadline, Resource, WaitMode};
use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::args::Millis;
use sake_winapi::encoding::Form;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::wait::{Signals, Wait, Woken};

use super::names::{Waited, waited};
use super::{Naming, read_units};
use crate::error::WinError;
use crate::pipe::table::Waiter;
use crate::word::{FALSE, TRUE};

/// ERROR_BAD_PATHNAME: パイプの下の名前でない。
const BAD_PATHNAME: WinError = WinError::code::<161>();
/// ERROR_SEM_TIMEOUT: 時間のうちに空かなかった。
const SEM_TIMEOUT: WinError = WinError::code::<121>();

/// 名前の空きを待つ関数の触る所。
pub trait Awaiting<N: PartialEq + Clone>: Naming<N> {
    /// 今から `millis` の待ちの期限。
    fn until(&mut self, millis: Millis) -> Deadline;
}

/// 待ちの解けた後の続き。答えは [`super::super::table::Waiters::told`] にある。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Vacated;

/// `WaitNamedPipeA(名前, 待つミリ秒)` と W (`F` の版)。
pub struct WaitNamedPipe<N, F>(PhantomData<(N, F)>);

/// 空きの答え。
const fn answered(vacancy: Result<(), WinError>) -> Answer {
    match vacancy {
        Ok(()) => Answer::new(TRUE),
        Err(error) => Answer::fail(error, FALSE),
    }
}

impl<N: PartialEq + Clone + 'static, F: Form> Operation for WaitNamedPipe<N, F> {
    type Args = (Va, Millis);
    type State<'a> = &'a mut dyn Awaiting<N>;
    type Ask = Wait;
    type Next = Vacated;

    /// # 契約
    /// - 拒む: [`read_units`] の拒む名前
    /// - 後: 空きがあれば TRUE (最後のエラーは変えない)。無ければ `millis` ミリ秒 (0 なら最初のパイプの決めた時間、INFINITE ならいつまでも) まで待つ。名前が無ければ ERROR_FILE_NOT_FOUND、`\\.\pipe\` と `\\localhost\pipe\` は ERROR_INVALID_PARAMETER、パイプの下でない名前は ERROR_BAD_PATHNAME で FALSE @test(a_wait_ends_with_the_vacancy) @test(sake::guests npopen::the_default_host_matches_windows)
    fn start(state: Self::State<'_>, (name, millis): (Va, Millis)) -> Result<Step<Wait, Vacated>, Halt> {
        let units = read_units(state, name, F::ENCODING)?;
        let name = match waited(&units) {
            Waited::Pipe(parts) => state.key(&parts),
            Waited::Nameless => return Ok(Step::Done(answered(Err(WinError::INVALID_PARAMETER)))),
            Waited::Elsewhere => return Ok(Step::Done(answered(Err(BAD_PATHNAME)))),
        };
        if let Some(vacancy) = state.pipes().vacancy(&name) {
            return Ok(Step::Done(answered(vacancy)));
        }
        let millis = if millis.0 == 0 { Millis(state.pipes().patience(&name).ok_or(Halt::Broken(Broken::State("待つ名前のパイプが無い")))?) } else { millis };
        let deadline = state.until(millis);
        let signal = state.wake_signal()?;
        let (thread, process) = state.caller();
        state.pipes().waiters.asleep.insert(thread, Waiter { process, signal, name });
        Ok(Step::Ask(Wait { signals: Signals::One(signal), mode: WaitMode::Any, deadline, alertable: false }, Vacated))
    }

    /// # 契約
    /// - 拒む: 待つ資源が無ければ資源の限り。合図か時間の他で解けたか、合図で解けて答えが無ければ内部の障害
    /// - 後: 空いたなら TRUE、名前が無くなったなら ERROR_FILE_NOT_FOUND、時間が過ぎたなら ERROR_SEM_TIMEOUT で FALSE。待つスレッドの覚えは残らない @test(a_wait_ends_with_the_vacancy) @test(sake::guests npopen::the_default_host_matches_windows)
    fn resume(state: Self::State<'_>, _: Vacated, woken: Woken) -> Result<Step<Wait, Vacated>, Halt> {
        let (thread, _) = state.caller();
        let told = state.pipes().waiters.told.remove(&thread);
        state.pipes().waiters.forget(thread);
        match (told, woken) {
            (Some(vacancy), Woken::Signaled(_)) => Ok(Step::Done(answered(vacancy))),
            (None, Woken::TimedOut) => Ok(Step::Done(answered(Err(SEM_TIMEOUT)))),
            (_, Woken::Refused) => Err(Halt::Exhausted(Resource::HostMemory)),
            (None, Woken::Signaled(_)) | (Some(_), Woken::TimedOut) | (_, Woken::All | Woken::Alerted) => Err(Halt::Broken(Broken::State("空きの待ちの答えと解け方が合わない"))),
        }
    }
}
