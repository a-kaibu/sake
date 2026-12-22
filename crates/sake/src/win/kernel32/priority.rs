//! スレッドの進め方 (kernel32 の `GetCurrentThread`・`SetThreadPriority`・`GetThreadPriority`・`Sleep`・`SleepEx`・`ResumeThread`・`SwitchToThread`)。
//!
//! SDL 1.2 の音のスレッドは、始めに自分の優先度を THREAD_PRIORITY_HIGHEST にする
//! (guest/semaphore.golden)。sake のスレッドの進め方は優先度で変わらないので、優先度は
//! 覚えて GetThreadPriority に答えるだけ (終わったスレッドもハンドルが残る間は置けて読める。guest/waitmany.golden)。
//! `Sleep` は何も待たない期限つきの待機で、期限まで呼んだスレッドを止める (SDL_Delay)。

use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, CURRENT_PROCESS, CURRENT_THREAD, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object, ThreadRef};
use kome::{Interruptible, WaitMode, WaitStart};

use crate::win::{Pending, Reply, state};
use crate::end::or_limit;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::settings::granted;
use crate::win::kernel32::sync::caller;
use crate::win::kernel32::wait::alerts;

/// スレッドの疑似ハンドルと優先度の関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "ResumeThread", resume_thread),
    api!(Kernel32, "GetCurrentThread", get_current_thread),
    api!(Kernel32, "SetThreadPriority", set_thread_priority),
    api!(Kernel32, "GetThreadPriority", get_thread_priority),
    api!(Kernel32, "Sleep", sleep),
    api!(Kernel32, "SwitchToThread", switch_to_thread),
    api!(Kernel32, "SleepEx", sleep_ex),
];

/// スレッドを問う権利のどちらか (THREAD_QUERY_INFORMATION・THREAD_QUERY_LIMITED_INFORMATION)。
pub(super) const QUERY_ANY: u32 = 0x840;
/// スレッドの設定を変える権利のどちらか (THREAD_SET_INFORMATION・THREAD_SET_LIMITED_INFORMATION)。
pub(super) const SET_ANY: u32 = 0x420;
/// スレッドを止めて動かす権利 (THREAD_SUSPEND_RESUME)。
pub(super) const SUSPEND_RESUME: u32 = 0x2;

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
    /// "Audio" の仕事 (avrt) に入ったスレッドの優先度 13。SetThreadPriority では置けない。
    AudioTask,
    /// THREAD_PRIORITY_TIME_CRITICAL。
    TimeCritical,
}

impl Priority {
    /// 全ての優先度。
    #[cfg(test)]
    pub(in crate::win) const ALL: [Priority; 8] = [Priority::Idle, Priority::Lowest, Priority::BelowNormal, Priority::Normal, Priority::AboveNormal, Priority::Highest, Priority::AudioTask, Priority::TimeCritical];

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
            Priority::AudioTask => 13,
            Priority::TimeCritical => 15,
        };
        value.cast_unsigned()
    }
}

/// ハンドルが `right` のどれかの権利で指すスレッドの ID (疑似ハンドルは呼んだスレッドで、全ての権利を持つ)。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルか、呼んだスレッドの状態が無ければ `End`
/// - 後: 疑似ハンドルなら呼んだスレッド、`right` のどれかを持つスレッドのハンドルならそのスレッド (終わっていても) の ID。権利が無ければ ERROR_ACCESS_DENIED、スレッドでないハンドルか無いハンドルは ERROR_INVALID_HANDLE @test(sake::guests waitmany::the_default_host_matches_windows) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32, u32) -> Result<Result<u32, WinError>, End>)]
pub(super) fn thread_id(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, right: u32) -> Result<Result<u32, WinError>, End> {
    if handle == CURRENT_THREAD {
        return caller(ctx, ctx.thread()).map(Ok);
    }
    let object = ctx.core().handles.get(Handle(handle));
    if matches!(object, Some(Object::ChildThread(_))) {
        return Err(unsupported(api, Kernel32Case::ChildThreadPriority));
    }
    // レジストリのキーのハンドルは測ってある: スレッドでないハンドルと同じ。
    if matches!(object, Some(Object::Key(..))) {
        return Ok(Err(WinError::INVALID_HANDLE));
    }
    Ok(match thread_object(object).map_err(|case| unsupported(api, case))? {
        Some(thread) => granted(thread.access, right).map(|()| thread.id),
        None => Err(WinError::INVALID_HANDLE),
    })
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
/// - 後: 疑似ハンドルかスレッドのハンドルで、決まった優先度なら覚えて TRUE (進め方は変えない。終わったスレッドも、最後のエラーは変えない)。他の優先度は ERROR_INVALID_PARAMETER、使えないハンドルは [`thread_id`] のエラーで FALSE @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn set_thread_priority(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, priority): (u32, u32)) -> Result<Reply, End> {
    let id = match thread_id(ctx, "SetThreadPriority", handle, SET_ANY)? {
        Ok(id) => id,
        Err(error) => return ctx.fail(error, FALSE),
    };
    let Some(priority) = Priority::of(priority) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    ctx.parts().1.records.set_priority(id, priority).ok_or(state("優先度を置くスレッドの記録が無い"))?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: スレッドの記録が無いか、kome の失敗なら `End`
/// - 後: 疑似ハンドルかスレッドのハンドルの優先度 (置いていなければ 0。終わったスレッドも、最後のエラーは変えない)。使えないハンドルは [`thread_id`] のエラーで THREAD_PRIORITY_ERROR_RETURN @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_thread_priority(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    let id = match thread_id(ctx, "GetThreadPriority", handle, QUERY_ANY)? {
        Ok(id) => id,
        Err(error) => return ctx.fail(error, PRIORITY_ERROR),
    };
    let priority = ctx.core().records.priority(id).ok_or(state("優先度を読むスレッドの記録が無い"))?;
    Ok(Reply::Return(priority.word()))
}

