//! 呼び出し元が渡したプロセスとスレッドのハンドルを、権利を確かめて使う。

use sake_winapi::args::Handle;
use sake_winapi::error::WinError;

use crate::cases::Kernel32Case;
use crate::handles::{Object, ThreadRef};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 現在のプロセスの疑似ハンドル。
pub const CURRENT_PROCESS: Handle = Handle(0xFFFF_FFFF);
/// 呼んだスレッドの疑似ハンドル。
pub const CURRENT_THREAD: Handle = Handle(0xFFFF_FFFE);

/// スレッドを問う権利のどちらか (THREAD_QUERY_INFORMATION・THREAD_QUERY_LIMITED_INFORMATION)。
pub const QUERY_ANY: u32 = 0x840;
/// スレッドの設定を変える権利のどちらか (THREAD_SET_INFORMATION・THREAD_SET_LIMITED_INFORMATION)。
pub const SET_ANY: u32 = 0x420;

/// ハンドルの持つ権利。求める権利と取り違えないよう別の型にする。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Held(pub u32);

/// 権利 `access` のハンドルで、`right` のどれかの権利の要ることができるか。
///
/// # 契約
/// - 拒む: `access` が `right` のどれも持たなければ ERROR_ACCESS_DENIED @kani(handle_rights)
/// - 後: 一つでも持てば `Ok` @kani(handle_rights) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 権利が無ければ ERROR_ACCESS_DENIED。
pub const fn granted(access: Held, right: u32) -> Result<(), WinError> {
    if access.0 & right != 0 { Ok(()) } else { Err(WinError::ACCESS_DENIED) }
}

/// ハンドルの指すもの `object` のスレッドの番号と権利。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドと、kernel32 の他の DLL のもの (レジストリのキー・デスクトップ・ウィンドウステーション) は Windows で測っていない
/// - 後: スレッドならその番号と権利、他のものと無いハンドルは `None` @kani(thread_objects)
///
/// # Errors
/// 測っていないハンドルは扱わない使い方。
pub const fn thread_object(object: Option<Object>) -> Result<Option<ThreadRef>, Kernel32Case> {
    match object {
        Some(Object::Thread(thread)) => Ok(Some(thread)),
        Some(Object::ChildThread(_)) => Err(Kernel32Case::ChildThreadHandle),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Event(_) | Object::File(_) | Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_) | Object::Shared(_)) | None => Ok(None),
    }
}

/// プロセスのハンドルの権利。`object` はハンドル `handle` の指すもの。
///
/// # 契約
/// - 拒む: 子のプロセス・デスクトップ・ウィンドウステーションのハンドルは扱わない使い方
/// - 後: 現在のプロセスの疑似ハンドルは全ての権利、プロセスのハンドルはその権利、他は ERROR_INVALID_HANDLE @test(sake::guests procthr::the_default_host_matches_windows) @test(a_handle_answers_its_rights)
///
/// # Errors
/// 上の拒むもの。
pub const fn own_access(handle: Handle, object: Option<Object>) -> Result<Result<Held, WinError>, Kernel32Case> {
    if handle.0 == CURRENT_PROCESS.0 {
        return Ok(Ok(Held(u32::MAX)));
    }
    match object {
        Some(Object::Process(access)) => Ok(Ok(Held(access))),
        Some(Object::ChildProcess(_)) => Err(Kernel32Case::ChildProcessSettings),
        Some(Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Event(_) | Object::Port(_) | Object::File(_) | Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Key(..) | Object::Change(_) | Object::Shared(_)) | None => {
            Ok(Err(WinError::INVALID_HANDLE))
        }
    }
}

/// スレッドのハンドルを使う呼び出し。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Asking {
    /// 呼んだスレッドの番号。
    pub caller: u32,
    /// どれかが要る権利。
    pub right: u32,
}

/// スレッドのハンドル `handle` (指すものは `object`) の指すスレッドの番号。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドと、デスクトップ・ウィンドウステーションのハンドルは扱わない使い方
/// - 後: 疑似ハンドルは呼んだスレッド、権利のあるスレッドのハンドルはそのスレッド、権利が無ければ ERROR_ACCESS_DENIED、他は ERROR_INVALID_HANDLE @test(sake::guests procthr::the_default_host_matches_windows) @test(a_thread_handle_names_its_thread)
///
/// # Errors
/// 上の拒むもの。
pub fn thread_id(handle: Handle, object: Option<Object>, Asking { caller, right }: Asking) -> Result<Result<u32, WinError>, Kernel32Case> {
    if handle == CURRENT_THREAD {
        return Ok(Ok(caller));
    }
    if matches!(object, Some(Object::ChildThread(_))) {
        return Err(Kernel32Case::ChildThreadHandle);
    }
    // レジストリのキーのハンドルは測ってある: スレッドでないハンドルと同じ。
    if matches!(object, Some(Object::Key(..))) {
        return Ok(Err(WinError::INVALID_HANDLE));
    }
    Ok(match thread_object(object)? {
        Some(thread) => granted(Held(thread.access), right).map(|()| thread.id),
        None => Err(WinError::INVALID_HANDLE),
    })
}
