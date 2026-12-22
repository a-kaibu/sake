//! スレッドの進め方 (kernel32 の `GetCurrentThread`・`SetThreadPriority`・`GetThreadPriority`・`Sleep`・`ResumeThread`)。
//!
//! SDL 1.2 の音のスレッドは、始めに自分の優先度を THREAD_PRIORITY_HIGHEST にする
//! (guest/semaphore.golden)。sake のスレッドの進め方は優先度で変わらないので、優先度は
//! 覚えて GetThreadPriority に答えるだけ (終わったスレッドもハンドルが残る間は置けて読める。guest/waitmany.golden)。
//! `Sleep` は何も待たない期限つきの待機で、期限まで呼んだスレッドを止める (SDL_Delay)。

use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, CURRENT_PROCESS, CURRENT_THREAD, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use kome::{Interruptible, WaitMode, WaitStart};

use crate::win::{Pending, Reply, state};
use crate::end::or_limit;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::sync::caller;

#[cfg(kani)]
mod proofs;

/// スレッドの疑似ハンドルと優先度の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "ResumeThread", resume_thread),
    api!(Kernel32, "GetCurrentThread", get_current_thread),
    api!(Kernel32, "SetThreadPriority", set_thread_priority),
    api!(Kernel32, "GetThreadPriority", get_thread_priority),
    api!(Kernel32, "Sleep", sleep),
];

/// GetThreadPriority の失敗 (THREAD_PRIORITY_ERROR_RETURN)。
const PRIORITY_ERROR: u32 = 0x7FFF_FFFF;

/// スレッドの優先度 (THREAD_PRIORITY_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Priority {
    /// THREAD_PRIORITY_IDLE。
    Idle,
    /// THREAD_PRIORITY_LOWEST。
    Lowest,
    /// THREAD_PRIORITY_BELOW_NORMAL。
    BelowNormal,
    /// THREAD_PRIORITY_NORMAL (作ったスレッドの優先度)。
    Normal,
    /// THREAD_PRIORITY_ABOVE_NORMAL。
    AboveNormal,
    /// THREAD_PRIORITY_HIGHEST。
    Highest,
    /// THREAD_PRIORITY_TIME_CRITICAL。
    TimeCritical,
}

impl Priority {
    /// 全ての優先度。
    #[cfg(test)]
    pub(in crate::win) const ALL: [Priority; 7] = [Priority::Idle, Priority::Lowest, Priority::BelowNormal, Priority::Normal, Priority::AboveNormal, Priority::Highest, Priority::TimeCritical];

    /// ゲストの語 `word` の優先度。
    ///
    /// # 契約
    /// - 拒む: THREAD_PRIORITY_* のどれでもない語なら `None` @kani(thread_priorities_round_trip)
    /// - 後: `word` を [`Priority::word`] に持つ優先度 @kani(thread_priorities_round_trip)
    ///
    /// 篩型で絞らない: 語はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u32) -> Option<Priority>)]
    const fn of(word: u32) -> Option<Priority> {
        match word.cast_signed() {
            -15 => Some(Priority::Idle),
            -2 => Some(Priority::Lowest),
            -1 => Some(Priority::BelowNormal),
            0 => Some(Priority::Normal),
            1 => Some(Priority::AboveNormal),
            2 => Some(Priority::Highest),
            15 => Some(Priority::TimeCritical),
            _ => None,
        }
    }

    /// ゲストへ返す語。
    ///
    /// # 契約
    /// - 後: THREAD_PRIORITY_* の値を符号つきの 32 ビットで表した語 @kani(thread_priorities_round_trip)
    ///
    /// 篩型で絞らない: 語は優先度ごとに決まる (値の対応は Kani が全ての優先度で示す)
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn word(self) -> u32 {
        let value: i32 = match self {
            Priority::Idle => -15,
            Priority::Lowest => -2,
            Priority::BelowNormal => -1,
            Priority::Normal => 0,
            Priority::AboveNormal => 1,
            Priority::Highest => 2,
            Priority::TimeCritical => 15,
        };
        value.cast_unsigned()
    }
}

