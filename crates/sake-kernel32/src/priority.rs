//! スレッドの進め方 (kernel32 の `GetCurrentThread`・`SetThreadPriority`・`GetThreadPriority`・`Sleep`・`SleepEx`・`ResumeThread`・`SwitchToThread`)。
//!
//! SDL 1.2 の音のスレッドは、始めに自分の優先度を THREAD_PRIORITY_HIGHEST にする
//! (guest/semaphore.golden)。sake のスレッドの進め方は優先度で変わらないので、優先度は
//! 覚えて GetThreadPriority に答えるだけ (終わったスレッドもハンドルが残る間は置けて読める。guest/waitmany.golden)。
//! `Sleep` は何も待たない期限つきの待機で、期限まで呼んだスレッドを止める (SDL_Delay)。

#[cfg(kani)]
mod proofs;

use sake::win::kernel32::{needs, Kernel32};
use sake_kernel32_core::thread::priority::Priority;
use sake_num::{Absent, OrAbsent as _};
use sake::win::args::PriorityNumber;
use sake::win::cases::Kernel32Case;
use sake::win::api::{Api, CURRENT_PROCESS, CURRENT_THREAD, FALSE, TRUE, api, unsupported};
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object, ThreadRef};
use sake::win::{Reply, state};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::settings::{Held, granted};
use sake::win::kernel32::needs::id_of;

/// スレッドの疑似ハンドルと優先度の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "ResumeThread", portable resume_thread),
    api!(Kernel32, "GetCurrentThread", portable get_current_thread),
    api!(Kernel32, "SetThreadPriority", set_thread_priority),
    api!(Kernel32, "GetThreadPriority", get_thread_priority),
    api!(Kernel32, "SwitchToThread", switch_to_thread),
];

/// スレッドを問う権利のどちらか (THREAD_QUERY_INFORMATION・THREAD_QUERY_LIMITED_INFORMATION)。
pub const QUERY_ANY: u32 = 0x840;

/// スレッドの設定を変える権利のどちらか (THREAD_SET_INFORMATION・THREAD_SET_LIMITED_INFORMATION)。
pub const SET_ANY: u32 = 0x420;

/// スレッドを止めて動かす権利 (THREAD_SUSPEND_RESUME)。
pub const SUSPEND_RESUME: u32 = 0x2;

/// GetThreadPriority の失敗 (THREAD_PRIORITY_ERROR_RETURN)。
const PRIORITY_ERROR: u32 = 0x7FFF_FFFF;

/// ハンドルが `right` のどれかの権利で指すスレッドの ID (疑似ハンドルは呼んだスレッドで、全ての権利を持つ)。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルか、呼んだスレッドの状態が無ければ `End`
/// - 後: 疑似ハンドルなら呼んだスレッド、`right` のどれかを持つスレッドのハンドルならそのスレッド (終わっていても) の ID。権利が無ければ ERROR_ACCESS_DENIED、スレッドでないハンドルか無いハンドルは ERROR_INVALID_HANDLE @test(sake::guests waitmany::the_default_host_matches_windows) @test(sake::guests procthr::the_default_host_matches_windows)
pub fn thread_id(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, right: u32) -> Result<Result<u32, WinError>, End> {
    if handle.0 == CURRENT_THREAD {
        return id_of(ctx, ctx.thread()).map(Ok);
    }
    let object = ctx.core().handles.get(handle);
    if matches!(object, Some(Object::ChildThread(_))) {
        return Err(unsupported(api, Kernel32Case::ChildThreadHandle));
    }
    // レジストリのキーのハンドルは測ってある: スレッドでないハンドルと同じ。
    if matches!(object, Some(Object::Key(..))) {
        return Ok(Err(WinError::INVALID_HANDLE));
    }
    Ok(match thread_object(object).map_err(|case| unsupported(api, case))? {
        Some(thread) => granted(Held(thread.access), right).map(|()| thread.id),
        None => Err(WinError::INVALID_HANDLE),
    })
}

/// 呼んだスレッドの疑似ハンドル 0xFFFFFFFE。
const fn get_current_thread(_: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(CURRENT_THREAD))
}

/// # 契約
/// - 拒む: スレッドの記録が無いか、kome の失敗なら `End`
/// - 後: 疑似ハンドルかスレッドのハンドルで、決まった優先度なら覚えて TRUE (進め方は変えない。終わったスレッドも、最後のエラーは変えない)。他の優先度は ERROR_INVALID_PARAMETER、使えないハンドルは [`thread_id`] のエラーで FALSE @test(sake::guests waitmany::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, PriorityNumber)) -> Result<Reply, End>)]
fn set_thread_priority(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, priority): (Handle, PriorityNumber)) -> Result<Reply, End> {
    let id = match thread_id(ctx, "SetThreadPriority", handle, SET_ANY)? {
        Ok(id) => id,
        Err(error) => return ctx.fail(error, FALSE),
    };
    let Some(priority) = Priority::of(priority.0) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    needs::records_mut(ctx).set_priority(id, priority).ok_or(state("優先度を置くスレッドの記録が無い"))?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: スレッドの記録が無いか、kome の失敗なら `End`
/// - 後: 疑似ハンドルかスレッドのハンドルの優先度 (置いていなければ 0。終わったスレッドも、最後のエラーは変えない)。使えないハンドルは [`thread_id`] のエラーで THREAD_PRIORITY_ERROR_RETURN @test(sake::guests waitmany::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn get_thread_priority(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    let id = match thread_id(ctx, "GetThreadPriority", handle, QUERY_ANY)? {
        Ok(id) => id,
        Err(error) => return ctx.fail(error, PRIORITY_ERROR),
    };
    let priority = needs::records(ctx).priority(id).ok_or(state("優先度を読むスレッドの記録が無い"))?;
    Ok(Reply::Return(priority.word()))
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

/// ハンドルの指すもの `object` のスレッドの番号と権利。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドと、kernel32 の他の DLL のもの (レジストリのキー・デスクトップ・ウィンドウステーション) は Windows で測っていない
/// - 後: スレッドならその番号と権利、他のものと無いハンドルは `None` @kani(thread_objects)
pub(super) const fn thread_object(object: Option<Object>) -> Result<Option<ThreadRef>, Kernel32Case> {
    match object {
        Some(Object::Thread(thread)) => Ok(Some(thread)),
        Some(Object::ChildThread(_)) => Err(Kernel32Case::ChildThreadHandle),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Event(_) | Object::File(_) | Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_)) | None => Ok(None),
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
