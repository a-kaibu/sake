//! acmDriver の関数。

use sake::win::args::{AcmHandle, Flags, Param};
use super::super::{Msacm32, Next, own};
use sake_msacm32_core::host::Object;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake_msacm32_core::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf;
use super::*;

/// acmGetVersion。
///
/// # 契約
/// - 後: 5.0 (0x05000000)。最後のエラーは変えない @test(sake::guests dxsound::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, ()) -> Result<Reply, End>)]
pub(super) const fn acm_get_version(_ctx: &mut Ctx<'_, '_, Msacm32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(VERSION))
}

/// acmDriverEnum。使えなくした駆動部は無いので、ACM_DRIVERENUMF_DISABLED は並びを変えない。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 呼び返しが NULL なら MMSYSERR_INVALPARAM、知らない旗は MMSYSERR_INVALFLAG (どちらも最後のエラーは変えない)、他はこのプロセスだけの駆動部 (ACM_DRIVERENUMF_NOLOCAL なら除く)、[`every`]、全てのプロセスの駆動部の順に呼び返しを呼ぶ @test(sake::guests acmuser::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (Va, Param, Flags)) -> Result<Reply, End>)]
pub(super) fn acm_driver_enum(ctx: &mut Ctx<'_, '_, Msacm32>, (target, instance, flags): (Va, Param, Flags)) -> Result<Reply, End> {
    if target.get() == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    if flags.0 & !(ENUM_NO_LOCAL | ENUM_DISABLED) != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    load(ctx)?;
    if let Some(reply) = own::refresh(ctx, own::Refreshed::Enum { target: target.get(), instance: instance.0, flags: flags.0 })? {
        return Ok(reply);
    }
    listed(ctx, target.get(), instance.0, flags.0)
}

/// 今の並びの全ての駆動部で、呼び返し `target` を呼び始める。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: このプロセスだけの駆動部 (`flags` に ACM_DRIVERENUMF_NOLOCAL があれば除く)、[`every`]、全てのプロセスの駆動部の順の [`enumerate`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, u32) -> Result<Reply, End>)]
pub(crate) fn listed(ctx: &mut Ctx<'_, '_, Msacm32>, target: u32, instance: u32, flags: u32) -> Result<Reply, End> {
    let state = &ctx.dll().handles;
    let mut rest = if flags & ENUM_NO_LOCAL == 0 { state.own_ids(false) } else { Vec::new() };
    for (place, driver) in every() {
        rest.push((Object::Driver.handle(place.0).ok_or(sake::win::state("駆動部の番号"))?, driver.support()));
    }
    rest.extend(state.own_ids(true));
    enumerate(ctx, target, instance, rest)
}

/// 残りの駆動部 `rest` (HACMDRIVERID と fdwSupport) の初めで呼び返し `target` を呼ぶ。もう無ければ列挙を終える。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 駆動部があれば (HACMDRIVERID、`instance`、fdwSupport) の呼び返し、無ければ最後のエラーを 0 にして MMSYSERR_NOERROR @test(sake::guests dxsound::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, Vec<(u32, u32)>) -> Result<Reply, End>)]
pub(super) fn enumerate(ctx: &mut Ctx<'_, '_, Msacm32>, target: u32, instance: u32, mut rest: Vec<(u32, u32)>) -> Result<Reply, End> {
    if rest.is_empty() {
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(NOERROR));
    }
    let (id, support) = rest.remove(0);
    let args = vec![Arg::Value(id), Arg::Value(instance), Arg::Value(support)];
    Ok(leaf::call(ctx, target, args, &Next::Enum { target, instance, rest }))
}

/// acmDriverEnum の呼び返しが `result` を返した。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 0 なら列挙を終え、他は次の駆動部 @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる @test(sake::guests dxsound::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, Vec<(u32, u32)>, u32) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, Msacm32>, target: u32, instance: u32, rest: Vec<(u32, u32)>, result: u32) -> Result<Reply, End> {
    enumerate(ctx, target, instance, if result == 0 { Vec::new() } else { rest })
}

/// acmDriverID。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 知らないハンドルは MMSYSERR_INVALHANDLE、出力先が NULL なら MMSYSERR_INVALPARAM、0 でない旗は MMSYSERR_INVALFLAG。他は駆動部の HACMDRIVERID を書いて MMSYSERR_NOERROR。最後のエラーは変えない @test(sake::guests acmadmin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn acm_driver_id(ctx: &mut Ctx<'_, '_, Msacm32>, (object, out, flags): (AcmHandle, Va, Flags)) -> Result<Reply, End> {
    let state = &ctx.dll().handles;
    let Some(id) = state.own_id(object.0).or_else(|| state.behind(object.0).and_then(|place| Object::Driver.handle(place.0))) else { return Ok(Reply::Return(INVALHANDLE)) };
    if out.get() == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    if flags.0 != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    put(ctx, "acmDriverID", out.get(), 0, id)?;
    Ok(Reply::Return(NOERROR))
}

/// acmDriverOpen。
///
/// # 契約
/// - 拒む: 書けない出力先、尽きた HACMDRIVER なら `End`
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM。他は出力先を NULL にし、0 でない旗は MMSYSERR_INVALFLAG、知らない駆動部は MMSYSERR_INVALHANDLE、他は開いた HACMDRIVER を書いて MMSYSERR_NOERROR @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 出力先か最後のエラーを書いた後で止まることがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (Va, AcmHandle, Flags)) -> Result<Reply, End>)]
pub(super) fn acm_driver_open(ctx: &mut Ctx<'_, '_, Msacm32>, (out, id, flags): (Va, AcmHandle, Flags)) -> Result<Reply, End> {
    const API: &str = "acmDriverOpen";
    if out.get() == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    put(ctx, API, out.get(), 0, 0)?;
    if flags.0 != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    if let Some(reply) = own::open(ctx, id.0, out.get())? {
        return Ok(reply);
    }
    let Some((place, driver)) = Place::listed(id.0).and_then(|place| place.driver().map(|driver| (place, driver))) else {
        return Ok(Reply::Return(INVALHANDLE));
    };
    let handle = ctx.dll_mut().handles.issue_open().ok_or(unsupported(API, Msacm32Case::DriversRunOut))?;
    put(ctx, API, out.get(), 0, handle)?;
    ctx.dll_mut().handles.open.insert(handle, place);
    touch(ctx, driver)?;
    Ok(Reply::Return(NOERROR))
}

/// acmDriverClose。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 開いていない HACMDRIVER は旗によらず MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、他は閉じて MMSYSERR_NOERROR @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 閉じた後で最後のエラーを書けないことがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Flags)) -> Result<Reply, End>)]
pub(super) fn acm_driver_close(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, flags): (AcmHandle, Flags)) -> Result<Reply, End> {
    if let Some(reply) = own::close(ctx, handle.0, flags.0)? {
        return Ok(reply);
    }
    let Some(driver) = ctx.dll().handles.opened(handle.0) else { return Ok(Reply::Return(INVALHANDLE)) };
    if flags.0 != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    ctx.dll_mut().handles.open.remove(&handle.0);
    touch(ctx, driver)?;
    Ok(Reply::Return(NOERROR))
}
