//! スレッドを外から終わらせる関数と、終了コード (kernel32 の `TerminateThread`・`GetExitCodeThread`)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::{ProcessId, ThreadId};
use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ExitNumber, Handle};
use sake_winapi::error::{STILL_ACTIVE, WinError};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Step};

use super::refused;
use super::running::{Aimed, Running, aimed};
use crate::cases::Kernel32Case;
use crate::handles::Object;
use crate::thread::access::{CURRENT_PROCESS, CURRENT_THREAD, Held, QUERY_ANY, granted, thread_object};
use crate::thread::leaving::{Departure, Leave, Turn, away};
use crate::word::{FALSE, TRUE};

/// THREAD_TERMINATE (TerminateThread が要る権利)。
const TERMINATE: u32 = 0x0001;

/// スレッドの終わりの関数の触る所。
pub trait Ending: Running {
    /// 終わっていないスレッドの数。
    fn living(&self) -> usize;

    /// 呼んだのでないスレッド `thread` を、何も知らせずに `code` で終わらせる。
    ///
    /// # Errors
    /// kome の失敗。
    fn kill(&mut self, thread: ThreadId, code: ExitNumber) -> Result<(), Halt>;

    /// 子のプロセス `process` の最初のスレッドの終了コード (動いていれば `None`)。
    ///
    /// # Errors
    /// 記録の無いプロセスの内部の障害。
    fn child_code(&self, process: ProcessId) -> Result<Option<u32>, Halt>;

    /// 呼んだプロセスのメモリ。
    fn guest(&mut self) -> Guest<'_>;
}

/// `TerminateThread(スレッド, 終了コード)`。
///
/// 終わるスレッドは DLL の初期化の関数にも TLS にも FLS の後始末の関数にも何も知らせない。持っていたミューテックスは
/// 放棄され、クリティカルセクションは持たれたまま残る (guest/termthread.golden の holding)。
///
/// # 契約
/// - 拒む: THREAD_TERMINATE の無いハンドル、現在のプロセスの疑似ハンドルとレジストリのキーなどのハンドル、最後のスレッドである自分 (どれも Windows で測っていない) は扱わない使い方
/// - 後: 動いているスレッドは `code` で終わらせて TRUE (自分なら戻らない)。終わったスレッドは何もせず TRUE (終了コードは変わらない)。どちらも最後のエラーを変えない。スレッドでないハンドル (閉じたもの・NULL を含む) は ERROR_INVALID_HANDLE で FALSE @test(only_the_caller_leaves) @test(sake::guests termthread::the_default_host_matches_windows)
pub struct TerminateThread;

impl Leave for TerminateThread {
    type Args = (Handle, ExitNumber);
    type State<'a> = &'a mut dyn Ending;

    fn leave(state: &mut dyn Ending, (handle, code): Self::Args) -> Result<Turn, Halt> {
        let current = state.current();
        let thread = match aimed(state, current, handle, TERMINATE)? {
            Aimed::Live(thread) => thread,
            Aimed::Exited => return Ok(Step::Done(Answer::new(TRUE))),
            Aimed::Forbidden => return Err(refused(Kernel32Case::TerminateWithoutRight)),
            Aimed::NotThread => return Ok(Step::Done(Answer::fail(WinError::INVALID_HANDLE, FALSE))),
        };
        if thread != current {
            state.kill(thread, code)?;
            return Ok(Step::Done(Answer::new(TRUE)));
        }
        if state.living() <= 1 {
            return Err(refused(Kernel32Case::TerminateLastThread));
        }
        Ok(away(Departure::KillThread(code.0)))
    }
}

/// 終了コードの関数が書く値: 終えていればその終了コード、動いていれば STILL_ACTIVE (0x103。終了コード 0x103 で終えたものと
/// 区別しない。guest/childproc.golden の running)。
///
/// # 契約
/// - 後: `Some(code)` なら `code`、`None` なら STILL_ACTIVE @kani(reported_exit_codes)
#[must_use]
pub fn reported(code: Option<u32>) -> u32 {
    code.absent(Absent::Unset, STILL_ACTIVE)
}

/// 終了コード `code` を `out` へ書いて TRUE。書けなければ access violation。
pub(super) fn answered(mut guest: Guest<'_>, out: Va, code: Option<u32>) -> Result<Answer, Halt> {
    guest.write(out, &reported(code).to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `GetExitCodeThread(スレッド, 終了コードの出力先)`。
///
/// # 契約
/// - 拒む: 疑似ハンドルは扱わない使い方。スレッドのハンドルに記録が無ければ内部の障害
/// - 後: 終了コード (まだ動いていれば STILL_ACTIVE。子のプロセスのスレッドはプロセスの終わりで終えればプロセスの終了コード、guest/childproc.golden の exitthread.after) を書いて TRUE。書けなければ access violation。スレッドでなければ ERROR_INVALID_HANDLE、問う権利 ([`QUERY_ANY`]) が無ければ ERROR_ACCESS_DENIED で FALSE @test(a_query_writes_the_code) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_exit_code_thread(state: &mut dyn Ending, (handle, out): (Handle, Va)) -> Result<Answer, Halt> {
    if handle == CURRENT_PROCESS || handle == CURRENT_THREAD {
        return Err(refused(Kernel32Case::PseudoHandle));
    }
    let object = state.object(handle);
    if let Some(Object::ChildThread(child)) = object {
        let code = state.child_code(child.process)?;
        return answered(state.guest(), out, code);
    }
    let Some(thread) = thread_object(object).map_err(refused)? else {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE));
    };
    if let Err(error) = granted(Held(thread.access), QUERY_ANY) {
        return Ok(Answer::fail(error, FALSE));
    }
    let code = state.records().code(thread.id).map_err(|_| Halt::Broken(Broken::State("スレッドのハンドルに記録が無い")))?;
    answered(state.guest(), out, code)
}
