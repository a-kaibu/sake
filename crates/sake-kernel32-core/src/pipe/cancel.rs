//! 待っている入出力の取り消し (kernel32 の `CancelIo`・`CancelIoEx`)。
//!
//! Windows 実機 (808、guest/netmisc.golden の cancel.*) で測った: ファイルなら待っている要求が無くても TRUE で、最後のエラーを
//! 変えない。パイプの端と NUL も同じ (guest/pipedup.golden の *.cancel)。NULL・INVALID_HANDLE_VALUE・ファイルでないハンドルは FALSE と ERROR_INVALID_HANDLE。
//!
//! CancelIoEx は、ファイルでも待っている要求が無ければ FALSE と ERROR_NOT_FOUND (CI の Windows、guest/asyncio.golden の cancel.*)。
//!
//! sake のファイルの読み書きは済むまで呼んだスレッドを待たせるので、呼んだスレッドが出して待っている要求は無い。
//! 非同期のパイプの端の要求は呼び出しが戻った後も残るので、取り消す (Windows 実機 guest/npasync.golden の cancel.*)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::handles::Object;
use crate::word::{FALSE, TRUE};

/// 取り消しの関数の触る所。
pub trait Cancelling {
    /// ハンドル `handle` の指すもの。
    fn object(&self, handle: Handle) -> Option<Object>;

    /// ハンドルがパイプの端なら、呼んだスレッドの非同期の要求を取り消して数を返す (パイプの端でなければ 0)。
    ///
    /// # Errors
    /// 取り消しの扱わない使い方と内部の障害。
    fn cancel_own(&mut self, handle: Handle) -> Result<usize, Halt>;

    /// ハンドルがパイプの端なら、`overlapped` の要求 (`None` なら全て) を取り消して数を返す (パイプの端でなければ 0)。
    ///
    /// # Errors
    /// 取り消しの扱わない使い方と内部の障害。
    fn cancel_requests(&mut self, handle: Handle, overlapped: Option<Va>) -> Result<usize, Halt>;
}

/// ハンドルの指すもの `object` が、要求を取り消せるファイルか。
///
/// # 契約
/// - 拒む: コンソール・他の DLL のもの (レジストリのキー・デスクトップ・ウィンドウステーション・ソケット) は Windows で測っていない
/// - 後: ファイル・パイプの端・NUL なら真、他のものと無いハンドルは偽 @kani(cancel_targets) @test(sake::guests pipedup::the_default_host_matches_windows) @test(sake::guests netmisc::the_default_host_matches_windows)
const fn cancellable(object: Option<Object>) -> Result<bool, Kernel32Case> {
    match object {
        Some(Object::File(_) | Object::Pipe(_) | Object::Null) => Ok(true),
        Some(Object::ConsoleOutput(_)) => Err(Kernel32Case::CancelConsole),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Socket(_)) => Err(Kernel32Case::SocketHandle),
        Some(Object::Directory(_)) => Err(Kernel32Case::DirectoryHandle),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) | Object::Shared(_)) | None => Ok(false),
    }
}

fn file_of(state: &dyn Cancelling, handle: Handle) -> Result<bool, Halt> {
    cancellable(state.object(handle)).map_err(|case| Halt::Refused(case.into()))
}

/// `CancelIo(ハンドル)`。
///
/// # 契約
/// - 拒む: [`cancellable`] の拒むものは扱わない使い方
/// - 後: ファイルなら最後のエラーを変えずに TRUE、他は ERROR_INVALID_HANDLE で FALSE @test(cancelling_answers_by_the_object) @test(sake::guests netmisc::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn cancel_io(state: &mut dyn Cancelling, (handle,): (Handle,)) -> Result<Answer, Halt> {
    state.cancel_own(handle)?;
    Ok(if file_of(state, handle)? { Answer::new(TRUE) } else { Answer::fail(WinError::INVALID_HANDLE, FALSE) })
}

/// `CancelIoEx(ハンドル, OVERLAPPED)`。
///
/// # 契約
/// - 拒む: [`cancellable`] の拒むものは扱わない使い方
/// - 後: 取り消した要求があれば TRUE、無ければファイルは ERROR_NOT_FOUND、他は ERROR_INVALID_HANDLE で FALSE @test(cancelling_answers_by_the_object) @test(sake::guests asyncio::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn cancel_io_ex(state: &mut dyn Cancelling, (handle, overlapped): (Handle, Va)) -> Result<Answer, Halt> {
    let file = file_of(state, handle)?;
    if state.cancel_requests(handle, (overlapped.get() != 0).then_some(overlapped))? > 0 {
        return Ok(Answer::new(TRUE));
    }
    Ok(Answer::fail(if file { WinError::NOT_FOUND } else { WinError::INVALID_HANDLE }, FALSE))
}
