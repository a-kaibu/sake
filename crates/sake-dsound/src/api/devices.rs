//! 装置の CoCreateInstance と数え上げ。

use sake_num::{Absent, OrAbsent as _};
use sake::win::series::{self, OnZero};
use sake::win::args::Param;
use super::super::{Kind, Object, Version};
use sake::end::End;
use sake::win::ctx::Ctx;
use super::super::Dsound;
use sake_dsound_core::com::{IID_IUNKNOWN, device_answers};
use sake_dsound_core::creation::fresh_device;
use sake_dsound_core::object::Stage;
use sake_dsound_core::endpoint::{ENUM_DEVICES, EnumDevice};
use sake::guest::Va;
use sake::win::callback::Arg;
use sake::win::Reply;
use super::*;

/// CoCreateInstance の作り手: 作ったままの装置を作り、`iid` のポインタを引く。
///
/// # 契約
/// - 拒む: 装置が答えない IID なら `None` で、装置は作らない。作れない COM の区画なら `End`
/// - 後: IID_IDirectSound (版 8 は IID_IDirectSound8 も) は装置、IID_IUnknown は装置の参照を持つ facade の番地で、参照は 1 @test(sake::guests comdsound::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 装置を作った後で facade を作れずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dsound>, Version, [u8; 16]) -> Result<Option<u32>, End>)]
pub(crate) fn activate(ctx: &mut Ctx<'_, '_, Dsound>, version: Version, iid: [u8; 16]) -> Result<Option<u32>, End> {
    if device_answers(version, iid) {
        return new_device(ctx, version, Stage::Fresh).map(Some);
    }
    if iid != IID_IUNKNOWN {
        return Ok(None);
    }
    let device = new_device(ctx, version, Stage::Fresh)?;
    let address = ctx.com_object(&super::super::vtables::IDIRECTSOUND_UNKNOWN)?;
    ctx.dll_mut().objects.insert(address, Object { refs: 1, kind: Kind::DeviceUnknown { device, holds: true } });
    Ok(Some(address))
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
    let address = ctx.com_object(table)?;
    ctx.dll_mut().objects.insert(address, fresh_device(version, stage));
    Ok(address)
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
