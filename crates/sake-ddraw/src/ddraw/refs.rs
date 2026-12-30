//! 参照の数と、版ごとのインターフェイスと、本体の終わり。
//!
//! 実機は、版ごとのインターフェイスの参照を別々に数え、どの版の参照も尽きたときに本体を消す (guest/ddrefs.golden・guest/ddfaces.golden)。
//! 作ったものは、作った DirectDraw のインターフェイスの参照を持つ。持つ数は版と物で違う ([`super::faces::DrawVersion::held`]・guest/ddshare.golden)。

mod destroy;
mod face;
use crate::ddraw::faces::Interfaced as _;
use destroy::destroy;
pub(super) use face::{new_object, core_of, counted, draw_version, surface_version, draw_face, surface_face, texture_face, gamma_face};

use sake_ddraw_core::sizes::{self, Refs};
use sake_ddraw_core::devices::Edition;
use sake::win::args::ComObject;
use sake_num::{Absent, OrAbsent as _};
use super::VertexBufferVersion;
use super::attach::{Link, unhook};
use super::faces::{Direct3dVersion, DrawVersion, SurfaceVersion, TextureVersion};
use super::{Backing, Chain, Clipper, Device, Kind, Object, Owner, Palette, Surface};
use super::api::{surface_mut, write_out};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::unsupported;
use crate::ddraw::cases::DdrawCase;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::ole32::com::Interface;
use sake::win::{Reply, state};
use kome::Resource;

/// 方法の名前 (扱わない使い方の報告に使う)。
const fn method_name(kind: &Kind, add: bool) -> &'static str {
    match (kind, add) {
        (Kind::Device(_) | Kind::DrawFace { .. }, true) => "IDirectDraw7::AddRef",
        (Kind::Device(_) | Kind::DrawFace { .. }, false) => "IDirectDraw7::Release",
        (Kind::Surface(_) | Kind::SurfaceFace { .. }, true) => "IDirectDrawSurface7::AddRef",
        (Kind::Surface(_) | Kind::SurfaceFace { .. }, false) => "IDirectDrawSurface7::Release",
        (Kind::Palette(_), true) => "IDirectDrawPalette::AddRef",
        (Kind::Palette(_), false) => "IDirectDrawPalette::Release",
        (Kind::Clipper(_), true) => "IDirectDrawClipper::AddRef",
        (Kind::Clipper(_), false) => "IDirectDrawClipper::Release",
        (Kind::Texture { .. }, true) => "IDirect3DTexture2::AddRef",
        (Kind::Texture { .. }, false) => "IDirect3DTexture2::Release",
        (Kind::Gamma { .. }, true) => "IDirectDrawGammaControl::AddRef",
        (Kind::Gamma { .. }, false) => "IDirectDrawGammaControl::Release",
        (Kind::Direct3d { .. }, true) => "IDirect3D7::AddRef",
        (Kind::Direct3d { .. }, false) => "IDirect3D7::Release",
        (Kind::Device7(_) | Kind::DeviceFace { .. }, true) => "IDirect3DDevice7::AddRef",
        (Kind::Device7(_) | Kind::DeviceFace { .. }, false) => "IDirect3DDevice7::Release",
        (Kind::VertexBuffer7(buffer), true) if matches!(buffer.version, VertexBufferVersion::First) => "IDirect3DVertexBuffer::AddRef",
        (Kind::VertexBuffer7(buffer), false) if matches!(buffer.version, VertexBufferVersion::First) => "IDirect3DVertexBuffer::Release",
        (Kind::VertexBuffer7(_), true) => "IDirect3DVertexBuffer7::AddRef",
        (Kind::VertexBuffer7(_), false) => "IDirect3DVertexBuffer7::Release",
        (Kind::Viewport(_), true) => "IDirect3DViewport3::AddRef",
        (Kind::Viewport(_), false) => "IDirect3DViewport3::Release",
        (Kind::Material(_) | Kind::MaterialFace { .. }, true) => "IDirect3DMaterial3::AddRef",
        (Kind::Material(_) | Kind::MaterialFace { .. }, false) => "IDirect3DMaterial3::Release",
        (Kind::Light(_), true) => "IDirect3DLight::AddRef",
        (Kind::Light(_), false) => "IDirect3DLight::Release",
        (Kind::ExecuteBuffer(_), true) => "IDirect3DExecuteBuffer::AddRef",
        (Kind::ExecuteBuffer(_), false) => "IDirect3DExecuteBuffer::Release",
    }
}

/// オブジェクトでないポインタの AddRef・Release を報告するときの名前。
const ANY_ADD_REF: &str = "IDirectDraw7::AddRef";
pub(super) const ANY_RELEASE: &str = "IDirectDraw7::Release";

/// 参照を一つ増やし、増やした後の数を返す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    let api = ctx.dll().objects.get(&this.0).map(|object| method_name(&object.kind, true)).absent(Absent::NotFound, ANY_ADD_REF);
    Ok(Reply::Return(retain(ctx, api, this.0)?))
}

