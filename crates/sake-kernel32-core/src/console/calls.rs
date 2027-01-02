//! コンソールの画面と入力の関数 (kernel32 の GetConsoleMode・WriteConsoleW など)。
//!
//! sake のプロセスの標準の入出力は、ホストの受け渡すパイプか NUL で、コンソールの画面と入力の入れ物は持たない。コンソールでない
//! ハンドルへの答えは、読み書きの関数だけがハンドルの種類で変わり、他は種類によらず ERROR_INVALID_HANDLE になる。どの関数も受け取り先に
//! 触れない (Windows 実機 guest/conhandle.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::args::{DataLength, Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::handles::{Handle, Handles, Object};

const FALSE: u32 = 0;

/// コンソールの関数の借りる状態。
pub struct Consoled<'a> {
    /// ハンドルの表。
    pub handles: &'a Handles,
}

/// コンソールへの求め方。答えはハンドルの種類との組で決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    /// 画面か入力の入れ物の状態を聞くか変える。
    Screen,
    /// 画面へ書く。
    Write,
    /// 入力から読む。
    Read,
}

/// コンソールでないハンドルの指すもの `object` へ `asked` を求めたときの最後のエラー。
///
/// # 契約
/// - 拒む: レジストリのキー・デスクトップ・ウィンドウ ステーション・ソケットのハンドルは Windows で測っていない
/// - 後: 装置 (パイプの端・NUL・標準出力と標準エラー) の読み書きは ERROR_INVALID_FUNCTION、ファイルから読むのは ERROR_INVALID_PARAMETER、他は無いハンドルも含めて ERROR_INVALID_HANDLE @kani(console_refusals) @test(sake::guests conhandle::the_default_host_matches_windows)
const fn refusal(object: Option<Object>, asked: Asked) -> Result<WinError, Kernel32Case> {
    match (object, asked) {
        (Some(Object::Key(..) | Object::Desktop | Object::Station), _) => Err(Kernel32Case::RegistryKeyHandle),
        (Some(Object::Socket(_)), _) => Err(Kernel32Case::SocketHandle),
        (Some(Object::Directory(_)), _) => Err(Kernel32Case::DirectoryHandle),
        (Some(Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_)), Asked::Write | Asked::Read) => Ok(WinError::INVALID_FUNCTION),
        (Some(Object::File(_)), Asked::Read) => Ok(WinError::INVALID_PARAMETER),
        (Some(Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_)), Asked::Screen)
        | (Some(Object::File(_)), Asked::Screen | Asked::Write)
        | (Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) | Object::Shared(_)) | None, _) => Ok(WinError::INVALID_HANDLE),
    }
}

/// ハンドル `handle` へ `asked` を求めた答え。
///
/// # 契約
/// - 拒む: [`refusal`] の拒むハンドル
/// - 後: 最後のエラーを [`refusal`] の値にして FALSE @test(every_console_function_refuses_by_kind)
pub(super) fn refuse(state: &Consoled<'_>, handle: Handle, asked: Asked) -> Result<Answer, Halt> {
    match refusal(state.handles.get(handle), asked) {
        Ok(error) => Ok(Answer::fail(error, FALSE)),
        Err(case) => Err(Halt::Refused(case.into())),
    }
}

/// `GetConsoleMode`・`GetConsoleScreenBufferInfo`・`GetNumberOfConsoleInputEvents`: 何も書かず、コンソールでないハンドルとして断る。
///
/// # Errors
///
/// sake の扱わないハンドルの種類。
///
/// # 契約
/// - 後: 上の通り @test(every_console_function_refuses_by_kind) @test(sake::guests conhandle::the_default_host_matches_windows)
pub fn query_screen(state: Consoled<'_>, (handle, _): (Handle, Va)) -> Result<Answer, Halt> {
    refuse(&state, handle, Asked::Screen)
}

/// `SetConsoleMode`・`SetConsoleTextAttribute`: 何も書かず、コンソールでないハンドルとして断る。
///
/// # Errors
///
/// sake の扱わないハンドルの種類。
///
/// # 契約
/// - 後: 上の通り @test(every_console_function_refuses_by_kind) @test(sake::guests conhandle::the_default_host_matches_windows)
pub fn change_screen(state: Consoled<'_>, (handle, _): (Handle, Flags)) -> Result<Answer, Halt> {
    refuse(&state, handle, Asked::Screen)
}

/// `SetConsoleCursorPosition`: 何も書かず、コンソールでないハンドルとして断る。
///
/// # Errors
///
/// sake の扱わないハンドルの種類。
///
/// # 契約
/// - 後: 上の通り @test(every_console_function_refuses_by_kind) @test(sake::guests conhandle::the_default_host_matches_windows)
pub fn move_cursor(state: Consoled<'_>, (handle, _): (Handle, Number)) -> Result<Answer, Halt> {
    refuse(&state, handle, Asked::Screen)
}

/// `FlushConsoleInputBuffer`: 何も書かず、コンソールでないハンドルとして断る。
///
/// # Errors
///
/// sake の扱わないハンドルの種類。
///
/// # 契約
/// - 後: 上の通り @test(every_console_function_refuses_by_kind) @test(sake::guests conhandle::the_default_host_matches_windows)
pub fn flush_input(state: Consoled<'_>, (handle,): (Handle,)) -> Result<Answer, Halt> {
    refuse(&state, handle, Asked::Screen)
}

/// `WriteConsoleA`・`WriteConsoleW`: 何も書かず、コンソールでないハンドルとして断る。
///
/// # Errors
///
/// sake の扱わないハンドルの種類。
///
/// # 契約
/// - 後: 上の通り @test(every_console_function_refuses_by_kind) @test(sake::guests conhandle::the_default_host_matches_windows)
pub fn write_screen(state: Consoled<'_>, (handle, _, _, _, _): (Handle, Va, DataLength, Va, Va)) -> Result<Answer, Halt> {
    refuse(&state, handle, Asked::Write)
}

/// `ReadConsoleA`・`ReadConsoleW`: 何も書かず、コンソールでないハンドルとして断る。
///
/// # Errors
///
/// sake の扱わないハンドルの種類。
///
/// # 契約
/// - 後: 上の通り @test(every_console_function_refuses_by_kind) @test(sake::guests conhandle::the_default_host_matches_windows)
pub fn read_input(state: Consoled<'_>, (handle, _, _, _, _): (Handle, Va, DataLength, Va, Va)) -> Result<Answer, Halt> {
    refuse(&state, handle, Asked::Read)
}
