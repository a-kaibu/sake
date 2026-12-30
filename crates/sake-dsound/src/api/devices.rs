//! 装置の CoCreateInstance。

use super::super::{Kind, Object, Version};
use sake::end::End;
use sake::win::ctx::Ctx;
use super::super::Dsound;
use sake_dsound_core::com::{IID_IUNKNOWN, device_answers};
use sake_dsound_core::creation::fresh_device;
use sake_dsound_core::object::Stage;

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
