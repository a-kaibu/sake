//! プロセスのハンドルでプロセスを調べて変える関数 (kernel32 の `GetProcessWorkingSetSize`・`SetProcessWorkingSetSize`・
//! `QueryFullProcessImageNameA`・`W`・`CheckRemoteDebuggerPresent`・`GetProcessIdOfThread`)。
//!
//! Windows の CI で測った規則 (guest/procinfo.golden):
//!
//! - ワーキングセットの大きさを問うのは PROCESS_QUERY_INFORMATION か LIMITED、変えるのは PROCESS_SET_QUOTA、道筋は
//!   問うのと同じ、デバッガの有無は PROCESS_QUERY_INFORMATION が要る。無ければ ERROR_ACCESS_DENIED。
//! - 大きさの決まりは [`resized`]。
//! - 道筋は、大きさが名前の長さ以下なら何も書かず ERROR_INSUFFICIENT_BUFFER。収まれば 0 で終わる名前を書き、大きさを
//!   長さにする。旗の 1 は `\Device\HarddiskVolume1` の形 (C: のドライブ)、0 と 1 の他は ERROR_INVALID_PARAMETER。

use kome::ProcessId;
use sake_winapi::args::{Flags, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::{Processes, Right, chosen, put};
use crate::handles::Object;
use crate::process::working::{Change, Limits, WorkingCase, resized};
use crate::thread::access::{Asking, CURRENT_THREAD, QUERY_ANY, thread_id};
use crate::word::{FALSE, TRUE};

#[cfg(test)]
mod tests;

/// `\Device\HarddiskVolume1` が指すドライブ。
const SYSTEM_DRIVE: &str = "C:";
/// C: のドライブのデバイスの名前。
const SYSTEM_DEVICE: &str = r"\Device\HarddiskVolume1";

/// プロセスを調べる関数の触る所。
pub trait Inspected: Processes {
    /// 呼んだスレッドの番号。
    ///
    /// # Errors
    /// 呼んだスレッドの状態が無い内部の障害。
    fn caller(&self) -> Result<u32, Halt>;

    /// プロセス `process` の実行ファイルの道筋と、その ANSI のバイト。回収したプロセスは `None`。
    fn image(&self, process: ProcessId) -> Option<(&str, &[u8])>;

    /// プロセス `process` のワーキングセットの大きさ。回収したプロセスは `None`。
    fn limits(&self, process: ProcessId) -> Option<Limits>;

    /// プロセス `process` のワーキングセットの大きさを置く。回収したプロセスは `false`。
    fn set_limits(&mut self, process: ProcessId, limits: Limits) -> bool;

    /// 呼んだプロセスのゲストに見せる番号。
    fn pid(&self) -> u32;

    /// 番号が `thread` の動いているスレッドのプロセスの、ゲストに見せる番号。
    fn pid_of_thread(&self, thread: u32) -> Option<u32>;

    /// プロセス `process` のゲストに見せる番号。回収したプロセスは `None`。
    fn pid_of(&self, process: ProcessId) -> Option<u32>;
}

fn refused(case: WorkingCase) -> Halt {
    Halt::Refused(case.into())
}

/// 終わった子のプロセスでないことを確かめる。
fn alive(state: &dyn Inspected, process: ProcessId) -> Result<(), Halt> {
    if process != state.own() && state.exit_code(process)?.is_some() {
        return Err(refused(WorkingCase::ExitedProcess));
    }
    Ok(())
}

/// `GetProcessWorkingSetSize(プロセス, 最小の出力先, 最大の出力先)`。
///
/// # 契約
/// - 拒む: 書けない出力先、終わった子、[`super::target`] の拒むハンドルは扱わない使い方
/// - 後: 大きさを書いて TRUE。権利が無ければ ERROR_ACCESS_DENIED、プロセスでなければ ERROR_INVALID_HANDLE で何も書かない @test(sizes_are_asked_and_set) @test(sake::guests procinfo::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_process_working_set_size(state: &mut dyn Inspected, (handle, least, most): (Handle, WordOut, WordOut)) -> Result<Answer, Halt> {
    let process = match chosen(state, handle, Right::Limited)? {
        Ok(process) => process,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    alive(state, process)?;
    let limits = state.limits(process).ok_or_else(|| refused(WorkingCase::ExitedProcess))?;
    let mut guest = state.guest();
    put(&mut guest, least.at(), &least.encoded(limits.least))?;
    put(&mut guest, most.at(), &most.encoded(limits.most))?;
    Ok(Answer::new(TRUE))
}

/// `SetProcessWorkingSetSize(プロセス, 最小, 最大)`。
///
/// # 契約
/// - 拒む: 終わった子、[`resized`] の拒む大きさ、[`super::target`] の拒むハンドル、使えないハンドルと誤った大きさの組は扱わない使い方
/// - 後: 使えないハンドルはそのエラー、誤った大きさは ERROR_INVALID_PARAMETER で何も変えない。他は [`resized`] の大きさにして TRUE @test(sizes_are_asked_and_set) @test(sake::guests procinfo::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn set_process_working_set_size(state: &mut dyn Inspected, (handle, least, most): (Handle, Number, Number)) -> Result<Answer, Halt> {
    let change = resized(Limits { least: least.0, most: most.0 }).map_err(refused)?;
    let process = match chosen(state, handle, Right::Quota)? {
        Ok(_) if change == Change::Invalid => return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
        Ok(process) => process,
        Err(_) if change == Change::Invalid => return Err(refused(WorkingCase::BadHandleAndSize)),
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    alive(state, process)?;
    if let Change::To(limits) = change
        && !state.set_limits(process, limits)
    {
        return Err(refused(WorkingCase::ExitedProcess));
    }
    Ok(Answer::new(TRUE))
}

/// 道筋の文字の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Width {
    Narrow,
    Wide,
}

