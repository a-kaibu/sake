//! スレッドの優先度と、走らせる CPU の割り当て。
//!
//! 吉里吉里2 は起動の初めに、止めて作ったスレッドを最初の CPU に固めてから動かす。SDL 1.2 の音のスレッドは、始めに自分の
//! 優先度を THREAD_PRIORITY_HIGHEST にする (guest/semaphore.golden)。終わったスレッドもハンドルが残る間は優先度を置けて
//! 読める (guest/waitmany.golden)。

use sake_winapi::args::{Handle, Number, PriorityNumber};
use sake_winapi::error::WinError;
use sake_winapi::portable::AffinityMask;
use sake_winapi::step::{Answer, Halt};

use super::{Roster, access_of, lost, refused};
use crate::cases::Kernel32Case;
use crate::thread::access::{Asking, CURRENT_PROCESS, CURRENT_THREAD, Held, QUERY_ANY, SET_ANY, granted, thread_id, thread_object};
use crate::thread::affinity::{MAXIMUM_PROCESSORS, Mask};
use crate::thread::priority::Priority;
use crate::word::{FALSE, TRUE};

/// GetThreadPriority の失敗 (THREAD_PRIORITY_ERROR_RETURN)。
const PRIORITY_ERROR: u32 = 0x7FFF_FFFF;

/// THREAD_SET_INFORMATION。
const SET_INFORMATION: u32 = 0x20;

/// 権利 `right` のどれかでハンドルが指すスレッドの番号。
fn named(state: &dyn Roster, handle: Handle, right: u32) -> Result<Result<u32, WinError>, Halt> {
    let asking = Asking { caller: state.caller()?, right };
    thread_id(handle, state.object(handle), asking).map_err(refused)
}

/// `SetThreadPriority(スレッド, 優先度)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルは扱わない使い方。スレッドの記録が無ければ内部の障害
/// - 後: 決まった優先度なら覚えて TRUE (進め方は変えない。終わったスレッドも、最後のエラーは変えない)。他の優先度は ERROR_INVALID_PARAMETER、使えないハンドルはそのエラーで FALSE @test(a_priority_is_read_back) @test(sake::guests waitmany::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn set_thread_priority(state: &mut dyn Roster, (handle, priority): (Handle, PriorityNumber)) -> Result<Answer, Halt> {
    let id = match named(state, handle, SET_ANY)? {
        Ok(id) => id,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    let Some(priority) = Priority::of(priority.0) else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)) };
    state.records().set_priority(id, priority).ok_or(lost("優先度を置くスレッドの記録が無い"))?;
    Ok(Answer::new(TRUE))
}

/// `GetThreadPriority(スレッド)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルは扱わない使い方。スレッドの記録が無ければ内部の障害
/// - 後: 置いた優先度 (置いていなければ 0。終わったスレッドも、最後のエラーは変えない)。使えないハンドルはそのエラーで THREAD_PRIORITY_ERROR_RETURN @test(a_priority_is_read_back) @test(sake::guests waitmany::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_thread_priority(state: &mut dyn Roster, (handle,): (Handle,)) -> Result<Answer, Halt> {
    let id = match named(state, handle, QUERY_ANY)? {
        Ok(id) => id,
        Err(error) => return Ok(Answer::fail(error, PRIORITY_ERROR)),
    };
    let priority = state.records().priority(id).ok_or(lost("優先度を読むスレッドの記録が無い"))?;
    Ok(Answer::new(priority.word()))
}

