//! イベント (kernel32 の `CreateEvent*`・`OpenEvent*`・`SetEvent`・`ResetEvent`・`PulseEvent`)。作る・開く・閉じる規則は
//! [`sake::win::kernel32::named`] にある。

use sake::win::portable::SecurityIn;
use sake::end::End;
use sake::win::Reply;
use sake::win::args::{AccessMask, Ansi, Bool32, Flags, TextIn, Wide};
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_kernel32_core::wait::signals::{Signaling, pulse_event, reset_event, set_event};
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
    api!(Kernel32, "SetEvent", pure(signaling) set_event),
    api!(Kernel32, "ResetEvent", pure(signaling) reset_event),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "PulseEvent", pure(signaling) pulse_event) },
];

/// `CreateEventA`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: 手動か (`manual`)・初めに立つか (`initial`) のイベントの [`named::create_whole`] の答え (名前は既定の ANSI コードページ) @test(sake::guests namedmutex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, Bool32, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn create_event_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, initial, name): (SecurityIn, Bool32, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    crate::named::create_whole(ctx, "CreateEventA", (security, name.into()), Recipe::Event { mode: mode(manual.0 != 0), set: initial.0 != 0 })
}

/// `CreateEventW`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: 手動か (`manual`)・初めに立つか (`initial`) のイベントの [`named::create_whole`] の答え (名前は UTF-16) @test(sake::guests eventw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, Bool32, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn create_event_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, initial, name): (SecurityIn, Bool32, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    crate::named::create_whole(ctx, "CreateEventW", (security, name.into()), Recipe::Event { mode: mode(manual.0 != 0), set: initial.0 != 0 })
}

/// CreateEventEx の旗 `flags` の、初めの状態。
///
/// # 契約
/// - 拒む: CREATE_EVENT_MANUAL_RESET (1) と CREATE_EVENT_INITIAL_SET (2) の外のビットがあれば None
/// - 後: 1 があれば手動、2 があれば初めから立つイベント @kani(event_flags) @test(sake::guests syncex::the_default_host_matches_windows)
const fn flagged(flags: u32) -> Option<Recipe> {
    if flags & !3 != 0 { None } else { Some(Recipe::Event { mode: mode(flags & 1 != 0), set: flags & 2 != 0 }) }
}

/// `CreateEventExA`。
///
/// # 契約
/// - 拒む: [`named::create`] の拒むもの
/// - 後: 旗の誤りは ERROR_INVALID_PARAMETER で NULL、他は [`flagged`] のイベントの [`named::create`] の答え (名前は既定の ANSI コードページ) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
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
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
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
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn open_event_a(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    crate::named::open(ctx, "OpenEventA", Kind::Event, (access, inherit, name.into()))
}

/// `OpenEventW`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: イベントの [`named::open`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn open_event_w(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    crate::named::open(ctx, "OpenEventW", Kind::Event, (access, inherit, name.into()))
}

/// 合図する関数の借りる状態。
pub(crate) fn signaling<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Signaling<'a> {
    let process = ctx.process();
    let (_, core, env) = ctx.parts();
    Signaling { handles: &core.handles, world: env, process }
}

#[cfg(kani)]
mod proofs;
