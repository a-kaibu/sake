//! DirectDraw を作る関数と、DirectDraw・IDirect3D7・面・Direct3D の物の QueryInterface。

use super::api::{DD_OK, E_INVALIDARG, device, read_in, surface, write_out};
use super::faces::{DrawVersion, Maker, SurfaceVersion};
use super::refs::{d3d_face, draw_face, lend, new_object, surface_face};
use super::{Device, Kind};
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::DdrawCase;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::ole32::com::guid;
use crate::win::Reply;

const E_NOINTERFACE: u32 = 0x8000_4002;

const IID_IDIRECT3D: [u8; 16] = guid(0x3BBA_0080, 0x2421, 0x11CF, [0xA3, 0x1A, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56]);
const IID_IDIRECT3D2: [u8; 16] = guid(0x6AAE_1EC1, 0x662A, 0x11D0, [0x88, 0x9D, 0x00, 0xAA, 0x00, 0xBB, 0xB7, 0x6A]);
const IID_IDIRECT3D3: [u8; 16] = guid(0xBB22_3240, 0xE72B, 0x11D0, [0xA9, 0xB4, 0x00, 0xAA, 0x00, 0xC0, 0x99, 0x3E]);
const IID_IDIRECT3D7: [u8; 16] = guid(0xF504_9E77, 0x4861, 0x11D2, [0xA4, 0x07, 0x00, 0xA0, 0xC9, 0x06, 0x29, 0xA8]);
const IID_IDIRECT3DDEVICE7: [u8; 16] = guid(0xF504_9E79, 0x4861, 0x11D2, [0xA4, 0x07, 0x00, 0xA0, 0xC9, 0x06, 0x29, 0xA8]);
const IID_IDIRECT3DVERTEXBUFFER7: [u8; 16] = guid(0xF504_9E7D, 0x4861, 0x11D2, [0xA4, 0x07, 0x00, 0xA0, 0xC9, 0x06, 0x29, 0xA8]);
const IID_IDIRECT3DTEXTURE: [u8; 16] = guid(0x2CDC_D9E0, 0x25A0, 0x11CF, [0xA3, 0x1A, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56]);
const IID_IDIRECT3DTEXTURE2: [u8; 16] = guid(0x9328_1502, 0x8CF8, 0x11D0, [0x89, 0xAB, 0x00, 0xA0, 0xC9, 0x05, 0x41, 0x29]);
const IID_IDIRECTDRAWGAMMACONTROL: [u8; 16] = guid(0x69C1_1C3E, 0xB46B, 0x11D1, [0xAD, 0x7A, 0x00, 0xC0, 0x4F, 0xC2, 0x9B, 0x4E]);
const IID_IDIRECTDRAWCOLORCONTROL: [u8; 16] = guid(0x4B9F_0EE0, 0x0D7E, 0x11D0, [0x9B, 0x06, 0x00, 0xA0, 0xC9, 0x03, 0xA3, 0xB8]);

