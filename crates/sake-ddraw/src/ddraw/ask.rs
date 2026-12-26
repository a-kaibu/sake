//! DirectDraw を作る関数と、DirectDraw・IDirect3D7・面・Direct3D の物の QueryInterface。

use sake::guest::Va;
use sake::win::args::ComObject;
use super::VertexBufferVersion;
use super::api::{DD_OK, DDERR_INVALIDDIRECTDRAWGUID, E_INVALIDARG, body, device, read_in, surface, write_out};
use super::drivers::is_display;
use super::faces::{Direct3dVersion, DrawVersion, Maker, SurfaceVersion, TextureVersion};
use super::refs::{d3d_face, draw_face, gamma_face, lend, new_object, surface_face, texture_face};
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

const IID_IDIRECT3DDEVICE7: [u8; 16] = guid(0xF504_9E79, 0x4861, 0x11D2, [0xA4, 0x07, 0x00, 0xA0, 0xC9, 0x06, 0x29, 0xA8]);
const IID_IUNKNOWN: [u8; 16] = guid(0x0000_0000, 0x0000, 0x0000, [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46]);
const IID_IDIRECT3DVERTEXBUFFER: [u8; 16] = guid(0x7A50_3555, 0x4A83, 0x11D1, [0xA5, 0xDB, 0x00, 0xA0, 0xC9, 0x03, 0x67, 0xF8]);
const IID_IDIRECT3DVERTEXBUFFER7: [u8; 16] = guid(0xF504_9E7D, 0x4861, 0x11D2, [0xA4, 0x07, 0x00, 0xA0, 0xC9, 0x06, 0x29, 0xA8]);
const IID_IDIRECTDRAWGAMMACONTROL: [u8; 16] = guid(0x69C1_1C3E, 0xB46B, 0x11D1, [0xAD, 0x7A, 0x00, 0xC0, 0x4F, 0xC2, 0x9B, 0x4E]);
const IID_IDIRECTDRAWCOLORCONTROL: [u8; 16] = guid(0x4B9F_0EE0, 0x0D7E, 0x11D0, [0x9B, 0x06, 0x00, 0xA0, 0xC9, 0x03, 0xA3, 0xB8]);

/// 新しい DirectDraw を作って、その番地を `out` へ書く。
///
/// # 契約
/// - 拒む: DDCREATE_HARDWAREONLY・DDCREATE_EMULATIONONLY と読めない GUID、集約、書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: `version` のインターフェイスを参照 1 で作り、その番地を書いて DD_OK @test(sake::guests ddfaces::the_default_host_matches_windows)。参照機に無い装置の GUID なら番地に NULL を書いて DDERR_INVALIDDIRECTDRAWGUID @test(sake::guests ddenumex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
/// - 順序: 作ってから番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<Reply, End>)]
pub(in crate::ddraw) fn refuse(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, out: u32, result: u32) -> Result<Reply, End> {
    write_out(ctx, api, out, &0u32.to_le_bytes())?;
    Ok(Reply::Return(result))
}

/// DirectDraw と IDirect3D7 の QueryInterface。IDirect3D7 は DirectDraw と同じ一つの物で、互いに問い合わせられる。
///
/// # 契約
/// - 拒む: DirectDraw か IDirect3D7 でない、DirectDrawCreate で作った DirectDraw への IDirect3D・2・3、読めない IID か書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: NULL の出力先は E_INVALIDARG。DirectDraw のどの版でも同じ本体の版ごとの番地を、DirectDrawCreateEx で作った DirectDraw なら IDirect3D7 も、参照を増やして書いて DD_OK。ほかは NULL を書いて E_NOINTERFACE @test(sake::guests ddfaces::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やすか作った後で書けずに止まる
/// - 順序: 参照を増やすか作ってから番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::QueryInterface";
    let draw = match super::api::kind(ctx.dll(), API, this.0)? {
        Kind::Direct3d { owner, version: _ } => *owner,
        Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Device(_) | Kind::DrawFace { .. } | Kind::Surface(_) | Kind::SurfaceFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => this.0,
    };
    let maker = body(ctx.dll(), API, draw)?.maker;
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let wanted = read_iid(ctx, API, iid.get())?;
    let face = match (DrawVersion::of_iid(&wanted), Direct3dVersion::of_iid(&wanted, maker)) {
        (Some(version), _) => draw_face(ctx, API, draw, version)?,
        (None, Some(version)) => d3d_face(ctx, API, draw, version)?,
        (None, None) => return refuse(ctx, API, out.get(), E_NOINTERFACE),
    };
    lend(ctx, API, out.get(), face)?;
    Ok(Reply::Return(DD_OK))
}

