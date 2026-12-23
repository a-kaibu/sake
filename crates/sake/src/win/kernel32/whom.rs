//! プロセスのハンドルを取る関数の、相手のプロセスの選び方 (`TerminateProcess`・`GetProcessAffinityMask`・`SetProcessAffinityMask`)。

use kome::ProcessId;

use crate::end::End;
use crate::win::api::{CURRENT_PROCESS, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;

/// PROCESS_TERMINATE。
const TERMINATE: u32 = 0x1;
/// PROCESS_SET_INFORMATION。
const SET_INFORMATION: u32 = 0x200;
/// PROCESS_QUERY_INFORMATION。
const QUERY_INFORMATION: u32 = 0x400;

/// 関数がプロセスのハンドルに求める権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Right {
    /// PROCESS_QUERY_INFORMATION。
    Query,
    /// PROCESS_SET_INFORMATION。
    Set,
    /// PROCESS_TERMINATE。
    Terminate,
}

/// 相手のプロセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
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
        Some(Object::Event(_) | Object::File(_) | Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildThread(_) | Object::Token(_) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_)) | None => Ok(Err(WinError::INVALID_HANDLE)),
    }
}

/// 関数 `api` に渡されたハンドル `handle` の、権利 `right` で触れるプロセス。
///
/// # 契約
/// - 拒む: [`target`] の拒むハンドルは `api` の `Unsupported`
/// - 後: 現在のプロセスの疑似ハンドルは呼んだスレッドのプロセス、他は [`target`] の答え @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32, Right) -> Result<Result<Target, WinError>, End>)]
pub(super) fn target_of(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, right: Right) -> Result<Result<Target, WinError>, End> {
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

#[cfg(kani)]
mod proofs;
