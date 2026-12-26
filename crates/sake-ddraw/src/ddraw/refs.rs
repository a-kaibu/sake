//! 参照の数と、版ごとのインターフェイスと、本体の終わり。
//!
//! 実機は、版ごとのインターフェイスの参照を別々に数え、どの版の参照も尽きたときに本体を消す (guest/ddrefs.golden・guest/ddfaces.golden)。
//! 作ったものは、作った DirectDraw のインターフェイスの参照を持つ。持つ数は版と物で違う ([`super::faces::DrawVersion::held`]・guest/ddshare.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_ddraw_core::devices::Edition;
use sake::win::args::ComObject;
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

/// 新しい COM の区画を作る。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &Interface, Kind) -> Result<u32, End>)]
pub(super) fn new_object(ctx: &mut Ctx<'_, '_, Ddraw>, interface: &'static Interface, kind: Kind) -> Result<u32, End> {
    let addr = ctx.com_object(interface)?;
    let ddraw = ctx.dll_mut();
    let serial = ddraw.made;
    ddraw.made = serial.saturating_add(1);
    ddraw.objects.insert(addr, Object { refs: 1, kind, serial });
    Ok(addr)
}

/// インターフェイス `this` の本体。本体を持たないオブジェクトは自ら。
///
/// # 契約
/// - 後: 版ごとのインターフェイスなら本体の番地、ほかは `this` @test(sake::guests ddfaces::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
pub(super) fn core_of(ddraw: &Ddraw, this: u32) -> u32 {
    ddraw.objects.get(&this).and_then(|object| object.kind.core()).absent(Absent::NotFound, this)
}

/// `this` の参照を数えるオブジェクト。IDirect3D は初めに問い合わせた DirectDraw が、テクスチャは面を作った版が数える。
///
/// # 契約
/// - 後: IDirect3D なら DirectDraw のインターフェイス、テクスチャなら面を作った版、ほかは `this` @test(sake::guests ddshare::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn counted(ddraw: &Ddraw, this: u32) -> u32 {
    match ddraw.objects.get(&this).map(|object| &object.kind) {
        Some(Kind::Direct3d { owner, version: _ }) => *owner,
        Some(Kind::Texture { core } | Kind::DeviceFace { core } | Kind::MaterialFace { core }) => *core,
        Some(Kind::Device7(device)) => match device.early.as_ref().map(|early| early.edition) {
            Some(Edition::First { counts }) => counts,
            Some(Edition::Second | Edition::Third) | None => this,
        },
        Some(Kind::Gamma { .. } | Kind::DrawFace { .. } | Kind::SurfaceFace { .. } | Kind::Device(_) | Kind::Surface(_) | Kind::Palette(_) | Kind::Clipper(_) | Kind::VertexBuffer7(_) | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::ExecuteBuffer(_)) | None => this,
    }
}