/// 新しい DirectDraw を作って、その番地を `out` へ書く。
///
/// # 契約
/// - 拒む: 既定以外の表示装置、集約、書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: `version` のインターフェイスを参照 1 で作り、その番地を書いて DD_OK @test(sake::guests ddfaces::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
/// - 順序: 作ってから番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, (u32, u32, u32), DrawVersion, Maker) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (driver, out, outer): (u32, u32, u32), version: DrawVersion, maker: Maker) -> Result<Reply, End> {
    if driver != 0 {
        return Err(unsupported(api, DdrawCase::OtherDisplayDevice));
    }
    if outer != 0 {
        return Err(unsupported(api, DdrawCase::Aggregation));
    }
    let addr = new_object(ctx, version.interface(), Kind::Device(Device::new(version, maker)))?;
    write_out(ctx, api, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 読めない IID か、[`create`] の拒むものなら `End`。IDirectDraw7 でない IID は E_INVALIDARG
/// - 後: 新しい IDirectDraw7 の番地を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn direct_draw_create_ex(ctx: &mut Ctx<'_, '_, Ddraw>, (driver, out, iid, outer): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "DirectDrawCreateEx";
    if driver == 0 && outer == 0 && DrawVersion::of_iid(&read_iid(ctx, API, iid)?) != Some(DrawVersion::Seventh) {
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn direct_draw_create(ctx: &mut Ctx<'_, '_, Ddraw>, args: (u32, u32, u32)) -> Result<Reply, End> {
    create(ctx, "DirectDrawCreate", args, DrawVersion::First, Maker::Old)
}

/// 問い合わせの IID。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: `iid` の 16 バイト
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<[u8; 16], End>)]
fn read_iid(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, iid: u32) -> Result<[u8; 16], End> {
    let bytes = read_in(ctx, api, iid, 16)?;
    let mut wanted = [0u8; 16];
    wanted.copy_from_slice(bytes.get(..16).ok_or(crate::win::state("IID の長さ"))?);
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
fn refuse(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, out: u32, result: u32) -> Result<Reply, End> {
    write_out(ctx, api, out, &0u32.to_le_bytes())?;
    Ok(Reply::Return(result))
}

/// DirectDraw と IDirect3D7 の QueryInterface。IDirect3D7 は DirectDraw と同じ一つの物で、互いに問い合わせられる。
///
/// # 契約
/// - 拒む: DirectDraw か IDirect3D7 でない、DirectDrawCreate で作った DirectDraw への IDirect3D・2・3、読めない IID か書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: NULL の出力先は E_INVALIDARG。DirectDraw のどの版でも同じ本体の版ごとの番地を、DirectDrawCreateEx で作った DirectDraw なら IDirect3D7 も、参照を増やして書いて DD_OK。ほかは NULL を書いて E_NOINTERFACE @test(sake::guests ddfaces::the_default_host_matches_windows) @test(sake::guests ddhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やすか作った後で書けずに止まる
/// - 順序: 参照を増やすか作ってから番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::QueryInterface";
    let draw = match super::api::kind(ctx.dll(), API, this)? {
        Kind::D3d7 { owner } => *owner,
        Kind::Device(_) | Kind::DrawFace { .. } | Kind::Surface(_) | Kind::SurfaceFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Device7(_) | Kind::VertexBuffer7(_) => this,
    };
    let maker = device(ctx.dll(), API, draw)?.maker;
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let wanted = read_iid(ctx, API, iid)?;
    let face = match (DrawVersion::of_iid(&wanted), wanted, maker) {
        (Some(version), _, _) => draw_face(ctx, API, draw, version)?,
        (None, IID_IDIRECT3D7, Maker::Ex) => d3d_face(ctx, API, draw)?,
        (None, IID_IDIRECT3D | IID_IDIRECT3D2 | IID_IDIRECT3D3, Maker::Old) => return Err(unsupported(API, DdrawCase::EarlyDirect3d)),
        (None, _, Maker::Old | Maker::Ex) => return refuse(ctx, API, out, E_NOINTERFACE),
    };
    lend(ctx, API, out, face)?;
    Ok(Reply::Return(DD_OK))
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn query_interface_child(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::QueryInterface";
    let own = match super::api::kind(ctx.dll(), API, this)? {
        Kind::Device7(_) => IID_IDIRECT3DDEVICE7,
        Kind::VertexBuffer7(_) => IID_IDIRECT3DVERTEXBUFFER7,
        Kind::D3d7 { .. } | Kind::Device(_) | Kind::DrawFace { .. } | Kind::Surface(_) | Kind::SurfaceFace { .. } | Kind::Palette(_) | Kind::Clipper(_) => return Err(unsupported(API, DdrawCase::OtherDirectDrawKind)),
    };
    if read_iid(ctx, API, iid)? != own {
        return Ok(Reply::Return(E_NOINTERFACE));
    }
    lend(ctx, API, out, this)?;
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn query_interface_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::QueryInterface";
    let owner = surface(ctx.dll(), API, this)?.owner.face;
    let maker = device(ctx.dll(), API, owner)?.maker;
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let wanted = read_iid(ctx, API, iid)?;
    match (SurfaceVersion::of_iid(&wanted), wanted, maker) {
        (Some(version), _, _) => {
            let face = surface_face(ctx, API, this, version)?;
            lend(ctx, API, out, face)?;
            Ok(Reply::Return(DD_OK))
        }
        (None, IID_IDIRECT3DTEXTURE | IID_IDIRECT3DTEXTURE2, Maker::Old) => Err(unsupported(API, DdrawCase::EarlyDirect3d)),
        (None, IID_IDIRECTDRAWGAMMACONTROL, _) => Err(unsupported(API, DdrawCase::GammaControl)),
        (None, IID_IDIRECTDRAWCOLORCONTROL, _) => refuse(ctx, API, out, E_NOINTERFACE),
        (None, _, _) => refuse(ctx, API, out, maker.no_surface_interface()),
    }
}
