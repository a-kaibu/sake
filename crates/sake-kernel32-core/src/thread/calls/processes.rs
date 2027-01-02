//! プロセスのハンドルを取る関数の相手の選び方と、プロセスの CPU の割り当て (kernel32 の `GetProcessAffinityMask`・
//! `SetProcessAffinityMask`)。

pub mod ending;
pub mod inquiry;
pub mod jobs;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::ProcessId;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault, Va};
use sake_winapi::portable::{AffinityMask, Encoded, WordOut};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::handles::Object;
use crate::thread::access::CURRENT_PROCESS;
use crate::thread::affinity::{Mask, PROCESSORS};
use crate::word::{FALSE, TRUE};

/// PROCESS_TERMINATE。
const TERMINATE: u32 = 0x1;

/// PROCESS_SET_INFORMATION。
const SET_INFORMATION: u32 = 0x200;

/// PROCESS_QUERY_INFORMATION。
const QUERY_INFORMATION: u32 = 0x400;

/// PROCESS_SET_QUOTA。
const SET_QUOTA: u32 = 0x100;

/// PROCESS_QUERY_LIMITED_INFORMATION。
const QUERY_LIMITED_INFORMATION: u32 = 0x1000;

/// 関数がプロセスのハンドルに求める権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Right {
    /// PROCESS_QUERY_INFORMATION。
    Query,
    /// PROCESS_SET_INFORMATION。
    Set,
    /// PROCESS_TERMINATE。
    Terminate,
    /// PROCESS_QUERY_INFORMATION か PROCESS_QUERY_LIMITED_INFORMATION。
    Limited,
    /// PROCESS_SET_QUOTA。
    Quota,
    /// デバッガを聞く PROCESS_QUERY_INFORMATION。
    Debug,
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
/// - 後: 子のプロセスと、`right` のある自分のプロセスはそのプロセス。`Query` のほかの権利の無いハンドルは ERROR_ACCESS_DENIED (guest/procinfo.golden の 100 番台)、プロセスでないハンドルと無いハンドルは ERROR_INVALID_HANDLE @kani(queried_processes) @kani(terminated_processes) @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub const fn target(object: Option<Object>, right: Right) -> Result<Result<Target, WinError>, Kernel32Case> {
    match object {
        Some(Object::ChildProcess(child)) => Ok(Ok(Target::Child(child.process))),
        Some(Object::Process(access)) => {
            let (needed, refused) = match right {
                Right::Query => (QUERY_INFORMATION, Err(Kernel32Case::WithoutQueryInformation)),
                Right::Set => (SET_INFORMATION, Ok(Err(WinError::ACCESS_DENIED))),
                Right::Terminate => (TERMINATE, Ok(Err(WinError::ACCESS_DENIED))),
                Right::Limited => (QUERY_INFORMATION | QUERY_LIMITED_INFORMATION, Ok(Err(WinError::ACCESS_DENIED))),
                Right::Quota => (SET_QUOTA, Ok(Err(WinError::ACCESS_DENIED))),
                Right::Debug => (QUERY_INFORMATION, Ok(Err(WinError::ACCESS_DENIED))),
            };
            if access & needed != 0 { Ok(Ok(Target::Own)) } else { refused }
        }
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Event(_) | Object::File(_) | Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_) | Object::Shared(_)) | None => Ok(Err(WinError::INVALID_HANDLE)),
    }
}

/// プロセスの割り当ての関数の触る所。
pub trait Processes {
    /// ハンドル `handle` の指すもの。
    fn object(&self, handle: Handle) -> Option<Object>;

    /// 呼んだスレッドのプロセス。
    fn own(&self) -> ProcessId;

    /// プロセス `process` が終わっていれば終了の符号。
    ///
    /// # Errors
    /// プロセスの状態が無い内部の障害。
    fn exit_code(&self, process: ProcessId) -> Result<Option<u32>, Halt>;

    /// プロセス `process` の割り当てのマスク。
    ///
    /// # Errors
    /// プロセスの状態が無い内部の障害。
    fn affinity(&self, process: ProcessId) -> Result<Mask, Halt>;