/// 自分のインターフェイスだけを持つ物の IID。
///
/// # 契約
/// - 拒む: IDirect3DDevice7 と IDirect3DVertexBuffer7 の他の物は `None`
/// - 後: 物のインターフェイスの IID @kani(ddraw_child_answers_its_own_iid) @test(sake::guests d3d7misc::the_default_host_matches_windows) @test(sake::guests d3d7load::the_default_host_matches_windows)
pub(super) const fn own_iid(kind: &Kind) -> Option<[u8; 16]> {
    match kind {
        Kind::Device7(_) => Some(IID_IDIRECT3DDEVICE7),
        Kind::VertexBuffer7(buffer) => Some(match buffer.version {
            VertexBufferVersion::First => IID_IDIRECT3DVERTEXBUFFER,
            VertexBufferVersion::Seventh => IID_IDIRECT3DVERTEXBUFFER7,
        }),
        Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Direct3d { .. } | Kind::Device(_) | Kind::DrawFace { .. } | Kind::Surface(_) | Kind::SurfaceFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => None,
    }
}

/// 自分のインターフェイスだけを持つ物の QueryInterface: IDirect3DDevice7 と IDirect3DVertexBuffer7。
///
/// # 契約
/// - 拒む: 装置か頂点バッファでない、読めない IID か書けない出力先なら `End`
/// - 後: 自らの IID なら参照を増やして自らを書いて DD_OK、ほかは E_NOINTERFACE @test(sake::guests d3d7misc::the_default_host_matches_windows) @test(sake::guests d3d7load::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface_child(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::QueryInterface";
    let kind = super::api::kind(ctx.dll(), API, this.0)?;
    let own = own_iid(kind).ok_or(unsupported(API, DdrawCase::OtherDirectDrawKind))?;
    // Direct3D 6 の頂点バッファは IUnknown にも自らを返す (実機: d3d6vb.golden)。
    let unknown = matches!(kind, Kind::VertexBuffer7(buffer) if buffer.version == VertexBufferVersion::First);
    let asked = read_iid(ctx, API, iid.get())?;
    if asked != own && !(unknown && asked == IID_IUNKNOWN) {
        // Direct3D 6 の頂点バッファは、断るときに NULL を書く (実機: d3d6vb.golden)。
        if unknown {
            write_out(ctx, API, out.get(), &0u32.to_le_bytes())?;
        }
        return Ok(Reply::Return(E_NOINTERFACE));
    }
    lend(ctx, API, out.get(), this.0)?;
    Ok(Reply::Return(DD_OK))
}

/// 面の QueryInterface。
///
/// # 契約
/// - 拒む: 面でない、DirectDrawCreate の面への IDirect3DTexture・2、IDirectDrawGammaControl、読めない IID か書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: NULL の出力先は E_INVALIDARG。どの版でも同じ面の版ごとの番地を、参照を増やして書いて DD_OK。IDirectDrawColorControl は NULL を書いて E_NOINTERFACE、知らない IID は NULL を書いて [`Maker::no_surface_interface`] @test(sake::guests ddfaces::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やすか作った後で書けずに止まる
/// - 順序: 参照を増やすか作ってから番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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

#[cfg(kani)]
mod proofs;
