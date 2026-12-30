//! acmDriverAdd と acmDriverRemove。

use sake_msacm32_core::host::{Object, add_kind, addable};
use sake::win::args::{AcmHandle, Flags, Param};
use super::super::Msacm32;
use super::super::driver::{INVALFLAG, INVALHANDLE, INVALPARAM, NODRIVER, Place, load, put};
use sake_msacm32_core::describe::Text;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake_msacm32_core::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use super::*;

/// 駆動部を足す。
///
/// # 契約
/// - 拒む: 三つ目の全てのプロセスの駆動部は `CrowdedGlobals`。名前で足すこと、ウィンドウへの知らせ、決まりの無い種類の 2 は `UnmeasuredAdd`。書けない出力先と尽きたハンドルは `Unsupported`
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM、知らない旗は MMSYSERR_INVALFLAG (どちらも他を変えない)。他は出力先を NULL に、最後のエラーを 0 にし、NULL の名前は MMSYSERR_NODRIVER、NULL のウィンドウは MMSYSERR_INVALHANDLE、手続きか HINSTANCE が NULL か順位が 0 でなければ MMSYSERR_INVALPARAM、同じ手続きを既に足していれば MMSYSERR_ERROR、他は [`manage::add`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 出力先を書いた後で止まることがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, Text, (Va, Param, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn add(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, kind: Text, (out, instance, param, priority, flags): (Va, Param, Va, Va, Flags)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    if !addable(flags.0) {
        return Ok(Reply::Return(INVALFLAG));
    }
    put(ctx, api, out.get(), 0, 0)?;
    load(ctx)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    match (add_kind(flags.0), param.get()) {
        (ADD_FUNCTION, 1..) if instance.0 != 0 && priority.get() == 0 => {}
        (ADD_NAME, 0) => return Ok(Reply::Return(NODRIVER)),
        (ADD_NOTIFY, 0) => return Ok(Reply::Return(INVALHANDLE)),
        (ADD_NAME | ADD_NOTIFY | ADD_UNKNOWN, _) => return Err(unsupported(api, Msacm32Case::UnmeasuredAdd)),
        _ => return Ok(Reply::Return(INVALPARAM)),
    }
    let global = flags.0 & ADD_GLOBAL != 0;
    let state = &ctx.dll().handles;
    if state.added.values().any(|added| added.whom.procedure == param.get() && added.global == global) {
        return Ok(Reply::Return(ERROR));
    }
    if global && state.globals.len() >= MOST_GLOBALS {
        return Err(unsupported(api, Msacm32Case::CrowdedGlobals));
    }
    let serial = state.adds;
    let others = state.everyone();
    let module = Object::Module.handle(serial).ok_or(unsupported(api, Msacm32Case::DriversRunOut))?;
    ctx.dll_mut().handles.adds = serial.saturating_add(1);
    let whom = Whom { procedure: param.get(), module, owner: instance.0, instance: 0 };
    start(ctx, Operation::Add { serial, whom, global, others, out: out.get(), kind })
}

/// acmDriverAddA。手続きで足す駆動部には文字列の引数が無い。
///
/// # 契約
/// - 拒む: [`add`] の拒むもの
/// - 後: [`add`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (Va, Param, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn acm_driver_add_a(ctx: &mut Ctx<'_, '_, Msacm32>, args: (Va, Param, Va, Va, Flags)) -> Result<Reply, End> {
    add(ctx, "acmDriverAddA", Text::Ansi, args)
}

/// acmDriverAddW。手続きで足す駆動部には文字列の引数が無い。
///
/// # 契約
/// - 拒む: [`add`] の拒むもの
/// - 後: [`add`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (Va, Param, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn acm_driver_add_w(ctx: &mut Ctx<'_, '_, Msacm32>, args: (Va, Param, Va, Va, Flags)) -> Result<Reply, End> {
    add(ctx, "acmDriverAddW", Text::Wide, args)
}

/// acmDriverRemove。
///
/// # 契約
/// - 拒む: Windows に入っている駆動部を外すことは `RemovedBuiltIn`、全てのプロセスの駆動部が二つあるときにそれを外すことは `CrowdedGlobals`、0 と 1 でない旗は `UnmeasuredRemove`
/// - 後: 知らない駆動部は MMSYSERR_INVALHANDLE、開いたままなら最後のエラーを 0 にして MMSYSERR_ALLOCATED、他は [`manage::remove`] の後で MMSYSERR_NOERROR。全てのプロセスの駆動部を外せば他の駆動部へ知らせる @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書いた後で止まることがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Flags)) -> Result<Reply, End>)]
pub(super) fn acm_driver_remove(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, flags): (AcmHandle, Flags)) -> Result<Reply, End> {
    const API: &str = "acmDriverRemove";
    if Place::listed(handle.0).is_some() {
        return Err(unsupported(API, Msacm32Case::RemovedBuiltIn));
    }
    let state = &ctx.dll().handles;
    let found = state.own_listed(handle.0).and_then(|serial| state.added.get(&serial).map(|added| (serial, added.whom, added.global)));
    let Some((serial, whom, global)) = found else { return Ok(Reply::Return(INVALHANDLE)) };
    if flags.0 > 1 {
        return Err(unsupported(API, Msacm32Case::UnmeasuredRemove));
    }
    let used = state.opened_own.values().any(|open| open.serial == serial) || state.flows.values().any(|flow| flow.begun.serial == serial);
    let others = global.then(|| state.everyone().into_iter().filter(|other| *other != whom).collect());
    let crowded = global && state.globals.len() >= MOST_GLOBALS;
    ctx.set_last_error(WinError::SUCCESS)?;
    if used {
        return Ok(Reply::Return(ALLOCATED));
    }
    if crowded {
        return Err(unsupported(API, Msacm32Case::CrowdedGlobals));
    }
    start(ctx, Operation::Remove { serial, whom, others })
}
