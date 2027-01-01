//! 呼んだ所へ戻らない関数 (`ExitThread`・`ExitProcess`・`SwitchToFiber`)。
//!
//! 頼み [`Departure`] の答えは値が作れない型なので、戻った後の続きは書けない。

#[cfg(test)]
mod tests;

use sake_mem::guest::Va;
use sake_winapi::args::ExitNumber;
use sake_winapi::step::{Ask, Halt, Operation, Step};

/// 呼んだ所を離れる頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Departure {
    /// 呼んだスレッドを、知らせてからこの終了コードで終える。最後のスレッドならプロセスを終える。
    Thread(u32),
    /// プロセスを、知らせてからこの終了コードで終える。
    Process(u32),
    /// 呼んだスレッドを、この記録のファイバーへ切り替える。
    Fiber(Va),
}

impl Ask for Departure {
    type Reply = core::convert::Infallible;
}

/// 離れる関数の一手。
pub type Turn = Result<Step<Departure, ()>, Halt>;

/// `ExitThread(dwExitCode)`: 後始末と知らせの後で、呼んだスレッドを終える。
pub struct ExitThread;

impl Operation for ExitThread {
    type Args = (ExitNumber,);
    type State<'a> = ();
    type Ask = Departure;
    type Next = ();

    fn start((): (), (code,): (ExitNumber,)) -> Turn {
        Ok(Step::Ask(Departure::Thread(code.0), ()))
    }

    fn resume((): (), (): (), reply: core::convert::Infallible) -> Turn {
        match reply {}
    }
}

/// `ExitProcess(uExitCode)`: 後始末と知らせの後で、プロセスを終える。
pub struct ExitProcess;

impl Operation for ExitProcess {
    type Args = (ExitNumber,);
    type State<'a> = ();
    type Ask = Departure;
    type Next = ();

    fn start((): (), (code,): (ExitNumber,)) -> Turn {
        Ok(Step::Ask(Departure::Process(code.0), ()))
    }

    fn resume((): (), (): (), reply: core::convert::Infallible) -> Turn {
        match reply {}
    }
}

/// `SwitchToFiber(lpFiber)`: 呼んだスレッドをファイバーへ切り替える。呼んだ所へは、切り替え戻されたときに [`super::fiber::switch`] が戻す。
pub struct SwitchToFiber;

impl Operation for SwitchToFiber {
    type Args = (Va,);
    type State<'a> = ();
    type Ask = Departure;
    type Next = ();

    fn start((): (), (record,): (Va,)) -> Turn {
        Ok(Step::Ask(Departure::Fiber(record), ()))
    }

    fn resume((): (), (): (), reply: core::convert::Infallible) -> Turn {
        match reply {}
    }
}
