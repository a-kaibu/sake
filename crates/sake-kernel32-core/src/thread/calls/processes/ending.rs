//! プロセスを外から終わらせる関数と、終了コード (kernel32 の `TerminateProcess`・`GetExitCodeProcess`)。
//!
//! 終わるプロセスのスレッドは DLL の初期化の関数にも TLS の関数にも何も知らせずに終わる (`ExitProcess` との違い。Windows 実機
//! guest/termproc.golden の self.detach と leave.detach)。

#[cfg(test)]
mod tests;

use kome::ProcessId;
use sake_winapi::args::{ExitNumber, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};

use super::{Processes, Right, chosen};
use crate::cases::Kernel32Case;
use crate::handles::Object;
use crate::thread::access::CURRENT_PROCESS;
use crate::thread::calls::ending::answered;
use crate::thread::calls::refused;
use crate::thread::leaving::{Departure, Leave, Turn, away};
use crate::word::{FALSE, TRUE};

/// プロセスの終わりの関数の触る所。
pub trait Ending: Processes {
    /// 動いている子のプロセス `child` を、何も知らせずに `code` で終わらせる。
    ///
    /// # Errors
    /// kome の失敗。
    fn kill(&mut self, child: ProcessId, code: ExitNumber) -> Result<(), Halt>;
}

/// `TerminateProcess(プロセス, 終了コード)`。
///
/// # 契約
/// - 拒む: [`super::target`] の拒むハンドルは扱わない使い方
/// - 後: 自分のプロセスなら、何も知らせずに `code` で終えて戻らない。動いている子のプロセスなら `code` で終わらせて TRUE で、最後のエラーを変えない。終わった子は ERROR_ACCESS_DENIED で FALSE (終了コードは変わらない)、他は [`super::target`] のエラーで FALSE @test(a_child_is_killed_once) @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
pub struct TerminateProcess;

impl Leave for TerminateProcess {
    type Args = (Handle, ExitNumber);
    type State<'a> = &'a mut dyn Ending;

    fn leave(state: &mut dyn Ending, (handle, code): Self::Args) -> Result<Turn, Halt> {
        let process = match chosen(state, handle, Right::Terminate)? {
            Ok(process) => process,
            Err(error) => return Ok(Step::Done(Answer::fail(error, FALSE))),
        };
        if process == state.own() {
            return Ok(away(Departure::KillProcess(code.0)));
        }
        if state.exit_code(process)?.is_some() {
            return Ok(Step::Done(Answer::fail(WinError::ACCESS_DENIED, FALSE)));
        }
        state.kill(process, code)?;
        Ok(Step::Done(Answer::new(TRUE)))
    }
}

/// `GetExitCodeProcess(プロセスのハンドル, 終了コードの出力先)`。
///
/// # 契約
/// - 拒む: 自分のプロセスのハンドルと、レジストリのキー・デスクトップ・ウィンドウ ステーションのハンドルは扱わない使い方
/// - 後: 子のプロセスなら終了コード (動いていれば STILL_ACTIVE) を書いて TRUE で、最後のエラーを変えない。書けなければ access violation。他のハンドルは ERROR_INVALID_HANDLE で FALSE @test(a_child_is_killed_once) @test(sake::guests childproc::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_exit_code_process(state: &mut dyn Processes, (handle, out): (Handle, Va)) -> Result<Answer, Halt> {
    if handle == CURRENT_PROCESS {
        return Err(refused(Kernel32Case::OwnProcessExitCode));
    }
    let child = match state.object(handle) {
        Some(Object::ChildProcess(child)) => child,
        Some(Object::Process(_)) => return Err(refused(Kernel32Case::OwnProcessExitCode)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => return Err(refused(Kernel32Case::RegistryKeyHandle)),
        Some(
            Object::Null
            | Object::Pipe(_)
            | Object::ConsoleOutput(_)
            | Object::File(_)
            | Object::Event(_)
            | Object::Thread(_)
            | Object::Mutex(_)
            | Object::Change(_)
            | Object::Port(_)
            | Object::Shared(_)
            | Object::Semaphore(_)
            | Object::Timer(_)
            | Object::ChildThread(_)
            | Object::Token(..)
            | Object::Socket(_)
            | Object::Section(..)
            | Object::Snapshot(_)
            | Object::Directory(_),
        )
        | None => return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)),
    };
    let code = state.exit_code(child.process)?;
    answered(state.guest(), out, code)
}
