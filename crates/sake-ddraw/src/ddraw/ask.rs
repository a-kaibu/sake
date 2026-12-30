//! DirectDraw を作る関数と、DirectDraw・IDirect3D7・面・Direct3D の物の QueryInterface。

use crate::ddraw::faces::Interfaced as _;
use sake::guest::Va;
use sake::win::args::ComObject;
use super::api::{DD_OK, DDERR_INVALIDDIRECTDRAWGUID, E_INVALIDARG, device, read_in, surface, write_out};
use super::drivers::is_display;
use super::faces::{DrawVersion, Maker, SurfaceVersion, TextureVersion};
use super::refs::{gamma_face, lend, new_object, surface_face, texture_face};
use super::{Device, Kind};
use super::d3d::early::device_of_surface;
use sake::end::End;
use sake::win::api::unsupported;
use crate::ddraw::cases::DdrawCase;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::ole32::com::guid;
use sake::win::Reply;

const E_NOINTERFACE: u32 = 0x8000_4002;

const IID_IDIRECTDRAWGAMMACONTROL: [u8; 16] = guid(0x69C11C3E_B46B_11D1_AD7A_00C04FC29B4E);
const IID_IDIRECTDRAWCOLORCONTROL: [u8; 16] = guid(0x4B9F0EE0_0D7E_11D0_9B06_00A0C903A3B8);

/// 新しい DirectDraw を作って、その番地を `out` へ書く。
///
/// # 契約
/// - 拒む: DDCREATE_HARDWAREONLY・DDCREATE_EMULATIONONLY と読めない GUID、集約、書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: `version` のインターフェイスを参照 1 で作り、その番地を書いて DD_OK @test(sake::guests ddfaces::the_default_host_matches_windows)。参照機に無い装置の GUID なら番地に NULL を書いて DDERR_INVALIDDIRECTDRAWGUID @test(sake::guests ddenumex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
/// - 順序: 作ってから番地を書く
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, (Va, Va, ComObject), DrawVersion, Maker) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (driver, out, outer): (Va, Va, ComObject), version: DrawVersion, maker: Maker) -> Result<Reply, End> {
    if outer.0 != 0 {
        return Err(unsupported(api, DdrawCase::Aggregation));
    }
    if !is_display(ctx, api, driver.get())? {
        return refuse(ctx, api, out.get(), DDERR_INVALIDDIRECTDRAWGUID);
    }
    let addr = new_object(ctx, version.interface(), Kind::Device(Box::new(Device::new(version, maker))))?;
    write_out(ctx, api, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// 新しい IDirectDraw7 の番地を書いて DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (Va, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn direct_draw_create_ex(ctx: &mut Ctx<'_, '_, Ddraw>, (driver, out, iid, outer): (Va, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "DirectDrawCreateEx";
    if outer.0 == 0 && is_display(ctx, API, driver.get())? && DrawVersion::of_iid(&read_iid(ctx, API, iid.get())?) != Some(DrawVersion::Seventh) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    create(ctx, API, (driver, out, outer), DrawVersion::Seventh, Maker::Ex)
}

/// # 契約
/// - 拒む: [`create`] の拒むものなら `End`
/// - 後: 新しい IDirectDraw の番地を書いて DD_OK @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`create`] に従う
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (Va, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn direct_draw_create(ctx: &mut Ctx<'_, '_, Ddraw>, args: (Va, Va, ComObject)) -> Result<Reply, End> {
    create(ctx, "DirectDrawCreate", args, DrawVersion::First, Maker::Old)
}

/// 問い合わせの IID。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<[u8; 16], End>)]
pub(in crate::ddraw) fn read_iid(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, iid: u32) -> Result<[u8; 16], End> {
    let bytes = read_in(ctx, api, iid, 16)?;
    let mut wanted = [0u8; 16];
    wanted.copy_from_slice(bytes.get(..16).ok_or(sake::win::state("IID の長さ"))?);
    Ok(wanted)
}

/// 持たないインターフェイスの答え: 出力先へ NULL を書いて `result` を返す。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: `out` に NULL があり、`result` を返す @test(sake::guests ddfaces::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<Reply, End>)]
pub(in crate::ddraw) fn refuse(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, out: u32, result: u32) -> Result<Reply, End> {
    write_out(ctx, api, out, &0u32.to_le_bytes())?;
    Ok(Reply::Return(result))
}

/// 面の QueryInterface。
///
/// # 契約
/// - 拒む: 面でない、DirectDrawCreate の面への IDirect3DTexture・2、IDirectDrawGammaControl、読めない IID か書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: NULL の出力先は E_INVALIDARG。どの版でも同じ面の版ごとの番地を、参照を増やして書いて DD_OK。IDirectDrawColorControl は NULL を書いて E_NOINTERFACE、知らない IID は NULL を書いて [`Maker::no_surface_interface`] @test(sake::guests ddfaces::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やすか作った後で書けずに止まる
/// - 順序: 参照を増やすか作ってから番地を書く
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::QueryInterface";
    let owner = surface(ctx.dll(), API, this.0)?.owner.face;
    let maker = device(ctx.dll(), API, owner)?.maker;
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let wanted = read_iid(ctx, API, iid.get())?;
    let face = match (SurfaceVersion::of_iid(&wanted), TextureVersion::of_iid(&wanted, maker), wanted) {
        (Some(version), _, _) => surface_face(ctx, API, this.0, version)?,
        (None, Some(version), _) => texture_face(ctx, API, this.0, version)?,
        (None, None, IID_IDIRECTDRAWGAMMACONTROL) => gamma_face(ctx, API, this.0)?,
        (None, None, IID_IDIRECTDRAWCOLORCONTROL) => return refuse(ctx, API, out.get(), E_NOINTERFACE),
        (None, None, _) if maker == Maker::Ex => return refuse(ctx, API, out.get(), maker.no_surface_interface()),
        (None, None, _) => match device_of_surface(ctx, API, this.0, &wanted)? {
            Ok(device) => device,
            Err(E_INVALIDARG) => return refuse(ctx, API, out.get(), maker.no_surface_interface()),
            Err(error) => return refuse(ctx, API, out.get(), error),
        },
    };
    lend(ctx, API, out.get(), face)?;
    Ok(Reply::Return(DD_OK))
}