/// `SetThreadAffinityMask(スレッド, マスク)`。
///
/// # 契約
/// - 拒む: 終わったスレッド、現在のプロセスの疑似ハンドル、子のプロセスのスレッドとレジストリのキーのハンドルは扱わない使い方。スレッドの記録が無ければ内部の障害
/// - 後: 動いているスレッド (止まっているもの・自分の疑似ハンドルを含む) に CPU の中でプロセスのマスクと重なるマスクなら、前のマスク (始めはプロセスのマスク) を返して重なる部分を覚え、最後のエラーを変えない。在る CPU の外のビットは読み捨てる。残りが無いマスク (0 を含む) とプロセスのマスクと重ならないマスクは ERROR_INVALID_PARAMETER で 0。スレッドでないハンドルは、マスクに関わらず ERROR_INVALID_HANDLE で 0。前のマスクを問う権利が無ければマスクより先に、置く権利が無ければマスクの後に ERROR_ACCESS_DENIED で 0 (guest/affinity.golden、guest/procthr.golden の rights) @test(a_mask_returns_the_previous_one) @test(sake::translated guest::affinity::the_translated_run_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn set_thread_affinity_mask(state: &mut dyn Roster, (handle, mask): (Handle, AffinityMask)) -> Result<Answer, Halt> {
    let object = state.object(handle);
    let access = access_of(object);
    let id = if handle == CURRENT_THREAD {
        state.caller()?
    } else if handle == CURRENT_PROCESS {
        return Err(refused(Kernel32Case::PseudoHandle));
    } else {
        let Some(thread) = thread_object(object).map_err(refused)? else { return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)) };
        if state.records().thread(thread.id).is_none() {
            return Err(refused(Kernel32Case::EndedThread));
        }
        thread.id
    };
    // 前のマスクを問う権利、マスク、置く権利の順に調べる。
    if let Err(error) = granted(access, QUERY_ANY) {
        return Ok(Answer::fail(error, 0));
    }
    let whole = state.records().fresh().mask();
    let Some(mask) = Mask::existing(mask.0).and_then(|mask| mask.shared(whole)) else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)) };
    if let Err(error) = granted(access, SET_ANY) {
        return Ok(Answer::fail(error, 0));
    }
    let placement = state.records().placement(id).ok_or(lost("動いているスレッドに記録が無い"))?;
    Ok(Answer::new(placement.confine(mask).value()))
}

/// `SetThreadIdealProcessor(スレッド, CPU)`。
///
/// # 契約
/// - 拒む: レジストリのキーか子のプロセスのスレッドのハンドルは扱わない使い方。スレッドの記録が無ければ内部の障害
/// - 後: スレッド (止まっているもの・終わったもの・自分の疑似ハンドルを含む) なら、前の望みの CPU を返して最後のエラーを変えない。割り当てのマスクの中の番号なら覚え、他の 64 までの番号は問うだけ。64 を超える番号は、ハンドルに関わらず ERROR_INVALID_PARAMETER で 0xFFFFFFFF。スレッドでないハンドル (現在のプロセスの疑似ハンドルを含む) は ERROR_INVALID_HANDLE、THREAD_SET_INFORMATION の無いハンドルは ERROR_ACCESS_DENIED で 0xFFFFFFFF (guest/idealproc.golden、guest/procthr.golden の rights) @test(an_ideal_processor_is_returned_next_time) @test(sake::guests idealproc::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn set_thread_ideal_processor(state: &mut dyn Roster, (handle, processor): (Handle, Number)) -> Result<Answer, Halt> {
    if processor.0 > MAXIMUM_PROCESSORS {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, u32::MAX));
    }
    let id = if handle == CURRENT_THREAD {
        state.caller()?
    } else {
        let Some(thread) = thread_object(state.object(handle)).map_err(refused)? else { return Ok(Answer::fail(WinError::INVALID_HANDLE, u32::MAX)) };
        match granted(Held(thread.access), SET_INFORMATION) {
            Ok(()) => thread.id,
            Err(error) => return Ok(Answer::fail(error, u32::MAX)),
        }
    };
    let placement = state.records().placement(id).ok_or(lost("スレッドのハンドルに記録が無い"))?;
    Ok(match placement.prefer(processor.0) {
        Some(previous) => Answer::new(previous),
        None => Answer::fail(WinError::INVALID_PARAMETER, u32::MAX),
    })
}