/// DirectDraw のインターフェイス `this` の版。
///
/// # 契約
/// - 拒む: DirectDraw のインターフェイスでなければ `End`
/// - 後: その版 @test(sake::guests ddfaces::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
pub(super) fn draw_version(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<DrawVersion, End> {
    match super::api::kind(ddraw, api, this)? {
        Kind::Device(device) => Ok(device.faces.made()),
        Kind::DrawFace { core: _, version } => Ok(*version),
        Kind::Surface(_) | Kind::SurfaceFace { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => Err(unsupported(api, DdrawCase::OtherDirectDrawKind)),
    }
}

/// 面のインターフェイス `this` の版。
///
/// # 契約
/// - 拒む: 面のインターフェイスでなければ `End`
/// - 後: その版 @test(sake::guests ddfaces::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
pub(super) fn surface_version(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<SurfaceVersion, End> {
    match super::api::kind(ddraw, api, this)? {
        Kind::Surface(surface) => Ok(surface.faces.made()),
        Kind::SurfaceFace { core: _, version } => Ok(*version),
        Kind::Device(_) | Kind::DrawFace { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => Err(unsupported(api, DdrawCase::OtherDirectDrawKind)),
    }
}

/// DirectDraw `this` の `version` のインターフェイス。まだ無ければ、参照 0 で作る。
///
/// # 契約
/// - 拒む: DirectDraw のインターフェイスでなければ `End`。区画が尽きれば `Limit`
/// - 後: 同じ本体の `version` の番地。同じ版にはいつも同じ番地 @test(sake::guests ddfaces::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, DrawVersion) -> Result<u32, End>)]
pub(super) fn draw_face(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, version: DrawVersion) -> Result<u32, End> {
    let core = core_of(ctx.dll(), this);
    if let Some(known) = super::api::body(ctx.dll(), api, core)?.faces.find(core, version) {
        return Ok(known);
    }
    let face = new_object(ctx, version.interface(), Kind::DrawFace { core, version })?;
    set_refs(ctx.dll_mut(), face, 0);
    super::api::body_mut(ctx.dll_mut(), api, core)?.faces.add(version, face)?;
    Ok(face)
}

/// 面 `this` の `version` のインターフェイス。まだ無ければ、参照 0 で作る。
///
/// # 契約
/// - 拒む: 面のインターフェイスでなければ `End`。区画が尽きれば `Limit`
/// - 後: 同じ面の `version` の番地。同じ版にはいつも同じ番地 @test(sake::guests ddfaces::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, SurfaceVersion) -> Result<u32, End>)]
pub(super) fn surface_face(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, version: SurfaceVersion) -> Result<u32, End> {
    let core = core_of(ctx.dll(), this);
    if let Some(known) = super::api::surface(ctx.dll(), api, core)?.faces.find(core, version) {
        return Ok(known);
    }
    let face = new_object(ctx, version.interface(), Kind::SurfaceFace { core, version })?;
    set_refs(ctx.dll_mut(), face, 0);
    surface_mut(ctx.dll_mut(), api, core)?.faces.add(version, face)?;
    Ok(face)
}

/// 面 `this` の `version` のテクスチャのインターフェイス。まだ無ければ作る。参照は増やさない。
///
/// # 契約
/// - 拒む: 面のインターフェイスでなければ `End`。区画が尽きれば `Limit`
/// - 後: 同じ面の `version` の番地。同じ版にはいつも同じ番地 @test(sake::guests ddfaces::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, TextureVersion) -> Result<u32, End>)]
pub(super) fn texture_face(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, version: TextureVersion) -> Result<u32, End> {
    let core = core_of(ctx.dll(), this);
    if let Some(known) = super::api::surface(ctx.dll(), api, core)?.textures.find(version) {
        return Ok(known);
    }
    let made = new_object(ctx, version.interface(), Kind::Texture { core })?;
    surface_mut(ctx.dll_mut(), api, core)?.textures.add(version, made)?;
    Ok(made)
}

/// 面 `this` の IDirectDrawGammaControl。まだ無ければ、参照 0 で作る。
///
/// # 契約
/// - 拒む: 面のインターフェイスでなければ `End`。区画が尽きれば `Limit`
/// - 後: 同じ面にはいつも同じ番地 @test(sake::guests ddgamma::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<u32, End>)]
pub(super) fn gamma_face(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<u32, End> {
    let core = core_of(ctx.dll(), this);
    if let Some(known) = super::api::surface(ctx.dll(), api, core)?.gamma {
        return Ok(known);
    }
    let made = new_object(ctx, &super::vtables::IDIRECTDRAWGAMMACONTROL, Kind::Gamma { core })?;
    set_refs(ctx.dll_mut(), made, 0);
    surface_mut(ctx.dll_mut(), api, core)?.gamma = Some(made);
    Ok(made)
}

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
const ANY_RELEASE: &str = "IDirectDraw7::Release";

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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後の書き込みで止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<(), End>)]
pub(super) fn lend(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, out: u32, object: u32) -> Result<(), End> {
    retain(ctx, api, object)?;
    write_out(ctx, api, out, &object.to_le_bytes())
}

/// 参照を `count` 増やした後の数 (まだ書かない)。
fn retained(ddraw: &Ddraw, api: &'static str, this: u32, count: u32) -> Result<u32, End> {
    let object = ddraw.objects.get(&this).ok_or(unsupported(api, DdrawCase::NotDirectDrawObject))?;
    lent(object.refs, count).ok_or(End::Limit(Resource::Objects))
}

/// 参照の数 `refs` のオブジェクトを `count` 回渡した後の参照の数。
///
/// # 契約
/// - 拒む: 数があふれるなら `None`
/// - 後: `count` 多い数 @kani(ddraw_lending_adds_the_references)
///
/// 篩型で絞らない: 参照の数はゲストの AddRef の回数で決まり、u32 の全ての値をとる (あふれは拒む)
pub(super) const fn lent(refs: u32, count: u32) -> Option<u32> {
    refs.checked_add(count)
}

/// 確かめた参照の数を書く (確かめた後なので失敗しない)。
#[flux_rs::sig(fn(&mut Ddraw, u32, u32))]
fn set_refs(ddraw: &mut Ddraw, this: u32, refs: u32) {
    if let Some(object) = ddraw.objects.get_mut(&this) {
        object.refs = refs;
    }
}

/// 参照を一つ減らし、残りの数を返す。どの版の参照も尽きれば壊す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    let Some(object) = ctx.dll().objects.get(&this.0) else { return Err(unsupported(ANY_RELEASE, DdrawCase::NotDirectDrawObject)) };
    // ほかの版の参照で生きている面の、参照の尽きた版の Release は 0 を返すだけ (guest/d3d6part.golden の swaps の終わり)。
    if object.refs == 0 && matches!(object.kind, Kind::SurfaceFace { .. }) {
        return Ok(Reply::Return(0));
    }
    Ok(Reply::Return(drop_ref(ctx, this.0)?))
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 壊す途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, u32) -> Result<u32, End>)]
pub(super) fn drop_refs(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, count: u32) -> Result<u32, End> {
    let at = counted(ctx.dll(), this);
    let object = ctx.dll().objects.get(&at).ok_or(state("DirectDraw のオブジェクトが無い"))?;
    let api = method_name(&object.kind, false);
    let refs = dropped(object.refs, count).ok_or(unsupported(api, DdrawCase::ReleaseWithoutReference))?;
    set_refs(ctx.dll_mut(), at, refs);
    let core = core_of(ctx.dll(), at);
    if refs == 0 && spent(ctx.dll(), core) {
        destroy(ctx, api, core)?;
    }
    Ok(refs)
}

