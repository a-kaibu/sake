//! 呼んだ所へ戻らない関数。スレッドかプロセスを終える (`ExitThread`・`ExitProcess`)、ファイバーを替える (`SwitchToFiber`)、例外を配る
//! ([`crate::exception::raising`]・[`crate::exception::debugger`])。
//!
//! 頼み [`Departure`] の答えは値が作れない型なので、戻った後の続きは書けない。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_mem::guest::Va;
use sake_winapi::args::ExitNumber;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Ask, Halt, Operation, Step};

use crate::exception::requests::Request;

/// 呼んだ所を離れる頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Departure {
    /// 呼んだスレッドを、知らせてからこの終了コードで終える。最後のスレッドならプロセスを終える。
    Thread(u32),
    /// プロセスを、知らせてからこの終了コードで終える。
    Process(u32),
    /// 呼んだスレッドを、何も知らせずにこの終了コードで終える。
    KillThread(u32),
    /// プロセスを、何も知らせずにこの終了コードで終える。
    KillProcess(u32),
    /// 呼んだスレッドを、この記録のファイバーへ切り替える。
    Fiber(Va),
    /// 例外を配るか、巻き戻す。呼んだ所へは、配送が戻すことがある。
    Deliver(Request),
    /// 関数 `api` の扱わない使い方 `case` として実行を終える (ゲストの中の関数が、表の行に代わって名乗る)。
    Stop {
        /// 止まる関数の名前。
        api: &'static str,
        /// 使い方。
        case: Case,
    },
}

impl Ask for Departure {
    type Reply = core::convert::Infallible;
}

/// 離れる関数の一手。
pub type Turn = Step<Departure, ()>;

/// 離れる関数の、呼ばれたときの中身。
pub trait Leave {
    /// 引数の組。
    type Args: PortableArgs;

    /// 借りる状態。
    type State<'a>;

    /// 呼ばれたとき。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn leave(state: Self::State<'_>, args: Self::Args) -> Result<Turn, Halt>;
}

/// 離れる関数 `L`。離れた後の続きは無い。
pub struct Leaves<L>(core::marker::PhantomData<L>);

impl<L: Leave> Operation for Leaves<L> {
    type Args = L::Args;
    type State<'a> = L::State<'a>;
    type Ask = Departure;
    type Next = ();

    fn start(state: L::State<'_>, args: L::Args) -> Result<Turn, Halt> {
        L::leave(state, args)
    }

    fn resume(_: L::State<'_>, (): (), reply: core::convert::Infallible) -> Result<Turn, Halt> {
        match reply {}
    }
}

/// `departure` を頼む一手。
pub(crate) const fn away(departure: Departure) -> Turn {
    Step::Ask(departure, ())
}

/// `ExitThread(dwExitCode)`: 後始末と知らせの後で、呼んだスレッドを終える。
pub struct ExitThread;

impl Leave for ExitThread {
    type Args = (ExitNumber,);
    type State<'a> = ();

    fn leave((): (), (code,): (ExitNumber,)) -> Result<Turn, Halt> {
        Ok(away(Departure::Thread(code.0)))
    }
}

/// `ExitProcess(uExitCode)`: 後始末と知らせの後で、プロセスを終える。
pub struct ExitProcess;

impl Leave for ExitProcess {
    type Args = (ExitNumber,);
    type State<'a> = ();

    fn leave((): (), (code,): (ExitNumber,)) -> Result<Turn, Halt> {
        Ok(away(Departure::Process(code.0)))
    }
}

/// `SwitchToFiber(lpFiber)`: 呼んだスレッドをファイバーへ切り替える。呼んだ所へは、切り替え戻されたときに [`super::fiber::switch`] が戻す。
pub struct SwitchToFiber;

impl Leave for SwitchToFiber {
    type Args = (Va,);
    type State<'a> = ();

    fn leave((): (), (record,): (Va,)) -> Result<Turn, Halt> {
        Ok(away(Departure::Fiber(record)))
    }
}