/// 名前のバイト (0 を含まない) と、その文字の数。
fn name_of(path: &str, ansi: &[u8], width: Width, native: bool) -> Result<(Vec<u8>, usize), Halt> {
    let (prefix, path, ansi) = if native {
        let (Some(rest), Some(narrow)) = (path.strip_prefix(SYSTEM_DRIVE), ansi.get(SYSTEM_DRIVE.len()..)) else {
            return Err(refused(WorkingCase::DeviceOfOtherDrive));
        };
        (SYSTEM_DEVICE, rest, narrow)
    } else {
        ("", path, ansi)
    };
    Ok(match width {
        Width::Narrow => {
            let bytes: Vec<u8> = prefix.bytes().chain(ansi.iter().copied()).collect();
            let length = bytes.len();
            (bytes, length)
        }
        Width::Wide => {
            let units: Vec<u16> = prefix.encode_utf16().chain(path.encode_utf16()).collect();
            (units.iter().flat_map(|unit| unit.to_le_bytes()).collect(), units.len())
        }
    })
}

fn full_name(state: &mut dyn Inspected, width: Width, (handle, flags, buffer, size): (Handle, Flags, Va, Va)) -> Result<Answer, Halt> {
    let chosen = chosen(state, handle, Right::Limited)?;
    let native = match flags.0 {
        0 => false,
        1 => true,
        _ if chosen.is_ok() => return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
        _ => return Err(refused(WorkingCase::BadHandleAndSize)),
    };
    let process = match chosen {
        Ok(process) => process,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    alive(state, process)?;
    let (path, ansi) = state.image(process).ok_or_else(|| refused(WorkingCase::ExitedProcess))?;
    let (mut bytes, length) = name_of(path, ansi, width, native)?;
    let mut guest = state.guest();
    let [room] = guest.words(size)?;
    if sake_num::host_len(room) <= length {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, FALSE));
    }
    bytes.resize(bytes.len().saturating_add(if width == Width::Wide { 2 } else { 1 }), 0);
    guest.write(buffer, &bytes)?;
    let length = u32::try_from(length).map_err(|_| refused(WorkingCase::NameTooLong))?;
    guest.write(size, &length.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `QueryFullProcessImageNameA(プロセス, 旗, 入れ物, 大きさの入出力)`。
///
/// # 契約
/// - 拒む: 終わった子、C: の外の道筋のデバイスの形、読み書きできない引数は扱わない使い方
/// - 後: モジュールの説明の通り @test(a_name_fits_or_nothing_is_written) @test(sake::guests procinfo::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn query_full_process_image_name_a(state: &mut dyn Inspected, args: (Handle, Flags, Va, Va)) -> Result<Answer, Halt> {
    full_name(state, Width::Narrow, args)
}

/// `QueryFullProcessImageNameW(プロセス, 旗, 入れ物, 大きさの入出力)`。
///
/// # 契約
/// - 拒む: [`query_full_process_image_name_a`] と同じ
/// - 後: UTF-16 で [`query_full_process_image_name_a`] と同じ @test(a_name_fits_or_nothing_is_written)
///
/// # Errors
/// 上の拒むもの。
pub fn query_full_process_image_name_w(state: &mut dyn Inspected, args: (Handle, Flags, Va, Va)) -> Result<Answer, Halt> {
    full_name(state, Width::Wide, args)
}

/// `CheckRemoteDebuggerPresent(プロセス, 答えの出力先)`。sake のプロセスにデバッガは付かない。
///
/// # 契約
/// - 拒む: 終わった子と書けない出力先は扱わない使い方
/// - 後: プロセスか出力先が 0 なら ERROR_INVALID_PARAMETER、使えないハンドルはそのエラーで何も書かない。他は 0 を書いて TRUE @test(a_debugger_is_never_present) @test(sake::guests procinfo::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn check_remote_debugger_present(state: &mut dyn Inspected, (handle, out): (Handle, Va)) -> Result<Answer, Halt> {
    if handle.0 == 0 || out.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let process = match chosen(state, handle, Right::Debug)? {
        Ok(process) => process,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    alive(state, process)?;
    state.guest().write(out, &FALSE.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `GetProcessIdOfThread(スレッド)`。
///
/// # 契約
/// - 拒む: 終わったスレッドと、[`thread_id`] の拒むハンドルは扱わない使い方
/// - 後: スレッドのプロセスの番号で、最後のエラーを変えない。使えないハンドルはそのエラーで 0 @test(a_thread_names_its_process) @test(sake::guests procinfo::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_process_id_of_thread(state: &mut dyn Inspected, (thread,): (Handle,)) -> Result<Answer, Halt> {
    if thread == CURRENT_THREAD {
        return Ok(Answer::new(state.pid()));
    }
    if let Some(Object::ChildThread(child)) = state.object(thread) {
        return state.pid_of(child.process).map(Answer::new).ok_or_else(|| refused(WorkingCase::ExitedProcess));
    }
    let asking = Asking { caller: state.caller()?, right: QUERY_ANY };
    match thread_id(thread, state.object(thread), asking).map_err(|case| Halt::Refused(case.into()))? {
        Ok(id) => state.pid_of_thread(id).map(Answer::new).ok_or_else(|| refused(WorkingCase::ExitedThread)),
        Err(error) => Ok(Answer::fail(error, 0)),
    }
}
