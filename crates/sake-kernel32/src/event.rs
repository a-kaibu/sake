//! イベント (kernel32 の `CreateEvent*`・`OpenEvent*`・`SetEvent`・`ResetEvent`・`PulseEvent`)。作る・開く・閉じる規則は
//! [`sake::win::kernel32::named`] にある。

use sake::win::portable::SecurityIn;
use kome::SignalOp;

use sake::end::End;
use sake::win::Reply;
use sake::win::args::{AccessMask, Ansi, Bool32, Flags, TextIn, Wide};
use sake::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object, Signal};
use sake::win::kernel32::Kernel32;
use crate::named::{Recipe, mode};
use sake::win::kernel32::rights::Kind;

/// 関数の表。
pub static APIS: [Api; 9] = [
    api!(Kernel32, "CreateEventA", portable create_event_a),
    api!(Kernel32, "CreateEventW", portable create_event_w),
    api!(Kernel32, "CreateEventExA", create_event_ex_a),
    api!(Kernel32, "CreateEventExW", create_event_ex_w),
    api!(Kernel32, "OpenEventA", open_event_a),
    api!(Kernel32, "OpenEventW", portable open_event_w),
    api!(Kernel32, "SetEvent", portable set_event),
    api!(Kernel32, "ResetEvent", portable reset_event),
    api!(Kernel32, "PulseEvent", pulse_event),
];

/// `CreateEventA`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: 手動か (`manual`)・初めに立つか (`initial`) のイベントの [`named::create_whole`] の答え (名前は既定の ANSI コードページ) @test(sake::guests namedmutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, Bool32, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn create_event_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, initial, name): (SecurityIn, Bool32, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    crate::named::create_whole(ctx, "CreateEventA", (security, name.into()), Recipe::Event { mode: mode(manual.0 != 0), set: initial.0 != 0 })
}

/// `CreateEventW`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: 手動か (`manual`)・初めに立つか (`initial`) のイベントの [`named::create_whole`] の答え (名前は UTF-16) @test(sake::guests eventw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, Bool32, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn create_event_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, initial, name): (SecurityIn, Bool32, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    crate::named::create_whole(ctx, "CreateEventW", (security, name.into()), Recipe::Event { mode: mode(manual.0 != 0), set: initial.0 != 0 })
}

/// CreateEventEx の旗 `flags` の、初めの状態。
///
/// # 契約
/// - 拒む: CREATE_EVENT_MANUAL_RESET (1) と CREATE_EVENT_INITIAL_SET (2) の外のビットがあれば None
/// - 後: 1 があれば手動、2 があれば初めから立つイベント @kani(event_flags) @test(sake::guests syncex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
const fn flagged(flags: u32) -> Option<Recipe> {
    if flags & !3 != 0 { None } else { Some(Recipe::Event { mode: mode(flags & 1 != 0), set: flags & 2 != 0 }) }
}

/// `CreateEventExA`。
///
/// # 契約
/// - 拒む: [`named::create`] の拒むもの
/// - 後: 旗の誤りは ERROR_INVALID_PARAMETER で NULL、他は [`flagged`] のイベントの [`named::create`] の答え (名前は既定の ANSI コードページ) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_event_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, name, flags, access): (SecurityIn, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End> {
    let Some(recipe) = flagged(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    crate::named::create(ctx, "CreateEventExA", (security, name.into()), recipe, access)
}

/// `CreateEventExW`。
///
/// # 契約
/// - 拒む: [`named::create`] の拒むもの
/// - 後: 旗の誤りは ERROR_INVALID_PARAMETER で NULL、他は [`flagged`] のイベントの [`named::create`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_event_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, name, flags, access): (SecurityIn, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End> {
    let Some(recipe) = flagged(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    crate::named::create(ctx, "CreateEventExW", (security, name.into()), recipe, access)
}