/// 参照の数 `refs` のオブジェクトを `count` 回手放した後の参照の数。
///
/// # 契約
/// - 拒む: 持っている数より多ければ `None`
/// - 後: `count` 少ない数 @kani(ddraw_lending_adds_the_references)
///
/// 篩型で絞らない: 参照の数はゲストの呼び出しの回数で決まり、u32 の全ての値をとる (足りなければ拒む)
pub(super) const fn dropped(refs: u32, count: u32) -> Option<u32> {
    refs.checked_sub(count)
}

/// 本体 `core` のどの版の参照も尽きたか。
///
/// 実機: 連鎖の裏の面と、ミップマップやキューブマップの根でない面は、参照が尽きても先頭や根の面がある間は残る (ddflip.golden の release.back2 と kikizake ddflip、ddmips.golden)。
///
/// # 契約
/// - 後: 本体とほかの版の参照が全て 0 で、[`Chain::is_part`] の面でなければ真 @test(sake::guests ddflip::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn spent(ddraw: &Ddraw, core: u32) -> bool {
    let none = |at: u32| ddraw.objects.get(&at).is_none_or(|object| object.refs == 0);
    let Some(object) = ddraw.objects.get(&core) else { return false };
    let (faces, gamma) = match &object.kind {
        Kind::Device(device) => (device.faces.others(), None),
        Kind::Surface(surface) if surface.chain.is_part() => return false,
        Kind::Surface(surface) => (surface.faces.others(), surface.gamma),
        Kind::Texture { .. } | Kind::Gamma { .. } | Kind::DrawFace { .. } | Kind::SurfaceFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::ExecuteBuffer(_) => return object.refs == 0,
    };
    object.refs == 0 && faces.into_iter().chain([gamma]).flatten().all(none)
}

/// 作った物に、作った DirectDraw のインターフェイス `face` の参照を `refs` 持たせる。
///
/// # 契約
/// - 拒む: DirectDraw のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: `face` の参照が `refs` 増え、それを覚えた [`Owner`] @test(sake::guests ddshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地と数はどの値でも (あふれは拒む)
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
    super::api::body_mut(ctx.dll_mut(), api, this)?.d3d.add(version, made)?;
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
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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

/// 面 `this` に付けた色表・クリッパ・面を外して、参照を手放す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32) -> Result<(), End>)]
fn detach_all(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32) -> Result<(), End> {
    let Some(Object { kind: Kind::Surface(surface), .. }) = ctx.dll_mut().objects.get_mut(&this) else { return Ok(()) };
    let attached = [surface.palette.take(), surface.clipper.take()];
    for held in attached.into_iter().flatten() {
        drop_ref(ctx, held)?;
    }
    // 輪の面を外すとその次の面が付くので、付いた面が無くなるまで外す。つなぎは一度に一つ減り、輪の長さで尽きる。
    while let Some(link) = counted_link(ctx.dll(), this) {
        unhook(ctx, ANY_RELEASE, this, link)?;
    }
    Ok(())
}

