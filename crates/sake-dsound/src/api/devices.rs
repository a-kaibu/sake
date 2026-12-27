//! 装置を作り、数え上げる。

use sake_num::{Absent, OrAbsent as _};
use sake::win::series::{self, OnZero};
use sake::win::args::{ComObject, Param};
use super::super::stage::Stage;
use super::super::{Device, Kind, Version};
use super::super::version::device_answers;
use sake::end::End;
use sake::win::ctx::Ctx;
use super::super::Dsound;
use super::super::endpoint::{self, ENUM_DEVICES, EnumDevice};
use sake::guest::Va;
use sake::win::callback::Arg;
use sake::win::error::WinError;
use sake::win::ole32::com::{CLASS_E_NOAGGREGATION, IID_IUNKNOWN};
use sake::win::{Reply, state};
use super::*;

/// DirectSoundCreate — 規定の装置の IDirectSound を作る。
///
/// 実機: 出力先 NULL は E_INVALIDARG、集約は CLASS_E_NOAGGREGATION。二度作ると別の
/// オブジェクト (dsound.golden の same-object=0)。
///
/// # 契約
/// - 拒む: 読めない GUID、作れない COM の区画、書けない出力先なら `End`
/// - 後: 出力先 NULL なら E_INVALIDARG、集約なら CLASS_E_NOAGGREGATION。そうでなければ新しい IDirectSound を書いて DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (Va, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn direct_sound_create(ctx: &mut Ctx<'_, '_, Dsound>, (guid, out, outer): (Va, Va, ComObject)) -> Result<Reply, End> {
    create_device(ctx, "DirectSoundCreate", Version::Seven, (guid.get(), out.get(), outer.0))
}

/// DirectSoundCreate8 — 規定の装置の IDirectSound8 を作る。
///
/// 実機 (guest/dsound8.golden): 出力先 NULL は E_INVALIDARG、集約は CLASS_E_NOAGGREGATION。IDirectSound8 と
/// IDirectSound の照会は同じポインタ、IUnknown は別のポインタ。
///
/// # 契約
/// - 拒む: 読めない GUID、作れない COM の区画、書けない出力先なら `End`
/// - 後: 出力先 NULL なら E_INVALIDARG、集約なら CLASS_E_NOAGGREGATION。そうでなければ新しい IDirectSound8 を書いて DS_OK @test(sake::guests dsound8::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (Va, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn direct_sound_create8(ctx: &mut Ctx<'_, '_, Dsound>, (guid, out, outer): (Va, Va, ComObject)) -> Result<Reply, End> {
    create_device(ctx, "DirectSoundCreate8", Version::Eight, (guid.get(), out.get(), outer.0))
}

/// 引数の GUID (`guid` は番地、NULL なら既定の装置) が音を出す装置を指すか。
///
/// # 契約
/// - 拒む: 読めない GUID なら `End`
/// - 後: NULL か [`endpoint::plays`] の GUID なら真 @test(sake::guests dsguid::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32) -> Result<bool, End>)]
pub(crate) fn names_device(ctx: &mut Ctx<'_, '_, Dsound>, api: &'static str, guid: u32) -> Result<bool, End> {
    if guid == 0 {
        return Ok(true);
    }
    let bytes: [u8; 16] = dread(ctx, api, guid, 16)?.try_into().map_err(|_| state("読んだ GUID の長さ"))?;
    Ok(endpoint::plays(bytes))
}

