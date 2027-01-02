//! コンソールの付け外し (`AllocConsole`・`FreeConsole`・`AttachConsole`)。
//!
//! コンソールを付け外しても、標準のハンドルは変わらない (パイプに渡されたままの Windows と同じ。guest/concalls.golden)。

#[cfg(test)]
mod tests;

use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use crate::console::{Console, Consoles};
use crate::word::{FALSE, TRUE};

/// `AttachConsole` に渡す、起こしたプロセスを指す番号 (ATTACH_PARENT_PROCESS)。
const PARENT: u32 = u32::MAX;

/// 付け外しの関数の触る所。
pub trait Attaching {
    /// 呼んだプロセスのコンソールの状態と、全てのコンソール。
    fn own(&mut self) -> (&mut Console, &mut Consoles);
    /// 既定の OEM コードページ。
    fn oem(&self) -> u32;
    /// 呼んだプロセスの実行ファイルのパス。
    fn exe_path(&self) -> String;
    /// 番号 `pid` の終わっていないプロセスの、子に継がせるコンソールの状態 (そのプロセスが無ければ `None`)。
    fn peer(&self, pid: u32) -> Option<Console>;
    /// 起こしたプロセスの番号。
    fn parent(&self) -> Option<u32>;
}

/// `AllocConsole()`。
///
/// # 契約
/// - 後: 付いていれば FALSE と ERROR_ACCESS_DENIED。無ければ実行ファイルのパスを題名にした新しいコンソールを付けて TRUE で、最後のエラーは ERROR_SEM_NOT_FOUND @test(a_process_holds_at_most_one_console) @test(sake::guests concalls::the_default_host_matches_windows)
///
/// # Errors
/// 止まらない。
pub fn alloc_console(state: &mut dyn Attaching, (): ()) -> Result<Answer, Halt> {
    let (oem, path) = (state.oem(), state.exe_path());
    let (console, consoles) = state.own();
    if !console.open(consoles, oem) {
        return Ok(Answer::fail(WinError::ACCESS_DENIED, FALSE));
    }
    console.name_fresh(consoles, &path);
    Ok(Answer::fail(WinError::SEM_NOT_FOUND, TRUE))
}

/// `FreeConsole()`。
///
/// # 契約
/// - 後: いつも TRUE。付いていたコンソールを外したときは最後のエラーが ERROR_INVALID_HANDLE、無ければ変えない @test(a_process_holds_at_most_one_console) @test(sake::guests concalls::the_default_host_matches_windows)
///
/// # Errors
/// 止まらない。
pub fn free_console(state: &mut dyn Attaching, (): ()) -> Result<Answer, Halt> {
    let (console, _) = state.own();
    Ok(if console.close() { Answer::fail(WinError::INVALID_HANDLE, TRUE) } else { Answer::new(TRUE) })
}

/// `AttachConsole(プロセス番号)`。
///
/// # 契約
/// - 後: 付いていれば FALSE と ERROR_ACCESS_DENIED。その番号のプロセスが無ければ ERROR_INVALID_PARAMETER、そのプロセス (起こしたプロセスを含む) にコンソールが無ければ ERROR_INVALID_HANDLE。あれば同じコンソールを付けて TRUE @test(a_process_holds_at_most_one_console) @test(sake::guests concalls::the_default_host_matches_windows)
///
/// # Errors
/// 止まらない。
pub fn attach_console(state: &mut dyn Attaching, (process,): (Number,)) -> Result<Answer, Halt> {
    if state.own().0.is_attached() {
        return Ok(Answer::fail(WinError::ACCESS_DENIED, FALSE));
    }
    let peer = if process.0 == PARENT {
        match state.parent().and_then(|parent| state.peer(parent)) {
            Some(peer) => Some(peer),
            None => return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)),
        }
    } else {
        state.peer(process.0)
    };
    let Some(peer) = peer else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)) };
    Ok(if state.own().0.join(&peer) { Answer::new(TRUE) } else { Answer::fail(WinError::INVALID_HANDLE, FALSE) })
}
