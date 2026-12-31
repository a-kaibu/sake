//! スレッドの進め方 (kernel32 の `GetCurrentThread`・`SetThreadPriority`・`GetThreadPriority`・`Sleep`・`SleepEx`・`ResumeThread`・`SwitchToThread`)。
//!
//! SDL 1.2 の音のスレッドは、始めに自分の優先度を THREAD_PRIORITY_HIGHEST にする
//! (guest/semaphore.golden)。sake のスレッドの進め方は優先度で変わらないので、優先度は
//! 覚えて GetThreadPriority に答えるだけ (終わったスレッドもハンドルが残る間は置けて読める。guest/waitmany.golden)。
//! `Sleep` は何も待たない期限つきの待機で、期限まで呼んだスレッドを止める (SDL_Delay)。

#[cfg(kani)]
mod proofs;

use sake_kernel32_core::thread::access::{self, Asking, thread_object};
use sake::win::kernel32::{needs, Kernel32};
use sake::win::kernel32::roster::roster;
use sake_kernel32_core::thread::calls::placing::{get_thread_priority, set_thread_priority};
pub use sake_kernel32_core::thread::access::{QUERY_ANY, SET_ANY};
use sake_num::{Absent, OrAbsent as _};
use sake::win::cases::Kernel32Case;
use sake::win::api::{Api, CURRENT_PROCESS, CURRENT_THREAD, api, unsupported};
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::Reply;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::needs::id_of;

/// スレッドの疑似ハンドルと優先度の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "ResumeThread", portable resume_thread),
    api!(Kernel32, "GetCurrentThread", portable get_current_thread),
    api!(Kernel32, "SetThreadPriority", narrow pure(roster) set_thread_priority),
    api!(Kernel32, "GetThreadPriority", narrow pure(roster) get_thread_priority),
    api!(Kernel32, "SwitchToThread", switch_to_thread),
];

/// スレッドを止めて動かす権利 (THREAD_SUSPEND_RESUME)。
pub const SUSPEND_RESUME: u32 = 0x2;

/// ハンドルが `right` のどれかの権利で指すスレッドの ID (疑似ハンドルは呼んだスレッドで、全ての権利を持つ)。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルか、呼んだスレッドの状態が無ければ `End`
/// - 後: 疑似ハンドルなら呼んだスレッド、`right` のどれかを持つスレッドのハンドルならそのスレッド (終わっていても) の ID。権利が無ければ ERROR_ACCESS_DENIED、スレッドでないハンドルか無いハンドルは ERROR_INVALID_HANDLE @test(sake::guests waitmany::the_default_host_matches_windows) @test(sake::guests procthr::the_default_host_matches_windows)
pub fn thread_id(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, right: u32) -> Result<Result<u32, WinError>, End> {
    access::thread_id(handle, ctx.core().handles.get(handle), Asking { caller: id_of(ctx, ctx.thread())?, right }).map_err(|case| unsupported(api, case))
}

/// 呼んだスレッドの疑似ハンドル 0xFFFFFFFE。
const fn get_current_thread(_: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(CURRENT_THREAD))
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
/// - 後: 他に実行待ちのスレッドがあれば 1 (それへ譲って戻る)、無ければ 0。最後のエラーは変えない @test(sake::guests procthr::the_default_host_matches_windows)
fn switch_to_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(switched(ctx.env().kernel.ready_count())))
}

/// スレッドを指すハンドルの指す先。
#[derive(Clone, Copy, Debug)]
pub enum Aimed {
    /// 動いているスレッド (止まっているものも含む)。
    Live(kome::ThreadId),
    /// 終わったスレッド。
    Exited,
    /// 権利の無いスレッドのハンドル。
    Forbidden,
    /// スレッドでないハンドルか、無いハンドル。
    NotThread,
}

/// `right` の権利の全てが要るスレッドの関数に渡されたハンドルの指す先を引く。
pub fn aimed(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, right: u32) -> Result<Aimed, End> {
    if handle.0 == CURRENT_THREAD {
        return Ok(Aimed::Live(ctx.thread()));
    }
    if handle.0 == CURRENT_PROCESS {
        return Err(unsupported(api, Kernel32Case::PseudoHandle));
    }
    match thread_object(ctx.core().handles.get(handle)).map_err(|case| unsupported(api, case))? {
        Some(thread) if thread.access & right != right => Ok(Aimed::Forbidden),
        Some(thread) => Ok(needs::records(ctx).thread(thread.id).map(Aimed::Live).absent(Absent::NotFound, Aimed::Exited)),
        None => Ok(Aimed::NotThread),
    }
}

/// # 契約
/// - 拒む: 現在のプロセスの疑似ハンドルとレジストリのキーのハンドルは `Unsupported`。kome の失敗なら `End`
/// - 後: 前の停止の数を返して一つ減らす。止まっていないスレッド (自分の疑似ハンドル・終わったスレッドを含む) は 0 で最後のエラーを変えない。スレッドでないハンドルは ERROR_INVALID_HANDLE、THREAD_SUSPEND_RESUME の無いハンドルは ERROR_ACCESS_DENIED で 0xFFFFFFFF (guest/suspended.golden、guest/procthr.golden の rights) @test(sake::translated guest::suspended::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn resume_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    match aimed(ctx, "ResumeThread", handle, SUSPEND_RESUME)? {
        Aimed::Live(thread) => match ctx.env().kernel.unsuspend_thread(thread) {
            Ok(previous) => Ok(Reply::Return(previous)),
            Err(kome::Error::Refused(kome::Refusal::NotSuspended)) => Ok(Reply::Return(0)),
            Err(error) => Err(End::from(error)),
        },
        Aimed::Exited => Ok(Reply::Return(0)),
        Aimed::Forbidden => ctx.fail(WinError::ACCESS_DENIED, u32::MAX),
        Aimed::NotThread => ctx.fail(WinError::INVALID_HANDLE, u32::MAX),
    }
}
