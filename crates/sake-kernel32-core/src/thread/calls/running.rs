//! スレッドの止め・再開と、譲り (kernel32 の `GetCurrentThread`・`SuspendThread`・`ResumeThread`・`SwitchToThread`) と、
//! スレッドを指すハンドルの指す先。
//!
//! 測った規則は guest/suspended.golden・guest/suspend.golden・guest/procthr.golden の rights。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{Roster, refused};
use crate::cases::Kernel32Case;
use crate::thread::access::{CURRENT_PROCESS, CURRENT_THREAD, thread_object};

/// スレッドを止めて動かす権利 (THREAD_SUSPEND_RESUME)。
pub const SUSPEND_RESUME: u32 = 0x2;

/// 停止の数の上限 (MAXIMUM_SUSPEND_COUNT)。
const MOST: u32 = 127;
/// SuspendThread と ResumeThread の失敗の値。
const FAILED: u32 = u32::MAX;

/// 止め・再開・譲りの関数の触る所。
pub trait Running: Roster {
    /// 呼んだスレッド。
    fn current(&self) -> ThreadId;

    /// スレッド `thread` の停止の数。
    ///
    /// # Errors
    /// kome の失敗。
    fn suspend_count(&mut self, thread: ThreadId) -> Result<u32, Halt>;

    /// スレッド `thread` を止め、前の停止の数を返す。
    ///
    /// # Errors
    /// kome の失敗。
    fn suspend(&mut self, thread: ThreadId) -> Result<u32, Halt>;

    /// 止まっているスレッド `thread` の停止の数を一つ減らし、前の数を返す。
    ///
    /// # Errors
    /// kome の失敗。
    fn unsuspend(&mut self, thread: ThreadId) -> Result<u32, Halt>;

    /// 他の実行待ちのスレッドの数。
    fn ready(&mut self) -> usize;
}

/// スレッドを指すハンドルの指す先。
#[derive(Clone, Copy, Debug)]
pub enum Aimed {
    /// 動いているスレッド (止まっているものも含む)。
    Live(ThreadId),
    /// 終わったスレッド。
    Exited,
    /// 権利の無いスレッドのハンドル。
    Forbidden,
    /// スレッドでないハンドルか、無いハンドル。
    NotThread,
}

/// `right` の権利の全てが要るスレッドの関数に渡されたハンドルの指す先を引く。`current` は呼んだスレッド。
///
/// # 契約
/// - 拒む: 現在のプロセスの疑似ハンドル、子のプロセスのスレッドとレジストリのキーのハンドルは扱わない使い方
/// - 後: 呼んだスレッドの疑似ハンドルは動いている `current`、権利の足りないハンドルは `Forbidden`、記録の無いスレッドは `Exited`、スレッドでないハンドルは `NotThread` @test(a_suspended_thread_resumes) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn aimed(state: &mut dyn Roster, current: ThreadId, handle: Handle, right: u32) -> Result<Aimed, Halt> {
    if handle == CURRENT_THREAD {
        return Ok(Aimed::Live(current));
    }
    if handle == CURRENT_PROCESS {
        return Err(refused(Kernel32Case::PseudoHandle));
    }
    Ok(match thread_object(state.object(handle)).map_err(refused)? {
        Some(thread) if thread.access & right != right => Aimed::Forbidden,
        Some(thread) => state.records().thread(thread.id).map(Aimed::Live).absent(Absent::NotFound, Aimed::Exited),
        None => Aimed::NotThread,
    })
}

/// `GetCurrentThread()`: 呼んだスレッドの疑似ハンドル 0xFFFFFFFE。
///
/// # 契約
/// - 後: 疑似ハンドル @test(a_suspended_thread_resumes) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// なし (形を揃えるための型)。
pub fn get_current_thread(_: &mut dyn Running, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(CURRENT_THREAD.0))
}

/// `SuspendThread(スレッド)`。
///
/// # 契約
/// - 拒む: [`aimed`] の拒むもの
/// - 後: 前の停止の数を返して一つ増やし、最後のエラーを変えない (呼んだスレッド自身なら、再開されてから返る)。数が 127 なら ERROR_SIGNAL_REFUSED、終わったスレッドと THREAD_SUSPEND_RESUME の無いハンドルは ERROR_ACCESS_DENIED、スレッドでないハンドルは ERROR_INVALID_HANDLE で 0xFFFFFFFF @test(a_suspended_thread_resumes) @test(sake::guests suspend::the_default_host_matches_windows) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと kome の失敗。
pub fn suspend_thread(state: &mut dyn Running, (handle,): (Handle,)) -> Result<Answer, Halt> {
    let current = state.current();
    Ok(match aimed(state, current, handle, SUSPEND_RESUME)? {
        Aimed::Live(thread) => {
            if below_limit(state.suspend_count(thread)?) {
                Answer::new(state.suspend(thread)?)
            } else {
                Answer::fail(WinError::SIGNAL_REFUSED, FAILED)
            }
        }
        Aimed::Exited | Aimed::Forbidden => Answer::fail(WinError::ACCESS_DENIED, FAILED),
        Aimed::NotThread => Answer::fail(WinError::INVALID_HANDLE, FAILED),
    })
}

/// 停止の数が `previous` のスレッドをもう一度止められるか。
///
/// # 契約
/// - 後: [`MOST`] より小さいときだけ真 @kani(suspend_limit)
const fn below_limit(previous: u32) -> bool {
    previous < MOST
}

/// `ResumeThread(スレッド)`。
///
/// # 契約
/// - 拒む: [`aimed`] の拒むもの
/// - 後: 前の停止の数を返して一つ減らす。止まっていないスレッド (自分の疑似ハンドル・終わったスレッドを含む) は 0 で最後のエラーを変えない。スレッドでないハンドルは ERROR_INVALID_HANDLE、THREAD_SUSPEND_RESUME の無いハンドルは ERROR_ACCESS_DENIED で 0xFFFFFFFF (guest/suspended.golden、guest/procthr.golden の rights) @test(a_suspended_thread_resumes) @test(sake::translated guest::suspended::the_translated_run_matches_windows)
///
/// # Errors
/// 上の拒むものと kome の失敗。
pub fn resume_thread(state: &mut dyn Running, (handle,): (Handle,)) -> Result<Answer, Halt> {
    let current = state.current();
    Ok(match aimed(state, current, handle, SUSPEND_RESUME)? {
        Aimed::Live(thread) => Answer::new(if state.suspend_count(thread)? == 0 { 0 } else { state.unsuspend(thread)? }),
        Aimed::Exited => Answer::new(0),
        Aimed::Forbidden => Answer::fail(WinError::ACCESS_DENIED, FAILED),
        Aimed::NotThread => Answer::fail(WinError::INVALID_HANDLE, FAILED),
    })
}

/// 他に `ready` 本の実行待ちのスレッドがあるときの SwitchToThread の答え。
///
/// # 契約
/// - 後: 一本でもあれば 1、無ければ 0 @kani(switch_answers)
const fn switched(ready: usize) -> u32 {
    if ready > 0 { 1 } else { 0 }
}

/// `SwitchToThread()`。互換層の関数から戻るスレッドは、いつも同じ優先度の実行待ちの列の後ろへ並ぶので、他に実行待ちがあれば譲る。
///
/// # 契約
/// - 後: 他に実行待ちのスレッドがあれば 1 (それへ譲って戻る)、無ければ 0。最後のエラーは変えない @test(a_suspended_thread_resumes) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// なし (形を揃えるための型)。
pub fn switch_to_thread(state: &mut dyn Running, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(switched(state.ready())))
}