/// `OpenEventA`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: イベントの [`named::open`] の答え (名前は既定の ANSI コードページ) @test(sake::guests childproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn open_event_a(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    crate::named::open(ctx, "OpenEventA", Kind::Event, (access, inherit, name.into()))
}

/// `OpenEventW`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: イベントの [`named::open`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn open_event_w(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    crate::named::open(ctx, "OpenEventW", Kind::Event, (access, inherit, name.into()))
}

/// `SetEvent`。
///
/// # 契約
/// - 拒む: [`mark`] の拒むもの
/// - 後: イベントなら印を立てて TRUE で、最後のエラーを変えない。他は [`mark`] の誤り @test(sake::guests resetevent::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`mark`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn set_event(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    mark(ctx, "SetEvent", handle.0, Mark::Set)
}

/// `ResetEvent`。
///
/// # 契約
/// - 拒む: [`mark`] の拒むもの
/// - 後: イベントなら印を下ろして TRUE で、最後のエラーを変えない。他は [`mark`] の誤り @test(sake::guests resetevent::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`mark`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn reset_event(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    mark(ctx, "ResetEvent", handle.0, Mark::Reset)
}

/// `PulseEvent`。
///
/// # 契約
/// - 拒む: [`mark`] の拒むもの
/// - 後: イベントなら今待っているスレッドを (手動なら全て、自動なら一つ) 起こし、印を下ろして TRUE で、最後のエラーを変えない。他は [`mark`] の誤り @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`mark`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn pulse_event(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    mark(ctx, "PulseEvent", handle.0, Mark::Pulse)
}

/// イベントの印の変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    /// 立てる (SetEvent)。
    Set,
    /// 下ろす (ResetEvent)。
    Reset,
    /// 立てて、待っているスレッドを起こしてから下ろす (PulseEvent)。
    Pulse,
}

impl Mark {
    /// kome の合図に順に置く数。
    ///
    /// # 契約
    /// - 後: 立てるなら 1、下ろすなら 0、起こすなら 1 の後に 0 @kani(event_mark_counts) @test(sake::guests syncex::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数の列は表のとおりで、kome はどの数の印も受け取る
    const fn counts(self) -> &'static [u64] {
        match self {
            Mark::Set => &[1],
            Mark::Reset => &[0],
            Mark::Pulse => &[1, 0],
        }
    }
}

/// イベント `handle` の印を `how` にする (`api` は拒むときの名前)。
///
/// # 契約
/// - 拒む: 疑似ハンドルか、レジストリのキーのハンドルか、kome の失敗なら `End`
/// - 後: 状態を変える権利のあるイベントなら印を `how` の数に順に置いて TRUE (最後のエラーは変えない)。権利が無ければ ERROR_ACCESS_DENIED、イベントでなければ ERROR_INVALID_HANDLE で FALSE @test(sake::guests syncex::the_default_host_matches_windows) @test(sake::guests resetevent::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を変えるか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Mark) -> Result<Reply, End>)]
fn mark(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, how: Mark) -> Result<Reply, End> {
    pseudo(api, handle)?;
    let event = match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Event(event)) => event,
        Some(Object::Key(..) | Object::Desktop | Object::Station) => return Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_) | Object::File(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_)) | None => return ctx.fail(WinError::INVALID_HANDLE, FALSE),
    };
    match set(ctx, event, how)? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(error) => ctx.fail(error, FALSE),
    }
}

/// イベント `event` の印を `how` にする。状態を変える権利が無ければ、何も変えずに ERROR_ACCESS_DENIED。
pub(crate) fn set(ctx: &mut Ctx<'_, '_, Kernel32>, event: Signal, how: Mark) -> Result<Result<(), WinError>, End> {
    if let Err(error) = event.rights.changes() {
        return Ok(Err(error));
    }
    let process = ctx.process();
    for count in how.counts() {
        ctx.env().kernel.signal(process, event.object, SignalOp::Set(*count))?;
    }
    Ok(Ok(()))
}

#[cfg(kani)]
mod proofs;
