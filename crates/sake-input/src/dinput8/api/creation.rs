//! 装置を作る。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake_dinput_core::cases::Dinput8Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use super::super::Dinput8;
use sake_dinput_core::device::Device;
use sake_dinput_core::ids::{DeviceGuid, device_of, wanted_face};
use sake_dinput_core::object::{Edition, Face, Gear, Kind};
use super::super::needs;
use super::*;

/// 呼ばれた IDirectInput のポインタ `this` と同じ A か W の面。
///
/// # 契約
/// - 後: `this` が W のポインタなら W、他は A @test(sake::guests dinput8::the_default_host_matches_windows)
pub(crate) fn same_face(ctx: &Ctx<'_, '_, Dinput8>, this: u32) -> Face {
    if ctx.dll().objects.face(this, Face::Wide) == Some(this) { Face::Wide } else { Face::Ansi }
}

/// IDirectInput8::CreateDevice — 装置を作る。
///
/// # 契約
/// - 拒む: IDirectInput8 でないポインタ、集約、システムのキーボードとマウスの他の dinput.h の決まった装置なら `End`。GUID を読めないか出力先に書けなければ access violation
/// - 後: GUID か出力先が NULL なら E_POINTER で最後のエラーは変えない。GUID_SysKeyboard と GUID_SysMouse は呼ばれた面と同じ A か W の新しい装置を書いて DI_OK。他の GUID は NULL を書いて DIERR_DEVICENOTREG で最後のエラーは 0 @test(sake::guests dinput8::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(crate) fn create_device(ctx: &mut Ctx<'_, '_, Dinput8>, (this, device, out, outer): (ComObject, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirectInput8::CreateDevice";
    let Some(Kind::Input(edition)) = ctx.dll().objects.kind(this.0) else {
        return Err(unsupported(API, Dinput8Case::NotInput));
    };
    if device.get() == 0 || out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let wanted = match requested(ctx, API, device, outer.0)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let face = same_face(ctx, this.0);
    new_device(ctx, API, wanted, (edition, face, out))
}

/// 装置の GUID `wanted` の新しい装置を、世代 `edition` の `face` のポインタで作る。
///
/// # 契約
/// - 拒む: システムのキーボードとマウスの他の dinput.h の決まった装置なら `End`。出力先に書けなければ access violation
/// - 後: GUID_SysKeyboard と GUID_SysMouse は新しい装置を書いて DI_OK。他の GUID は NULL を書いて DIERR_DEVICENOTREG で最後のエラーは 0 @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinput7::the_default_host_matches_windows) @test(sake::guests dinputformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, [u8; 16], (Edition, Face, Va)) -> Result<Reply, End>)]
pub(super) fn new_device(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, wanted: [u8; 16], (edition, face, out): (Edition, Face, Va)) -> Result<Reply, End> {
    match device_of(wanted) {
        DeviceGuid::Keyboard(instance) => made(ctx, out, face, Kind::Device(edition, Gear::Keyboard, Device::new(instance))),
        DeviceGuid::Mouse(instance) => {
            let travel = needs::travel(ctx, edition, 0);
            made(ctx, out, face, Kind::Device(edition, Gear::Mouse(travel), Device::new(instance)))
        }
        DeviceGuid::OtherSystem => Err(unsupported(api, Dinput8Case::OtherDevice)),
        DeviceGuid::Unknown => {
            ctx.set_last_error(WinError::SUCCESS)?;
            refused(ctx, out, DIERR_DEVICENOTREG)
        }
    }
}

/// IDirectInput7::CreateDeviceEx — 装置を、求める IID のポインタで作る。
///
/// # 契約
/// - 拒む: IDirectInput でないポインタ、集約、NULL の IID、[`new_device`] の拒むものなら `End`。GUID か IID を読めないか出力先に書けなければ access violation
/// - 後: 出力先が NULL なら E_POINTER。装置の持たない IID は NULL を書いて E_NOINTERFACE (装置の GUID より先に確かめる)。装置の GUID が NULL なら NULL を書いて E_POINTER。どれも最後のエラーは変えない。他は IID の面のポインタで [`new_device`] の答え @test(sake::guests dinput7::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(crate) fn create_device_ex(ctx: &mut Ctx<'_, '_, Dinput8>, (this, device, iid, out, outer): (ComObject, Va, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirectInput7::CreateDeviceEx";
    let Some(Kind::Input(edition)) = ctx.dll().objects.kind(this.0) else {
        return Err(unsupported(API, Dinput8Case::NotInput));
    };
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    if iid.get() == 0 {
        return Err(unsupported(API, Dinput8Case::NullInterfaceOut));
    }
    let face = match requested(ctx, API, iid, outer.0)? {
        Ok(iid) => wanted_face(Kind::Device(edition, Gear::Keyboard, Device::NEW), iid),
        Err(reply) => return Ok(reply),
    };
    let Some(face) = face else { return refused(ctx, out, E_NOINTERFACE) };
    if device.get() == 0 {
        return refused(ctx, out, E_POINTER);
    }
    match requested(ctx, API, device, outer.0)? {
        Ok(wanted) => new_device(ctx, API, wanted, (edition, face, out)),
        Err(reply) => Ok(reply),
    }
}