    /// プロセス `process` と、その全てのスレッドのマスクを `mask` にする。
    ///
    /// # Errors
    /// プロセスの状態が無い内部の障害。
    fn confine(&mut self, process: ProcessId, mask: Mask) -> Result<(), Halt>;

    /// 呼んだプロセスのメモリ。
    fn guest(&mut self) -> Guest<'_>;
}

/// ハンドル `handle` の、権利 `right` で触れるプロセスの番号。
fn chosen(state: &dyn Processes, handle: Handle, right: Right) -> Result<Result<ProcessId, WinError>, Halt> {
    if handle == CURRENT_PROCESS {
        return Ok(Ok(state.own()));
    }
    let target = target(state.object(handle), right).map_err(|case| Halt::Refused(case.into()))?;
    Ok(target.map(|target| match target {
        Target::Own => state.own(),
        Target::Child(process) => process,
    }))
}

/// 出力先 `at` へ `bytes` を書く。書けなければ扱わない使い方。
fn put(guest: &mut Guest<'_>, at: Va, bytes: &Encoded) -> Result<(), Halt> {
    guest.write(at, bytes).or_fault()?.map_err(|_| Halt::Refused(Kernel32Case::UnwritableOut.into()))
}

/// `GetProcessAffinityMask(プロセス, プロセスのマスクの出力先, システムのマスクの出力先)`。
///
/// # 契約
/// - 拒む: [`target`] の拒むハンドルと、書けない出力先は扱わない使い方
/// - 後: 現在のプロセスの疑似ハンドル・開いたプロセス・子のプロセス (終わったものも) のハンドルなら、プロセスのマスクとシステムのマスク ([`PROCESSORS`]) を書いて TRUE で最後のエラーを変えない。他のハンドル (スレッドの疑似ハンドル・閉じたハンドルを含む) は ERROR_INVALID_HANDLE で FALSE、出力先は書かない (guest/affinity.golden) @test(masks_are_asked_and_set) @test(sake::translated guest::affinity::the_translated_run_matches_windows) @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
/// - 失敗: 変えうる メモリ — 一つ目のマスクを書いた後で止まる
///
/// # Errors
/// 上の拒むもの。
pub fn get_process_affinity_mask(state: &mut dyn Processes, (handle, process_out, system_out): (Handle, WordOut, WordOut)) -> Result<Answer, Halt> {
    let process = match chosen(state, handle, Right::Query)? {
        Ok(process) => process,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    let mask = state.affinity(process)?.value();
    let mut guest = state.guest();
    put(&mut guest, process_out.at(), &process_out.encoded(mask))?;
    put(&mut guest, system_out.at(), &system_out.encoded(PROCESSORS))?;
    Ok(Answer::new(TRUE))
}

/// `SetProcessAffinityMask(プロセス, マスク)`。
///
/// # 契約
/// - 拒む: [`target`] の拒むハンドルは扱わない使い方。状態の無いプロセスは内部の障害
/// - 後: 0 のマスクは ERROR_INVALID_PARAMETER、プロセスでないハンドルは ERROR_INVALID_HANDLE、PROCESS_SET_INFORMATION の無いハンドルは ERROR_ACCESS_DENIED、[`PROCESSORS`] の外のビットを含むマスクは ERROR_INVALID_PARAMETER、終わった子は ERROR_ACCESS_DENIED の順に調べて FALSE で何も変えない。他はプロセスと全てのスレッドのマスクを `mask` にして TRUE で、最後のエラーを変えない @test(masks_are_asked_and_set) @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn set_process_affinity_mask(state: &mut dyn Processes, (handle, mask): (Handle, AffinityMask)) -> Result<Answer, Halt> {
    if mask.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let process = match chosen(state, handle, Right::Set)? {
        Ok(process) => process,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    let Some(mask) = u32::try_from(mask.0).ok().and_then(Mask::of) else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)) };
    if process != state.own() && state.exit_code(process)?.is_some() {
        return Ok(Answer::fail(WinError::ACCESS_DENIED, FALSE));
    }
    state.confine(process, mask)?;
    Ok(Answer::new(TRUE))
}