/// 参照を一つ増やす。増やした後の数を返す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<u32, End>)]
pub(super) fn retain(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<u32, End> {
    retain_many(ctx, api, this, 1)
}

/// 参照を `count` 増やす。増やした後の数を返す。
///
/// # 契約
/// - 拒む: DirectDraw のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 参照を `count` 増やし、増やした後の数を返す @test(sake::guests ddshare::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<u32, End>)]
pub(super) fn retain_many(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, count: u32) -> Result<u32, End> {
    let at = counted(ctx.dll(), this);
    let refs = retained(ctx.dll(), api, at, count)?;
    set_refs(ctx.dll_mut(), at, refs);
    Ok(refs)
}

/// 既にあるオブジェクト `object` をゲストへ渡す: 参照を一つ増やしてから番地を `out` へ書く (受け取った側が Release する COM の決まり)。
///
/// # 契約
/// - 拒む: DirectDraw のオブジェクトでないか書けない出力先なら `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 参照が一つ増え、`out` に番地がある @test(sake::guests ddclipfree::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後の書き込みで止まる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<(), End>)]
pub(super) fn lend(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, out: u32, object: u32) -> Result<(), End> {
    retain(ctx, api, object)?;
    write_out(ctx, api, out, &object.to_le_bytes())
}

/// 参照を `count` 増やした後の数 (まだ書かない)。
fn retained(ddraw: &Ddraw, api: &'static str, this: u32, count: u32) -> Result<u32, End> {
    let object = ddraw.objects.get(&this).ok_or(unsupported(api, DdrawCase::NotDirectDrawObject))?;
    sizes::lent(Refs(object.refs), count).ok_or(End::Limit(Resource::Objects))
}

/// 確かめた参照の数を書く (確かめた後なので失敗しない)。
#[flux_rs::sig(fn(&mut Ddraw, u32, u32))]
fn set_refs(ddraw: &mut Ddraw, this: u32, refs: u32) {
    if let Some(object) = ddraw.objects.get_mut(&this) {
        object.refs = refs;
    }
}

/// 参照を一つ減らす。残りの数を返す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32) -> Result<u32, End>)]
pub(super) fn drop_ref(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32) -> Result<u32, End> {
    drop_refs(ctx, this, 1)
}

/// 参照を `count` 減らし、本体のどの版の参照も尽きたら本体を壊す。残りの数を返す。
///
/// # 契約
/// - 拒む: オブジェクトが無ければ `End` (内部の不変条件の違反)。持っている数より多く手放すなら `End`
/// - 後: `this` の参照が `count` 減り、残りの数を返す。本体のどの版の参照も尽きれば、[`destroy`] する。連鎖の裏の面は、尽きても先頭が消えるまで残る @test(sake::guests ddrefs::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, u32) -> Result<u32, End>)]
pub(super) fn drop_refs(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, count: u32) -> Result<u32, End> {
    let at = counted(ctx.dll(), this);
    let object = ctx.dll().objects.get(&at).ok_or(state("DirectDraw のオブジェクトが無い"))?;
    let api = method_name(&object.kind, false);
    let refs = sizes::dropped(Refs(object.refs), count).ok_or(unsupported(api, DdrawCase::ReleaseWithoutReference))?;
    set_refs(ctx.dll_mut(), at, refs);
    let core = core_of(ctx.dll(), at);
    if refs == 0 && spent(ctx.dll(), core) {
        destroy(ctx, api, core)?;
    }
    Ok(refs)
}

/// 本体 `core` のどの版の参照も尽きたか。
///
/// 実機: 連鎖の裏の面と、ミップマップやキューブマップの根でない面は、参照が尽きても先頭や根の面がある間は残る (ddflip.golden の release.back2 と kikizake ddflip、ddmips.golden)。
///
/// # 契約
/// - 後: 本体とほかの版の参照が全て 0 で、[`Chain::is_part`] の面でなければ真 @test(sake::guests ddflip::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows)
fn spent(ddraw: &Ddraw, core: u32) -> bool {
    let none = |at: u32| ddraw.objects.get(&at).is_none_or(|object| object.refs == 0);
    let Some(object) = ddraw.objects.get(&core) else { return false };
    let (faces, gamma) = match &object.kind {
        Kind::Device(device) => (device.faces.others(), None),
        Kind::Surface(surface) if surface.chain.is_part() => return false,
        Kind::Surface(surface) => (surface.faces.others(), surface.gamma.face),
        Kind::Texture { .. } | Kind::Gamma { .. } | Kind::DrawFace { .. } | Kind::SurfaceFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => return object.refs == 0,
    };
    object.refs == 0 && faces.into_iter().chain([gamma]).flatten().all(none)
}

/// 作った物に、作った DirectDraw のインターフェイス `face` の参照を `refs` 持たせる。
///
/// # 契約
/// - 拒む: DirectDraw のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: `face` の参照が `refs` 増え、それを覚えた [`Owner`] @test(sake::guests ddshare::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<Owner, End>)]
pub(super) fn owned(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, face: u32, refs: u32) -> Result<Owner, End> {
    retain_many(ctx, api, face, refs)?;
    Ok(Owner { face, refs })
}

/// DirectDraw `this` から作る面・色表・クリッパの持ち主。
///
/// # 契約
/// - 拒む: DirectDraw のインターフェイスでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: [`DrawVersion::held`] の版なら一つ、ほかは 0 の参照を持つ [`Owner`] @test(sake::guests ddrefs::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<Owner, End>)]
pub(super) fn owned_by(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<Owner, End> {
    let refs = u32::from(draw_version(ctx.dll(), api, this)?.held());
    owned(ctx, api, this, refs)
}

/// [`owned`] の参照を手放す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, Owner) -> Result<(), End>)]
pub(super) fn disown(ctx: &mut Ctx<'_, '_, Ddraw>, owner: Owner) -> Result<(), End> {
    if owner.refs > 0 {
        drop_refs(ctx, owner.face, owner.refs)?;
    }
    Ok(())
}

/// DirectDraw `this` の本体の `version` の IDirect3D。まだ無ければ `this` を持ち主にして作る。参照は増やさない。
///
/// 実機: 番地は本体ごとに一つで、参照はいつも、初めに作らせた DirectDraw のインターフェイスが数える (guest/ddshare.golden)。
/// DirectDrawCreateEx の本体のテクスチャの面も、作るときに作らせる (guest/ddowner.golden)。
///
/// # 契約
/// - 拒む: DirectDraw のインターフェイスでなければ `End`。区画が尽きれば `Limit`
/// - 後: 本体の `version` の IDirect3D の番地。作ったなら最後のエラーは 0 @test(sake::guests ddshare::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Direct3dVersion) -> Result<u32, End>)]
pub(super) fn d3d_face(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, version: Direct3dVersion) -> Result<u32, End> {
    if let Some(known) = super::api::body(ctx.dll(), api, this)?.d3d.find(version) {
        return Ok(known);
    }
    // 実機: どの版の IDirect3D も一つの物で、初めに作らせた DirectDraw のインターフェイスがまとめて数える (guest/d3d6make.golden)。
    let [first, ..] = super::api::body(ctx.dll(), api, this)?.d3d.all();
    let owner = first.map(|known| counted(ctx.dll(), known)).absent(Absent::Unset, this);
    let made = new_object(ctx, version.interface(), Kind::Direct3d { owner, version })?;
    set_refs(ctx.dll_mut(), made, 0);
    super::faces::kept(super::api::body_mut(ctx.dll_mut(), api, this)?.d3d.add(version, made))?;
    ctx.set_last_error(sake::win::WinError::SUCCESS)?;
    Ok(made)
}

/// 作った物の持ち主の DirectDraw のインターフェイス。
fn maker_of(kind: &Kind) -> Option<u32> {
    match kind {
        Kind::Palette(Palette { owner, .. }) | Kind::Clipper(Clipper { owner: Some(owner), .. }) | Kind::VertexBuffer7(super::VertexBuffer7 { owner, .. }) => Some(owner.face),
        Kind::Surface(surface) => Some(surface.owner.face),
        Kind::Device7(device7) => Some(device7.owner.face),
        Kind::Viewport(viewport) => Some(viewport.owner.face),
        Kind::Material(material) => Some(material.owner.face),
        Kind::Light(light) => Some(light.owner.face),
        Kind::Clipper(Clipper { owner: None, .. }) | Kind::Device(_) | Kind::DrawFace { .. } | Kind::SurfaceFace { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Direct3d { .. } | Kind::DeviceFace { .. } | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => None,
    }
}

/// 本体 `core` の DirectDraw から作って、まだ残っている物。
///
/// # 契約
/// - 後: 作った DirectDraw の本体が `core` の物の番地を、作った順 ([`Object::serial`]) に @test(sake::guests ddfound::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows)
pub(super) fn children(ddraw: &Ddraw, core: u32) -> Vec<u32> {
    let mut found = Vec::new();
    for (at, object) in &ddraw.objects {
        if let Some(face) = maker_of(&object.kind) && core_of(ddraw, face) == core {
            found.push((object.serial, *at));
        }
    }
    found.sort_unstable();
    found.into_iter().map(|(_, at)| at).collect()
}

/// 面 `this` に付けた面へのつなぎのうち、参照を持つ、一番新しいもの。
fn counted_link(ddraw: &Ddraw, this: u32) -> Option<Link> {
    let Some(Object { kind: Kind::Surface(surface), .. }) = ddraw.objects.get(&this) else { return None };
    for link in surface.links.all() {
        if link.counted {
            return Some(*link);
        }
    }
    None
}