/// 時間だけを待つ (Sleep・SleepEx)。割り込みの受け方は `interruptible`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 0 なら直ぐに 0 を返す。INFINITE なら戻らない。他は今から `millis` ミリ秒後の期限まで呼んだスレッドを止めて 0 を返す (最後のエラーは変えない)。待ちを始められなければ直ぐに戻る @test(sake::guests sleepex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, Interruptible) -> Result<Reply, End>)]
fn rest(ctx: &mut Ctx<'_, '_, Kernel32>, millis: u32, interruptible: Interruptible) -> Result<Reply, End> {
    let deadline = crate::win::kernel32::wait::deadline_after(&ctx.core().periods, ctx.now(), millis);
    let thread = ctx.thread();
    match or_limit(ctx.env().kernel.wait(thread, &[], WaitMode::Any, deadline, interruptible))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Sleep)),
        Ok(WaitStart::Done(_)) | Err(_) => Ok(Reply::Return(0)),
    }
}

/// 他に `ready` 本の実行待ちのスレッドがあるときの SwitchToThread の答え。
///
/// # 契約
/// - 後: 一本でもあれば 1、無ければ 0 @kani(switch_answers)
///
/// 篩型で絞らない: 数はどの値でも (0 と比べるだけ)
#[flux_rs::spec(fn(usize) -> u32)]
const fn switched(ready: usize) -> u32 {
    if ready > 0 { 1 } else { 0 }
}

/// `SwitchToThread()`。互換層の関数から戻るスレッドは、いつも同じ優先度の実行待ちの列の後ろへ並ぶので、他に実行待ちがあれば譲る。
///
/// # 契約
/// - 拒む: なし
/// - 後: 他に実行待ちのスレッドがあれば 1 (それへ譲って戻る)、無ければ 0。最後のエラーは変えない @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn switch_to_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(switched(ctx.env().kernel.ready_count())))
}

/// # 契約
/// - 拒む: [`rest`] と同じ
/// - 後: [`rest`] と同じ待ち (戻る値は無い)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`rest`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn sleep(ctx: &mut Ctx<'_, '_, Kernel32>, (millis,): (u32,)) -> Result<Reply, End> {
    rest(ctx, millis, Interruptible::No)
}

/// # 契約
/// - 拒む: [`rest`] と同じ
/// - 後: [`alerts`] の割り込みの受け方の [`rest`]。積まれた APC はいつも無い (sake に APC を積む API が無い) ので、`alertable` は答えを変えない @test(sake::guests sleepex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`rest`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn sleep_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (millis, alertable): (u32, u32)) -> Result<Reply, End> {
    rest(ctx, millis, alerts(alertable))
}

/// スレッドを指すハンドルの指す先。
#[derive(Clone, Copy, Debug)]
pub(in crate::win) enum Aimed {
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
///
/// # 契約
/// - 拒む: 現在のプロセスの疑似ハンドルかレジストリのキーのハンドルなら `Unsupported`
/// - 後: 現在のスレッドの疑似ハンドルは呼んだスレッド、スレッドのハンドルは記録のスレッド (終わっていれば `Exited`、`right` の全てを持たなければ `Forbidden`)、他は `NotThread`
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32, u32) -> Result<Aimed, End>)]
pub(in crate::win) fn aimed(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, right: u32) -> Result<Aimed, End> {
    if handle == CURRENT_THREAD {
        return Ok(Aimed::Live(ctx.thread()));
    }
    if handle == CURRENT_PROCESS {
        return Err(unsupported(api, Kernel32Case::CurrentProcessPseudoHandle));
    }
    match thread_object(ctx.core().handles.get(Handle(handle))).map_err(|case| unsupported(api, case))? {
        Some(thread) if thread.access & right != right => Ok(Aimed::Forbidden),
        Some(thread) => Ok(ctx.core().records.thread(thread.id).map_or(Aimed::Exited, Aimed::Live)),
        None => Ok(Aimed::NotThread),
    }
}

/// ハンドルの指すもの `object` のスレッドの番号と権利。
///
/// # 契約
/// - 拒む: kernel32 の他の DLL のもの (レジストリのキー・デスクトップ・ウィンドウステーション) は Windows で測っていない
/// - 後: スレッドならその番号と権利、他のものと無いハンドルは `None` @kani(thread_objects)
///
/// 篩型で絞らない: 番号はどの値でも (取り出すだけ)
#[flux_rs::spec(fn(Option<Object>) -> Result<Option<ThreadRef>, Kernel32Case>)]
pub(super) const fn thread_object(object: Option<Object>) -> Result<Option<ThreadRef>, Kernel32Case> {
    match object {
        Some(Object::Thread(thread)) => Ok(Some(thread)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Event(_) | Object::File(_) | Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_)) | None => Ok(None),
    }
}

/// # 契約
/// - 拒む: 現在のプロセスの疑似ハンドルとレジストリのキーのハンドルは `Unsupported`。kome の失敗なら `End`
/// - 後: 前の停止の数を返して一つ減らす。止まっていないスレッド (自分の疑似ハンドル・終わったスレッドを含む) は 0 で最後のエラーを変えない。スレッドでないハンドルは ERROR_INVALID_HANDLE、THREAD_SUSPEND_RESUME の無いハンドルは ERROR_ACCESS_DENIED で 0xFFFFFFFF (guest/suspended.golden、guest/procthr.golden の rights) @test(the_suspended_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn resume_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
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

#[cfg(kani)]
mod proofs;