/// DirectSoundCreate と DirectSoundCreate8 の共通: 版 `version` の装置を作る。
///
/// # 契約
/// - 拒む: 読めない GUID、作れない COM の区画、書けない出力先なら `End`
/// - 後: 出力先 NULL なら E_INVALIDARG、集約なら CLASS_E_NOAGGREGATION。GUID が音を出す装置を指さなければ出力先に触れずに DSERR_NODRIVER と最後のエラー 0。そうでなければ版の仮想関数の表の新しい装置を書いて DS_OK と最後のエラー 0 @test(sake::guests dsguid::the_default_host_matches_windows) @test(sake::guests dsdesc::the_default_host_matches_windows) @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dsound8::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, Version, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_device(ctx: &mut Ctx<'_, '_, Dsound>, api: &'static str, version: Version, (guid, out, outer): (u32, u32, u32)) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if outer != 0 {
        return Ok(Reply::Return(CLASS_E_NOAGGREGATION));
    }
    if !names_device(ctx, api, guid)? {
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(DSERR_NODRIVER));
    }
    let addr = new_device(ctx, version, Stage::Ready)?;
    dwrite(ctx, api, out, &addr.to_le_bytes())?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(DS_OK))
}

/// CoCreateInstance の作り手: 作ったままの装置を作り、`iid` のポインタを引く。
///
/// # 契約
/// - 拒む: 装置が答えない IID なら `None` で、装置は作らない。作れない COM の区画なら `End`
/// - 後: IID_IDirectSound (版 8 は IID_IDirectSound8 も) は装置、IID_IUnknown は装置の参照を持つ facade の番地で、参照は 1 @test(sake::guests comdsound::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 装置を作った後で facade を作れずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dsound>, Version, [u8; 16]) -> Result<Option<u32>, End>)]
pub(crate) fn activate(ctx: &mut Ctx<'_, '_, Dsound>, version: Version, iid: [u8; 16]) -> Result<Option<u32>, End> {
    if device_answers(version, iid == IID_IDIRECTSOUND, iid == IID_IDIRECTSOUND8) {
        return new_device(ctx, version, Stage::Fresh).map(Some);
    }
    if iid != IID_IUNKNOWN {
        return Ok(None);
    }
    let device = new_device(ctx, version, Stage::Fresh)?;
    dnew_object(ctx, &super::super::vtables::IDIRECTSOUND_UNKNOWN, Kind::DeviceUnknown { device, holds: true }).map(Some)
}

/// 版 `version` の新しい装置 (協調レベルは据えていない)。
///
/// # 契約
/// - 拒む: 作れない COM の区画なら `End`
/// - 後: 版の仮想関数の表と段 `stage` の、参照 1 の装置の番地 @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests comdsound::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, Version, Stage) -> Result<u32, End>)]
pub(super) fn new_device(ctx: &mut Ctx<'_, '_, Dsound>, version: Version, stage: Stage) -> Result<u32, End> {
    let table = match version {
        Version::Seven => &super::super::vtables::IDIRECTSOUND,
        Version::Eight => &super::super::vtables::IDIRECTSOUND8,
    };
    dnew_object(ctx, table, Kind::Device(Device { version, stage, coop_level: 0, coop_hwnd: 0, primary_kept: None }))
}

/// 終端の 0 を足したバイト列。
pub(super) fn nulstr(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out.push(0);
    out
}

/// 列挙の呼び返しに渡す、音の出力装置 `device` の引数。
pub(super) fn device_args(device: &EnumDevice, context: u32) -> Vec<Arg> {
    let guid = device.guid.map(|bytes| Arg::Block(bytes.to_vec())).absent(Absent::Omitted, Arg::Value(0));
    vec![guid, Arg::Block(nulstr(device.desc)), Arg::Block(nulstr(device.module)), Arg::Value(context)]
}

/// DirectSoundEnumerateA — callback が NULL なら E_INVALIDARG。さもなければ実機の装置を順に返す。
///
/// # 契約
/// - 拒む: 列挙の表が壊れていれば `End`
/// - 後: callback が NULL なら E_INVALIDARG。最初の装置で呼び返しを呼ぶ @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (Va, Param)) -> Result<Reply, End>)]
pub(super) fn direct_sound_enumerate_a(_: &mut Ctx<'_, '_, Dsound>, (callback, context): (Va, Param)) -> Result<Reply, End> {
    if callback.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(series::each(callback, ENUM_DEVICES.iter().map(|device| device_args(device, context.0)).collect(), OnZero::Stop, DS_OK))
}
