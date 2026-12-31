//! プロセスのハンドルを取る関数の、相手のプロセスの選び方 (`TerminateProcess`・`GetProcessAffinityMask`・`SetProcessAffinityMask`)。

#[cfg(kani)]
mod proofs;

use kome::ProcessId;
use sake::end::End;
use sake::win::api::{CURRENT_PROCESS, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::Kernel32;

/// PROCESS_TERMINATE。
const TERMINATE: u32 = 0x1;

/// PROCESS_SET_INFORMATION。
const SET_INFORMATION: u32 = 0x200;

/// PROCESS_QUERY_INFORMATION。
const QUERY_INFORMATION: u32 = 0x400;

/// 関数がプロセスのハンドルに求める権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Right {
    /// PROCESS_QUERY_INFORMATION。
    Query,
    /// PROCESS_SET_INFORMATION。
    Set,
    /// PROCESS_TERMINATE。
    Terminate,
}

/// 相手のプロセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// 呼んだスレッドのプロセス。
    Own,
    /// 作った子のプロセス。
    Child(ProcessId),
}

/// ハンドルの指すもの `object` から、権利 `right` で触れるプロセスを選ぶ。
///
/// # 契約
/// - 拒む: PROCESS_QUERY_INFORMATION の無い自分のプロセスを問うことと、レジストリのキー・デスクトップ・ウィンドウ ステーションのハンドルは Windows で測っていない
/// - 後: 子のプロセスと、`right` のある自分のプロセスはそのプロセス。書き換えか終了の権利の無いハンドルは ERROR_ACCESS_DENIED、プロセスでないハンドルと無いハンドルは ERROR_INVALID_HANDLE @kani(queried_processes) @kani(terminated_processes) @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
const fn target(object: Option<Object>, right: Right) -> Result<Result<Target, WinError>, Kernel32Case> {
    match object {
        Some(Object::ChildProcess(child)) => Ok(Ok(Target::Child(child.process))),
        Some(Object::Process(access)) => {
            let (needed, refused) = match right {
                Right::Query => (QUERY_INFORMATION, Err(Kernel32Case::WithoutQueryInformation)),
                Right::Set => (SET_INFORMATION, Ok(Err(WinError::ACCESS_DENIED))),
                Right::Terminate => (TERMINATE, Ok(Err(WinError::ACCESS_DENIED))),
            };
            if access & needed != 0 { Ok(Ok(Target::Own)) } else { refused }
        }
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Event(_) | Object::File(_) | Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_) | Object::Shared(_)) | None => Ok(Err(WinError::INVALID_HANDLE)),
    }
}

/// `handle` がプロセスのハンドルか (権利は問わない)。
///
/// # 契約
/// - 後: 自分か子のプロセスのハンドルなら真 @test(sake::guests dpiafter4::the_default_host_matches_windows)
#[must_use]
pub fn is_process(ctx: &Ctx<'_, '_, Kernel32>, handle: u32) -> bool {
    matches!(ctx.core().handles.get(Handle(handle)), Some(Object::Process(_) | Object::ChildProcess(_)))
}

/// 関数 `api` に渡されたハンドル `handle` の、権利 `right` で触れるプロセス。
///
/// # 契約
/// - 拒む: [`target`] の拒むハンドルは `api` の `Unsupported`
/// - 後: 現在のプロセスの疑似ハンドルは呼んだスレッドのプロセス、他は [`target`] の答え @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
pub fn target_of(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, right: Right) -> Result<Result<Target, WinError>, End> {
    if handle == CURRENT_PROCESS {
        return Ok(Ok(Target::Own));
    }
    target(ctx.core().handles.get(Handle(handle)), right).map_err(|case| unsupported(api, case))
}

impl Target {
    /// kome のプロセス。
    ///
    /// # 契約
    /// - 後: 自分なら呼んだスレッドのプロセス、子ならその子 @test(sake::guests termproc::the_default_host_matches_windows)
    pub(super) const fn process(self, ctx: &Ctx<'_, '_, Kernel32>) -> ProcessId {
        match self {
            Target::Own => ctx.process(),
            Target::Child(process) => process,
        }
    }
}
