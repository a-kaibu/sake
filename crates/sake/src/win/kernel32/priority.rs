//! スレッドの進め方 (kernel32 の `GetCurrentThread`・`SetThreadPriority`・`Sleep`・`ResumeThread`)。
//!
//! SDL 1.2 の音のスレッドは、始めに自分の優先度を THREAD_PRIORITY_HIGHEST にする
//! (guest/semaphore.golden)。sake のスレッドの進め方は優先度で変わらないので、優先度は受け入れるだけ。
//! `Sleep` は何も待たない期限つきの待機で、期限まで呼んだスレッドを止める (SDL_Delay)。

use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, CURRENT_PROCESS, CURRENT_THREAD, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use kome::{Interruptible, WaitMode, WaitStart};

use crate::win::{Pending, Reply};
use crate::end::or_limit;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// スレッドの疑似ハンドルと優先度の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "ResumeThread", resume_thread),
    api!(Kernel32, "GetCurrentThread", get_current_thread),
    api!(Kernel32, "SetThreadPriority", set_thread_priority),
    api!(Kernel32, "Sleep", sleep),
];

/// 受け入れる優先度 (THREAD_PRIORITY_IDLE・LOWEST・BELOW_NORMAL・NORMAL・ABOVE_NORMAL・HIGHEST・TIME_CRITICAL)。
const PRIORITIES: [i32; 7] = [-15, -2, -1, 0, 1, 2, 15];

/// # 契約
/// - 拒む: なし
/// - 後: 呼んだスレッドの疑似ハンドル 0xFFFFFFFE
/// - 変える: なし
/// - 失敗: 何も変えない
const fn get_current_thread(_: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(CURRENT_THREAD))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 疑似ハンドルかスレッドのハンドルで、決まった優先度なら TRUE (進め方は変えない)。他の優先度は ERROR_INVALID_PARAMETER、スレッドでないハンドルは ERROR_INVALID_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn set_thread_priority(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, priority): (u32, u32)) -> Result<Reply, End> {
    let thread = handle == CURRENT_THREAD || matches!(ctx.core().handles.get(Handle(handle)), Some(Object::Thread(_)));
    if !thread {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if !PRIORITIES.contains(&priority.cast_signed()) {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 0 なら直ぐに戻る。INFINITE なら戻らない。他は今から `millis` ミリ秒後の期限まで呼んだスレッドを止める (戻る値は無い)。待ちを始められなければ直ぐに戻る
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn sleep(ctx: &mut Ctx<'_, '_, Kernel32>, (millis,): (u32,)) -> Result<Reply, End> {
    let deadline = crate::win::kernel32::wait::deadline_after(&ctx.core().periods, ctx.now(), millis);
    let thread = ctx.thread();
    match or_limit(ctx.env().kernel.wait(thread, &[], WaitMode::Any, deadline, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Wait)),
        Ok(WaitStart::Done(_)) | Err(_) => Ok(Reply::Return(0)),
    }
}

/// スレッドを指すハンドルの指す先。
#[derive(Clone, Copy, Debug)]
pub(in crate::win) enum Aimed {
    /// 動いているスレッド (止まっているものも含む)。
    Live(kome::ThreadId),
    /// 終わったスレッド。
    Exited,
    /// スレッドでないハンドルか、無いハンドル。
    NotThread,
}

/// スレッドの関数に渡されたハンドルの指す先を引く。
///
/// # 契約
/// - 拒む: 現在のプロセスの疑似ハンドルかレジストリのキーのハンドルなら `Unsupported`
/// - 後: 現在のスレッドの疑似ハンドルは呼んだスレッド、スレッドのハンドルは記録のスレッド (終わっていれば `Exited`)、他は `NotThread`
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32) -> Result<Aimed, End>)]
pub(in crate::win) fn aimed(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Aimed, End> {
    if handle == CURRENT_THREAD {
        return Ok(Aimed::Live(ctx.thread()));
    }
    if handle == CURRENT_PROCESS {
        return Err(unsupported(api, Kernel32Case::CurrentProcessPseudoHandle));
    }
    match thread_id(ctx.core().handles.get(Handle(handle))).map_err(|case| unsupported(api, case))? {
        Some(id) => Ok(ctx.core().records.thread(id).map_or(Aimed::Exited, Aimed::Live)),
        None => Ok(Aimed::NotThread),
    }
}

/// ハンドルの指すもの `object` のスレッドの番号。
///
/// # 契約
/// - 拒む: kernel32 の他の DLL のもの (レジストリのキー・デスクトップ・ウィンドウステーション) は Windows で測っていない
/// - 後: スレッドならその番号、他のものと無いハンドルは `None` @kani(thread_objects)
///
/// 篩型で絞らない: 番号はどの値でも (取り出すだけ)
#[flux_rs::spec(fn(Option<Object>) -> Result<Option<u32>, Kernel32Case>)]
pub(super) const fn thread_id(object: Option<Object>) -> Result<Option<u32>, Kernel32Case> {
    match object {
        Some(Object::Thread(id)) => Ok(Some(id)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Event(_) | Object::File(_) | Object::ConsoleInput | Object::ConsoleOutput(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_)) | None => Ok(None),
    }
}

/// # 契約
/// - 拒む: 現在のプロセスの疑似ハンドルとレジストリのキーのハンドルは `Unsupported`。kome の失敗なら `End`
/// - 後: 前の停止の数を返して一つ減らす。止まっていないスレッド (自分の疑似ハンドル・終わったスレッドを含む) は 0 で最後のエラーを変えない。スレッドでないハンドルは ERROR_INVALID_HANDLE で 0xFFFFFFFF (guest/suspended.golden) @test(the_suspended_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn resume_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    match aimed(ctx, "ResumeThread", handle)? {
        Aimed::Live(thread) => match ctx.env().kernel.unsuspend_thread(thread) {
            Ok(previous) => Ok(Reply::Return(previous)),
            Err(kome::Error::Refused(kome::Refusal::NotSuspended)) => Ok(Reply::Return(0)),
            Err(error) => Err(End::from(error)),
        },
        Aimed::Exited => Ok(Reply::Return(0)),
        Aimed::NotThread => ctx.fail(WinError::INVALID_HANDLE, u32::MAX),
    }
}

#[cfg(kani)]
mod proofs;