/// 優先度を扱うハンドルの指すスレッドの ID (疑似ハンドルは呼んだスレッド)。
///
/// # 契約
/// - 拒む: スレッドでないハンドルか無いハンドルなら `Ok(None)`、子のプロセスのスレッドのハンドルか、呼んだスレッドの状態が無ければ `End`
/// - 後: 疑似ハンドルなら呼んだスレッド、スレッドのハンドルならそのスレッド (終わっていても) の ID @test(sake::guests waitmany::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32) -> Result<Option<u32>, End>)]
fn thread_id(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Option<u32>, End> {
    if handle == CURRENT_THREAD {
        return caller(ctx, ctx.thread()).map(Some);
    }
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Thread(id)) => Ok(Some(id)),
        Some(Object::Event(_) | Object::File(_) | Object::ConsoleInput | Object::ConsoleOutput(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::Change(_) | Object::ChildProcess(_) | Object::Token(_) | Object::Section(..) | Object::Snapshot(_) | Object::Key(_)) | None => Ok(None),
        Some(Object::ChildThread(_)) => Err(unsupported(api, Kernel32Case::ChildThreadHandle)),
    }
}

/// # 契約
/// - 拒む: なし
/// - 後: 呼んだスレッドの疑似ハンドル 0xFFFFFFFE
/// - 変える: なし
/// - 失敗: 何も変えない
const fn get_current_thread(_: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(CURRENT_THREAD))
}

/// # 契約
/// - 拒む: スレッドの記録が無いか、kome の失敗なら `End`
/// - 後: 疑似ハンドルかスレッドのハンドルで、決まった優先度なら覚えて TRUE (進め方は変えない。終わったスレッドも、最後のエラーは変えない)。他の優先度は ERROR_INVALID_PARAMETER、スレッドでないハンドルは ERROR_INVALID_HANDLE で FALSE @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn set_thread_priority(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, priority): (u32, u32)) -> Result<Reply, End> {
    let Some(id) = thread_id(ctx, "SetThreadPriority", handle)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    let Some(priority) = Priority::of(priority) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    ctx.parts().1.records.set_priority(id, priority).ok_or(state("優先度を置くスレッドの記録が無い"))?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: スレッドの記録が無いか、kome の失敗なら `End`
/// - 後: 疑似ハンドルかスレッドのハンドルの優先度 (置いていなければ 0。終わったスレッドも、最後のエラーは変えない)。スレッドでないハンドルは ERROR_INVALID_HANDLE で THREAD_PRIORITY_ERROR_RETURN @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_thread_priority(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    let Some(id) = thread_id(ctx, "GetThreadPriority", handle)? else { return ctx.fail(WinError::INVALID_HANDLE, PRIORITY_ERROR) };
    let priority = ctx.core().records.priority(id).ok_or(state("優先度を読むスレッドの記録が無い"))?;
    Ok(Reply::Return(priority.word()))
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
/// - 拒む: 現在のプロセスの疑似ハンドル、子のプロセスのスレッドのハンドルかレジストリのキーのハンドルなら `Unsupported`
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
    let object = ctx.core().handles.get(Handle(handle));
    let thread = object.map_or(Ok(None), |object| thread_of(&object)).map_err(|case| unsupported(api, case))?;
    Ok(thread.map_or(Aimed::NotThread, |id| ctx.core().records.thread(id).map_or(Aimed::Exited, Aimed::Live)))
}

/// ハンドルの指すもの `object` がこのプロセスのスレッドなら、その番号。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドとレジストリのキー (Windows で測っていない) ならその場合
/// - 後: スレッドなら番号、他は `None` @kani(priority_thread_of)
///
/// 篩型で絞らない: 指すものはどの種類でも (種類を見るだけ)
#[flux_rs::spec(fn(&Object) -> Result<Option<u32>, Kernel32Case>)]
const fn thread_of(object: &Object) -> Result<Option<u32>, Kernel32Case> {
    match object {
        Object::Thread(id) => Ok(Some(*id)),
        Object::ChildThread(_) => Err(Kernel32Case::ChildThreadHandle),
        Object::Key(_) => Err(Kernel32Case::RegistryKeyHandle),
        Object::Event(_) | Object::File(_) | Object::ConsoleInput | Object::ConsoleOutput(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::Change(_) | Object::ChildProcess(_) | Object::Token(_) | Object::Section(..) | Object::Snapshot(_) => Ok(None),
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