/// DirectDraw の本体 `core` が消える前に、残る物を消す。
///
/// 残るのは、DirectDraw の参照を持たない、IDirectDraw・IDirectDraw2 から作った物である。
///
/// # 契約
/// - 拒む: 物を壊せなければ `End`
/// - 後: `core` から作った物が一つも残らない @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 壊す途中で止まる
/// - 順序: 付けた物を全て外してから、物を消す
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<(), End>)]
fn destroy_children(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, core: u32) -> Result<(), End> {
    let mut held = Vec::new();
    for child in children(ctx.dll(), core) {
        if let Some(Object { kind: Kind::Surface(surface), .. }) = ctx.dll_mut().objects.get_mut(&child) {
            held.extend(std::mem::take(&mut surface.links).into_counted());
        }
    }
    for at in held {
        drop_ref(ctx, at)?;
    }
    for child in children(ctx.dll(), core) {
        detach_all(ctx, child)?;
    }
    // Direct3D 5・6 の装置は描画先の参照を持つので、面より先に消す。
    for child in children(ctx.dll(), core) {
        if let Some(Object { kind: Kind::Device7(device), .. }) = ctx.dll().objects.get(&child)
            && matches!(device.early.as_ref().map(|early| early.edition), Some(Edition::Second | Edition::Third))
        {
            destroy(ctx, api, child)?;
        }
    }
    for child in children(ctx.dll(), core) {
        // 先に消えた連鎖の先頭や根の面と一緒に消えた面は、もう無い。ほかの面と共に消える面は、その面が消す。
        match ctx.dll().objects.get(&child).map(|object| &object.kind) {
            None => {}
            Some(Kind::Surface(surface)) if surface.chain.is_part() => {}
            Some(_) => destroy(ctx, api, child)?,
        }
    }
    Ok(())
}

/// 本体 `core` を消す。
///
/// # 契約
/// - 拒む: オブジェクトが無いか連鎖の輪が壊れていれば `End` (内部の不変条件の違反)。付けた物を手放せなければ `End`
/// - 後: 本体とほかの版のインターフェイスと区画が無くなる。DirectDraw なら残る物も消え、面なら付けた物を手放し、連鎖の先頭なら裏の面も消え、画素のメモリは写しが残れば譲り、残らなければ返す。装置は描画先・テクスチャ・頂点バッファを手放す。作った DirectDraw の参照を手放す @test(sake::guests ddrefs::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 付けた物やメモリを返す途中で止まる
/// - 順序: 付けた物を外してから表から消し、メモリと区画を返し、最後に作った DirectDraw の参照を手放す
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<(), End>)]
fn destroy(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, core: u32) -> Result<(), End> {
    if matches!(super::api::kind(ctx.dll(), api, core)?, Kind::Device(_)) {
        destroy_children(ctx, api, core)?;
    }
    detach_all(ctx, core)?;
    let removed = ctx.dll_mut().objects.remove(&core).ok_or(state("DirectDraw のオブジェクトが無い"))?;
    ctx.free_com_object(core)?;
    match removed.kind {
        Kind::Device(device) => {
            let Device { d3d, faces, screen_dc, .. } = *device;
            if let Some(dc) = screen_dc {
                super::needs::drop_screen_dc(ctx, sake_gdi32::Hgdi(dc));
            }
            for at in faces.others().into_iter().chain(d3d.all()).flatten() {
                forget(ctx, at)?;
            }
        }
        Kind::Surface(surface) => destroy_surface(ctx, api, core, *surface)?,
        Kind::Palette(Palette { owner, .. }) | Kind::Clipper(Clipper { owner: Some(owner), .. }) => disown(ctx, owner)?,
        Kind::Material(material) => {
            for at in material.faces.all().into_iter().flatten() {
                forget(ctx, at)?;
            }
        }
        Kind::Clipper(Clipper { owner: None, .. }) | Kind::Light(_) => {}
        Kind::Device7(device7) => destroy_device(ctx, *device7)?,
        Kind::Viewport(viewport) => {
            for light in viewport.lights {
                if let Some(Object { kind: Kind::Light(lamp), .. }) = ctx.dll_mut().objects.get_mut(&light) {
                    lamp.viewport = None;
                }
                drop_ref(ctx, light)?;
            }
        }
        Kind::ExecuteBuffer(buffer) => ctx.free_pages(Va::new(buffer.memory))?,
        Kind::VertexBuffer7(vertices) => {
            ctx.free_pages(Va::new(vertices.memory))?;
            disown(ctx, vertices.owner)?;
        }
        Kind::DrawFace { .. } | Kind::SurfaceFace { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Direct3d { .. } | Kind::DeviceFace { .. } | Kind::MaterialFace { .. } => return Err(state("本体でないものを消した")),
    }
    Ok(())
}

/// 表から外した装置の後始末。描画先 (Direct3D 2 の装置は参照を持たない)・テクスチャ・頂点バッファと、作った DirectDraw の参照を手放し、
/// 渡したほかのインターフェイスを消す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, super::Device7) -> Result<(), End>)]
fn destroy_device(ctx: &mut Ctx<'_, '_, Ddraw>, device: super::Device7) -> Result<(), End> {
    let owns_target = !matches!(device.early.as_ref().map(|early| early.edition), Some(Edition::First { .. }));
    let target = owns_target.then_some(device.surface);
    for held in device.vertex_buffer.into_iter().chain(target).chain(device.textures.iter().map(|(_, texture)| *texture)) {
        drop_ref(ctx, held)?;
    }
    if let Some(early) = device.early {
        for face in early.faces.all().into_iter().flatten() {
            forget(ctx, face)?;
        }
        for view in &early.viewports {
            super::d3d::view::detached(ctx.dll_mut(), *view);
        }
        // 選んだビューポートの参照は Direct3D 6 の装置だけが返す。Direct3D 5 の装置は持ったまま消える (guest/d3d6odd.golden の解放の後)。
        let chosen = early.current.filter(|_| early.edition == sake_ddraw_core::devices::Edition::Third);
        for held in chosen.into_iter().chain(early.viewports) {
            drop_ref(ctx, held)?;
        }
    }
    disown(ctx, device.owner)
}

/// 本体と共に消えるインターフェイスを、表と区画から外す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32) -> Result<(), End>)]
fn forget(ctx: &mut Ctx<'_, '_, Ddraw>, at: u32) -> Result<(), End> {
    ctx.dll_mut().objects.remove(&at);
    ctx.free_com_object(at)
}

/// 表から外した面 `surface` (番地は `core`) の後始末。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Surface) -> Result<(), End>)]
fn destroy_surface(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, core: u32, surface: Surface) -> Result<(), End> {
    for face in surface.faces.others().into_iter().chain(surface.textures.all()).chain([surface.gamma]).flatten() {
        forget(ctx, face)?;
    }
    if let Some(device) = surface.device {
        destroy(ctx, api, device)?;
    }
    match &surface.chain {
        Chain::None | Chain::Back { .. } => {}
        // 先頭はもう表に無いので、裏の面だけをたどる。
        Chain::Front { next, backs: _ } => {
            let mut back = *next;
            while back != core {
                let Chain::Back { next } = std::mem::replace(&mut surface_mut(ctx.dll_mut(), api, back)?.chain, Chain::None) else { return Err(state("連鎖の輪が壊れている")) };
                destroy(ctx, api, back)?;
                back = next;
            }
        }
        Chain::Whole { parts } | Chain::Part { parts } => {
            for part in parts {
                destroy(ctx, api, *part)?;
            }
        }
    }
    let device = super::api::device_mut(ctx.dll_mut(), api, surface.owner.face)?;
    if device.primary == Some(core) {
        device.primary = None;
    }
    if let Some(Backing { pixels, reserved: _ }) = surface.backing
        && surface.owns_backing
    {
        if bequeath(ctx.dll_mut(), pixels, &surface) {
            return Ok(());
        }
        ctx.free_pages(Va::new(pixels))?;
    }
    if let Some(d3d) = surface.d3d7 {
        drop_ref(ctx, d3d)?;
    }
    disown(ctx, surface.owner)
}

/// 消える面 `gone` の画素のメモリ `pixels` と、作った DirectDraw と IDirect3D7 の参照を、同じ画素を見る写し (DuplicateSurface) の一つに譲る。
///
/// 実機: 写しを作っても DirectDraw の参照は増えず、元と写しの最後の一つが消えたときに減る (guest/ddrefs.golden の copy の行)。
///
/// # 契約
/// - 後: 写しが残っていれば、その一つが画素と参照の持ち主になって真。無ければ偽 @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 変える: ddraw
///
/// 篩型で絞らない: 番地はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ddraw, u32, &Surface) -> bool)]
fn bequeath(ddraw: &mut Ddraw, pixels: u32, gone: &Surface) -> bool {
    for object in ddraw.objects.values_mut() {
        if let Kind::Surface(surface) = &mut object.kind
            && !surface.owns_backing
            && surface.backing.is_some_and(|backing| backing.pixels == pixels)
        {
            surface.owns_backing = true;
            surface.owner = gone.owner;
            surface.d3d7 = gone.d3d7;
            return true;
        }
    }
    false
}
